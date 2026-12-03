//! The loop driver: runs iterations until a Stop or Completion condition holds.
//!
//! The driver resumes from the recorded state, so a restart continues at the next
//! iteration. A run ends with a Completion report when every mandatory threshold
//! is met, or with a Stop report when a cap or the failure limit is reached.

use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use thiserror::Error;

use super::completion::{read_candidates, unmet_thresholds, write_report};
use super::config::Config;
use super::learnings::{self, Record};
use super::measure::Measurement;
use super::queue::{Finding, Queue};
use super::state::{self, State, StateError};
use super::step_adapter::{Step, StepResult};
use super::stophook::LOOP_REPORT_DIR;
use super::{COMPLETION_REPORT_FILE, STOP_REPORT_FILE};

/// Errors from a driver run.
#[derive(Debug, Error)]
pub enum DriverError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Measures a named threshold.
pub type MeasureFn = Box<dyn FnMut(&str) -> Measurement>;
/// Reports whether the working tree has uncommitted changes.
pub type DirtyFn = Box<dyn FnMut() -> Result<bool, String>>;

/// Everything a driver needs.
pub struct Options {
    pub state_path: PathBuf,
    pub report_dir: PathBuf,
    pub config: Config,
    pub step: Step,
    pub measure: MeasureFn,
    /// `None` means the tree is treated as clean.
    pub dirty: Option<DirtyFn>,
    /// Learnings file. The reports list its candidate rules, each run starts from the records in it
    /// that share topics with the configuration, and each run that started a step appends one record.
    pub learnings_path: Option<PathBuf>,
    /// Receives progress lines. It never receives a question.
    pub out: Box<dyn Write>,
    /// Stamps the reports and heartbeats.
    pub now: Box<dyn Fn() -> DateTime<Utc>>,
}

/// Runs the loop.
pub struct Driver {
    opt: Options,
    st: State,
    queue: Queue,
    decisions: Vec<String>,
    last_unmet: Vec<String>,
    cap_ended: Option<String>,
    last_failure: Option<String>,
    /// Learnings context given to every step of this run. Empty when there is none.
    context: String,
    /// Steps this run started. A run with none writes no learnings record.
    attempts: u32,
    /// Steps of this run that finished without a failure.
    clean_steps: u32,
    /// Distinct failure messages of this run, in order.
    run_failures: Vec<String>,
}

impl Driver {
    /// Loads the recorded state.
    ///
    /// # Errors
    ///
    /// [`DriverError::State`] when the state file cannot be read.
    pub fn new(opt: Options) -> Result<Self, DriverError> {
        let mut st = state::load(&opt.state_path)?;
        if st.status.is_empty() {
            st.status = "running".into();
        }
        if st.max_consecutive_failures == 0 {
            st.max_consecutive_failures = opt.config.max_consecutive_failures;
        }
        Ok(Self {
            opt,
            st,
            queue: Queue::default(),
            decisions: Vec::new(),
            last_unmet: Vec::new(),
            cap_ended: None,
            last_failure: None,
            context: String::new(),
            attempts: 0,
            clean_steps: 0,
            run_failures: Vec::new(),
        })
    }

    /// The status recorded in the state file.
    #[must_use]
    pub fn status(&self) -> &str {
        &self.st.status
    }

    /// Iterates until Completion or Stop, and writes the matching report.
    ///
    /// # Errors
    ///
    /// State, report, or output failures.
    pub fn run(&mut self) -> Result<(), DriverError> {
        if self.st.status != "running" {
            return Ok(());
        }
        if self.st.started_at.is_empty() {
            self.st.started_at = self.now_rfc3339();
        }
        self.beat()?;
        self.load_context();

        loop {
            let iter = self.st.current_iteration + 1;
            let max = self.opt.config.max_iterations;
            if max > 0 && iter > max {
                return self.finish("paused", &format!("max iterations ({max}) reached"));
            }
            if let Some(reason) = self.cap_stop() {
                self.cap_ended = Some(reason.clone());
                return self.finish("paused", &format!("cap reached: {reason}"));
            }
            self.check_dirty();

            self.beat()?;
            let wall_remaining = self.wall_remaining();
            self.attempts += 1;
            let (result, error) = match (self.opt.step)(iter, wall_remaining, &self.context) {
                Ok(result) => (result, None),
                Err(e) => (StepResult::default(), Some(e)),
            };
            for unknown in &result.unknown {
                self.decide(
                    &format!("unknown fact: {unknown}"),
                    "recorded as UNKNOWN and continued (default)",
                );
            }
            for finding in result.findings {
                self.queue.record(finding);
            }
            if let Some(tokens) = result.tokens {
                self.st.tokens_used = self.st.tokens_used.saturating_add(tokens);
                self.st.tokens_reported = true;
            }

            let clean = error.is_none() && result.clean;
            self.st.current_iteration = iter;
            if clean {
                self.last_failure = None;
                self.st.consecutive_failures = 0;
                self.st.clean_cycles += 1;
                self.clean_steps += 1;
                writeln!(self.opt.out, "iteration {iter}: clean")?;
            } else {
                let failure = error.unwrap_or_else(|| "step reported a failure".into());
                if !self.run_failures.contains(&failure) {
                    self.run_failures.push(failure.clone());
                }
                self.last_failure = Some(failure.clone());
                self.st.consecutive_failures += 1;
                self.st.clean_cycles = 0;
                writeln!(self.opt.out, "iteration {iter}: not clean ({failure})")?;
            }
            state::save(&self.opt.state_path, &self.st)?;

            let limit = self.st.max_consecutive_failures;
            if limit > 0 && self.st.consecutive_failures >= limit {
                let n = self.st.consecutive_failures;
                let detail = self
                    .last_failure
                    .as_deref()
                    .map(|failure| format!("; last failure: {failure}"))
                    .unwrap_or_default();
                return self.finish("paused", &format!("{n} failed cycles in a row{detail}"));
            }
            let need = self.opt.config.clean_cycles_for_completion;
            if need > 0 && self.st.clean_cycles >= need {
                let (unmet, notes) =
                    unmet_thresholds(&self.opt.config.thresholds, &mut *self.opt.measure);
                for note in notes {
                    self.decide(&note, "treated as unmet (default), so no Completion");
                }
                if unmet.is_empty() {
                    return self.finish(
                        "complete",
                        &format!("{need} clean cycles and every mandatory threshold met"),
                    );
                }
                self.last_unmet = unmet;
            }
        }
    }

    fn check_dirty(&mut self) {
        let Some(dirty) = self.opt.dirty.as_mut() else {
            return;
        };
        match dirty() {
            Err(e) => {
                let question = format!("dirty working tree check failed: {e}");
                self.decide(&question, "continued (default)");
            }
            Ok(true) => self.decide(
                "dirty working tree",
                "continued with the changes left in place (default)",
            ),
            Ok(false) => {}
        }
    }

    /// The first hard cap reached, if any. An unmeasurable configured cap stops safely.
    fn cap_stop(&mut self) -> Option<String> {
        let cfg = self.opt.config.clone();
        if cfg.max_run_iterations > 0 && self.st.current_iteration >= cfg.max_run_iterations {
            return Some(format!("max_run_iterations = {}", cfg.max_run_iterations));
        }
        if cfg.max_wall_minutes > 0 {
            match self.elapsed_minutes() {
                Some(elapsed) if elapsed >= cfg.max_wall_minutes as f64 => {
                    return Some(format!(
                        "max_wall_minutes = {} ({elapsed:.1} minutes elapsed)",
                        cfg.max_wall_minutes
                    ));
                }
                Some(_) => {}
                None => {
                    return Some(
                        "max_wall_minutes could not be measured (invalid started_at)".into(),
                    );
                }
            }
        }
        if cfg.max_tokens > 0 && self.st.tokens_reported && self.st.tokens_used >= cfg.max_tokens {
            return Some(format!(
                "max_tokens = {} ({} tokens used)",
                cfg.max_tokens, self.st.tokens_used
            ));
        }
        None
    }

    /// Remaining wall-clock budget for the current run, if the cap is configured and readable.
    fn wall_remaining(&mut self) -> Option<Duration> {
        let cap = self.opt.config.max_wall_minutes;
        if cap == 0 {
            return None;
        }
        self.elapsed_minutes().map(|elapsed| {
            Duration::from_secs(cap.saturating_mul(60))
                .saturating_sub(Duration::from_secs_f64(elapsed.max(0.0) * 60.0))
        })
    }

    /// Minutes since `started_at`. `None` when it cannot be read, and that decision is recorded.
    fn elapsed_minutes(&mut self) -> Option<f64> {
        match DateTime::parse_from_rfc3339(&self.st.started_at) {
            Ok(start) => {
                let elapsed = (self.now() - start.with_timezone(&Utc)).num_milliseconds() as f64;
                Some((elapsed / 60_000.0).max(0.0))
            }
            Err(e) => {
                self.decide(
                    &format!("wall-clock cap: started_at unreadable ({e})"),
                    "run stopped because the configured wall-clock cap cannot be measured",
                );
                None
            }
        }
    }

    fn budget_lines(&mut self) -> Vec<String> {
        let cfg = self.opt.config.clone();
        let ended = self
            .cap_ended
            .clone()
            .unwrap_or_else(|| "none (the run did not reach a cap)".into());
        let wall = match self.elapsed_minutes() {
            Some(elapsed) => format!(
                "{elapsed:.1} minutes elapsed; max_wall_minutes = {}",
                cfg.max_wall_minutes
            ),
            None => "UNKNOWN (started_at unreadable)".into(),
        };
        let tokens = if self.st.tokens_reported {
            format!("{}; max_tokens = {}", self.st.tokens_used, cfg.max_tokens)
        } else {
            format!(
                "UNKNOWN (no step reported a count); max_tokens = {}",
                cfg.max_tokens
            )
        };
        vec![
            format!("Cap that ended the run: {ended}"),
            format!(
                "Iterations: {} of max_run_iterations = {}",
                self.st.current_iteration, cfg.max_run_iterations
            ),
            format!("Wall-clock: {wall}"),
            format!("Tokens used: {tokens}"),
        ]
    }

    /// Reads the learnings that share topics with this configuration, once per run.
    /// An unreadable file leaves the run without context, and that is recorded as a decision.
    fn load_context(&mut self) {
        let Some(path) = self.opt.learnings_path.clone() else {
            return;
        };
        let cfg = &self.opt.config;
        let mut texts: Vec<&str> = cfg.thresholds.iter().map(|t| t.name.as_str()).collect();
        texts.push(cfg.step_command.as_str());
        if let Some(step) = cfg.step.as_ref() {
            texts.push(step.command.as_str());
        }
        let query = learnings::topics_of(&texts);
        match learnings::read(&path) {
            Ok(records) => self.context = learnings::context_for(&records, &query),
            Err(e) => self.decide(
                &format!("learnings not read: {e}"),
                "run continued without learnings context (default)",
            ),
        }
    }

    /// Appends this run's record when at least one step started. A write failure is reported
    /// on the output and does not change the run's status.
    fn record_learnings(&mut self, status: &str, reason: &str) -> Result<(), DriverError> {
        let Some(path) = self.opt.learnings_path.clone() else {
            return Ok(());
        };
        if self.attempts == 0 {
            return Ok(());
        }
        let cfg = &self.opt.config;
        let mut texts: Vec<&str> = cfg.thresholds.iter().map(|t| t.name.as_str()).collect();
        texts.push(cfg.step_command.as_str());
        if let Some(step) = cfg.step.as_ref() {
            texts.push(step.command.as_str());
        }
        let record = Record {
            run_id: self.st.started_at.clone(),
            ended_at: self.now_rfc3339(),
            outcome: status.to_owned(),
            reason: reason.to_owned(),
            attempts: self.attempts,
            clean_steps: self.clean_steps,
            failures: self.run_failures.clone(),
            topics: learnings::topics_of(&texts).into_iter().collect(),
        };
        if let Err(e) = learnings::append(&path, &record) {
            writeln!(self.opt.out, "learnings not written: {e}")?;
        }
        Ok(())
    }

    /// Records this process as the live driver, with the current time.
    fn beat(&mut self) -> Result<(), DriverError> {
        self.st.driver_pid = i64::from(std::process::id());
        self.st.heartbeat_at = self.now_rfc3339();
        state::save(&self.opt.state_path, &self.st)?;
        Ok(())
    }

    /// Writes the end-of-run report, then saves the status. The report comes first, so a
    /// Stop hook that sees the state as not running also sees the report.
    fn finish(&mut self, status: &str, reason: &str) -> Result<(), DriverError> {
        let name = if status == "complete" {
            COMPLETION_REPORT_FILE
        } else {
            STOP_REPORT_FILE
        };
        // Read the budget first: measuring the clock can record a decision the report must list.
        let budget = self.budget_lines();
        let mut lines = vec![
            format!("# Loop report: {status}"),
            String::new(),
            format!("- Status: {status}"),
            format!("- Reason: {reason}"),
            format!("- Iterations run: {}", self.st.current_iteration),
            format!("- Written: {}", self.now_rfc3339()),
            String::new(),
            "## Decisions made by config defaults (no prompt)".into(),
        ];
        push_or_none(&mut lines, &self.decisions);
        lines.push(String::new());
        lines.push("## Last step failure".into());
        lines.push(
            self.last_failure
                .as_deref()
                .map_or_else(|| "- none".into(), |failure| format!("- {failure}")),
        );
        lines.push(String::new());
        lines.push("## Unmet mandatory thresholds".into());
        push_or_none(&mut lines, &self.last_unmet);
        lines.push(String::new());
        lines.push("## Budget (caps and usage)".into());
        lines.extend(budget);
        lines.push(String::new());
        lines.push(format!(
            "## Findings queued and not taken: {}",
            self.queue.len()
        ));
        lines.push(String::new());
        lines.push("## Candidate rules waiting for approval".into());
        let candidates = read_candidates(self.opt.learnings_path.as_deref());
        push_or_none(&mut lines, &candidates);

        write_report(&self.opt.report_dir, name, &lines)?;
        self.st.status = status.to_owned();
        state::save(&self.opt.state_path, &self.st)?;
        writeln!(self.opt.out, "run ended: {status} ({reason})")?;
        self.record_learnings(status, reason)?;
        Ok(())
    }

    /// Records a decision a config default settled. Each distinct decision is kept once.
    fn decide(&mut self, question: &str, chosen: &str) {
        let entry = format!("{question}: {chosen}");
        if !self.decisions.contains(&entry) {
            self.decisions.push(entry);
        }
    }

    fn now(&self) -> DateTime<Utc> {
        (self.opt.now)()
    }

    fn now_rfc3339(&self) -> String {
        self.now().to_rfc3339_opts(SecondsFormat::Secs, true)
    }

    /// Queues a finding, as a step would. Exposed for adapters that report findings out of band.
    pub fn record_finding(&mut self, finding: Finding) -> bool {
        self.queue.record(finding)
    }
}

fn push_or_none(lines: &mut Vec<String>, items: &[String]) {
    if items.is_empty() {
        lines.push("- none".into());
    }
    lines.extend(items.iter().map(|item| format!("- {item}")));
}

/// Exit decision of `plaesy loop`: a Completion succeeds, and any other status is an error.
///
/// # Errors
///
/// A run that did not complete.
pub fn exit_error(status: &str) -> Result<(), String> {
    if status == "complete" {
        return Ok(());
    }
    Err(format!(
        "loop run did not complete (status {status}); see the Stop Report in {LOOP_REPORT_DIR}"
    ))
}

#[cfg(test)]
#[path = "driver_test.rs"]
mod driver_test;
