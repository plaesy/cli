//! `plaesy tasks validate`: runs each task's checklist, records the results, and moves finished
//! tasks to done.

use std::path::Path;

use chrono::Utc;

use super::common::run_bash;
use super::CliResult;
use crate::checklist::{self, CommandOutput};
use crate::loop_run::receipt;
use crate::tasks::{self, contracts::ContractRef};

/// Runs the contracts.json checklist of each task folder, or of one task folder.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// Task folder name (default: every task)
    pub task: Option<String>,
}

/// A task whose checklist ran but is not finished, or has nothing to prove it done.
#[derive(Debug, thiserror::Error)]
enum NotPassed {
    #[error("checklist not passed")]
    Unfinished,
    #[error("no checks defined")]
    NoChecks,
    #[error("items lack behaviour-level evidence")]
    NoBehaviour,
}

/// Runs the checklists. `spec_flag` limits the search to one spec when non-empty.
pub fn run(args: &Args, spec_flag: &str) -> CliResult {
    let running_binary = std::env::current_exe()?;
    println!(
        "[INFO] plaesy {} at {}",
        crate::version(),
        running_binary.display()
    );
    warn_if_path_binary_differs(&running_binary);
    let loc = super::common::tasks_location()?;
    let root = loc.repo_root;
    let tasks_dir = loc.tasks_dir;
    let refs = tasks::contracts::list_contracts(&tasks_dir, spec_flag)?;

    let mut checked = 0usize;
    let mut failed = 0usize;
    let mut skipped_done = 0usize;
    for contract in &refs {
        if args.task.as_ref().is_some_and(|t| *t != contract.task) {
            continue;
        }
        if contract.status == tasks::Status::Done {
            skipped_done += 1;
            println!(
                "  [SKIP] {}/{}: already done; checklist was not re-run",
                contract.spec, contract.task
            );
            continue;
        }
        checked += 1;
        if let Err(e) = validate_task(&root, &tasks_dir, contract) {
            failed += 1;
            println!("  [!] {}/{}: {e}", contract.spec, contract.task);
        }
    }
    if checked == 0 && skipped_done == 0 {
        println!("[!] No task with a contracts.json was found");
        return Err("no task with a contracts.json was found".into());
    }
    println!(
        "\n[INFO] {checked} task(s) checked, {failed} not passed, {skipped_done} done task(s) skipped"
    );
    if failed > 0 {
        return Err(format!("{failed} task checklist(s) not passed").into());
    }
    Ok(())
}

fn warn_if_path_binary_differs(running: &Path) {
    let Some(path) = std::env::var_os("PATH") else {
        return;
    };
    let name = format!("plaesy{}", std::env::consts::EXE_SUFFIX);
    let Some(on_path) = std::env::split_paths(&path)
        .map(|dir| dir.join(&name))
        .find(|candidate| candidate.is_file())
    else {
        return;
    };
    let same = match (running.canonicalize(), on_path.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => running == on_path,
    };
    if !same {
        println!(
            "[WARN] plaesy on PATH is a different binary: {} (running: {})",
            on_path.display(),
            running.display()
        );
    }
}

fn validate_task(
    root: &Path,
    tasks_dir: &Path,
    contract: &ContractRef,
) -> Result<(), Box<dyn std::error::Error>> {
    let tasks_root = crate::memory::fs_safety::DirHandle::open_nofollow(tasks_dir)?;
    let task_handle =
        tasks_root.open_dir_beneath(&Path::new(contract.status.as_str()).join(&contract.task))?;
    let mut list = checklist::load_from_handle(&task_handle, tasks::CONTRACT_FILE)?;
    if list.checklist.is_empty() {
        println!(
            "{}/{} ({}): {}",
            contract.spec,
            contract.task,
            contract.status,
            NotPassed::NoChecks
        );
        return Err(Box::new(NotPassed::NoChecks));
    }

    // Each passed item keeps a receipt, and a receipt that does not replay is not passed.
    let mut exec = |command: &str| -> Result<CommandOutput, String> {
        let (exit_code, stdout) = run_bash(root, command)?;
        Ok(CommandOutput { exit_code, stdout })
    };
    receipt::settle(root, &contract.task, &mut list, &mut exec, Utc::now());
    checklist::save_to_handle(&task_handle, tasks::CONTRACT_FILE, &list)?;

    let (passed, total) = checklist::progress(&list);
    println!(
        "{}/{} ({}): {passed}/{total} checks passed",
        contract.spec, contract.task, contract.status
    );
    if !checklist::is_done(&list) {
        return Err(Box::new(NotPassed::Unfinished));
    }
    if !matches!(contract.status, tasks::Status::Done | tasks::Status::Review) {
        let mut gaps = 0usize;
        for item in &list.checklist {
            if !is_exempt(item) && !invokes_plaesy(&item.run) {
                println!(
                    "  [!] {}: item {} lacks behaviour-level evidence: run {:?} does not invoke the plaesy binary",
                    contract.task, item.id, item.run
                );
                gaps += 1;
            }
        }
        if gaps > 0 {
            return Err(Box::new(NotPassed::NoBehaviour));
        }
        tasks::move_task(
            tasks_dir,
            &contract.task,
            contract.status,
            tasks::Status::Review,
        )?;
        println!("  moved to review; a reviewer completes it with `plaesy tasks complete`");
    }
    Ok(())
}

/// Build and document checks are exempt from the behaviour-evidence rule; every other item
/// must invoke the plaesy binary.
pub fn is_exempt(item: &checklist::Item) -> bool {
    matches!(item.evidence.as_deref(), Some("build" | "doc"))
}

/// Whether a run command is behaviour-level evidence: it starts the plaesy binary (a segment whose
/// first word is `plaesy`, `plaesy.exe`, or `plaesy-repo.exe`), or it runs the crate's tests
/// (`cargo test`). Segments are split on `&&`, `;`, or `|`.
#[must_use]
pub fn invokes_plaesy(run: &str) -> bool {
    let split = run.replace("&&", "\n").replace([';', '|'], "\n");
    split.lines().any(|segment| {
        let mut words = segment.split_whitespace();
        let first = words
            .next()
            .unwrap_or("")
            .trim_matches(|c| c == '"' || c == '\'');
        let second = words.next().unwrap_or("");
        first == "plaesy"
            || first.ends_with("plaesy.exe")
            || first.ends_with("plaesy-repo.exe")
            || (first == "cargo" && second == "test")
    })
}

#[cfg(test)]
#[path = "tasks_validate_test.rs"]
mod tasks_validate_test;
