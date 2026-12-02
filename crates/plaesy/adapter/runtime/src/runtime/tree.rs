//! Ownership of every process a bounded run starts. Stopping the run kills the whole tree,
//! descendants included. Unix puts the child in its own process group and kills the group.
//! Windows assigns the child to a kill-on-close job object. The child starts suspended, so
//! it cannot start a descendant before it is in the job.

use std::io;
use std::process::{Child, Command};

/// The processes started by one bounded run.
pub(super) struct ProcessTree {
    #[cfg(unix)]
    pgid: i32,
    #[cfg(windows)]
    job: windows_sys::Win32::Foundation::HANDLE,
}

/// Prepares `command` so that its child can be placed in a [`ProcessTree`].
#[cfg(unix)]
pub(super) fn configure(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

/// Prepares `command` so that its child can be placed in a [`ProcessTree`].
#[cfg(windows)]
pub(super) fn configure(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(windows_sys::Win32::System::Threading::CREATE_SUSPENDED);
}

/// Prepares `command` so that its child can be placed in a [`ProcessTree`].
#[cfg(not(any(unix, windows)))]
pub(super) fn configure(_command: &mut Command) {}

impl ProcessTree {
    /// Places a child spawned by [`configure`]'s command under a new tree.
    ///
    /// On failure the child is killed and reaped, so nothing is left running.
    ///
    /// # Errors
    ///
    /// Returns the OS error when the tree cannot be created or the child cannot join it.
    pub(super) fn attach(child: &mut Child) -> io::Result<Self> {
        #[cfg(unix)]
        {
            let pgid = i32::try_from(child.id())
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
            Ok(Self { pgid })
        }
        #[cfg(windows)]
        {
            let job = match assign_kill_on_close_job(child) {
                Ok(job) => job,
                Err(error) => {
                    kill_child(child);
                    return Err(error);
                }
            };
            if let Err(error) = resume_suspended_child(child) {
                kill_child(child);
                // SAFETY: `job` was created above and is closed exactly once, here.
                unsafe { windows_sys::Win32::Foundation::CloseHandle(job) };
                return Err(error);
            }
            Ok(Self { job })
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = child;
            Ok(Self {})
        }
    }

    /// Kills every process in the tree and then the direct child. Errors are ignored: the
    /// caller is already stopping the run, and a process that has exited needs no kill.
    pub(super) fn kill(&self, child: &mut Child) {
        self.kill_tree();
        kill_child(child);
    }

    #[cfg(unix)]
    fn kill_tree(&self) {
        // SAFETY: the group id is the pid of the child, which was started as a group leader.
        // ESRCH (no such group) means the tree is already gone, and any other error leaves
        // nothing more this value can do, so the result is ignored.
        let _ = unsafe { libc::kill(-self.pgid, libc::SIGKILL) };
    }

    #[cfg(windows)]
    fn kill_tree(&self) {
        // SAFETY: `job` stays open for the lifetime of this value.
        let _ = unsafe { windows_sys::Win32::System::JobObjects::TerminateJobObject(self.job, 1) };
    }
}

/// Kills leftover descendants when the run ends, so none outlive it.
#[cfg(unix)]
impl Drop for ProcessTree {
    fn drop(&mut self) {
        self.kill_tree();
    }
}

/// Closing the kill-on-close job kills any descendants still in it.
#[cfg(windows)]
impl Drop for ProcessTree {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and is closed once, here.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.job) };
    }
}

fn kill_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(windows)]
fn assign_kill_on_close_job(
    child: &mut Child,
) -> io::Result<windows_sys::Win32::Foundation::HANDLE> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    // SAFETY: every handle is checked, and the limits structure is initialized before use.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&limits) as u32,
        ) == 0
        {
            let error = io::Error::last_os_error();
            CloseHandle(job);
            return Err(error);
        }
        let process = child.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
        if AssignProcessToJobObject(job, process) == 0 {
            let error = io::Error::last_os_error();
            CloseHandle(job);
            return Err(error);
        }
        Ok(job)
    }
}

/// Resumes the primary thread of a child started with `CREATE_SUSPENDED`. The process has
/// not run yet, so it has exactly one thread to resume.
#[cfg(windows)]
fn resume_suspended_child(child: &Child) -> io::Result<()> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

    // SAFETY: every handle is checked and closed on each path. The entry size is set before use.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut found = Thread32First(snapshot, &mut entry) != 0;
        while found {
            if entry.th32OwnerProcessID == child.id() {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                if thread.is_null() {
                    let error = io::Error::last_os_error();
                    CloseHandle(snapshot);
                    return Err(error);
                }
                let result = ResumeThread(thread);
                let error = io::Error::last_os_error();
                CloseHandle(thread);
                CloseHandle(snapshot);
                return if result == u32::MAX {
                    Err(error)
                } else {
                    Ok(())
                };
            }
            found = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "could not find the suspended child's thread",
        ))
    }
}

#[cfg(test)]
#[path = "tree_test.rs"]
mod tree_test;
