//! `plaesy workflow run`: an investigate, build, and compare workflow from a spec file
//! (spec R12, R13).
//!
//! The spec lists stages (one absolute program and its arguments each) and criteria that
//! compare a stage's structured result with an expected value. The spec is repository content
//! and is not trusted to grant anything:
//!
//! - every program must be approved with `plaesy approvals approve exec:<absolute program>`,
//!   and each decision is written to `.plaesy/audit.log`;
//! - external effects must be enabled for this deployment with `PLAESY_EXTERNAL_EFFECTS=1`;
//! - stage progress and evidence go to `.plaesy/workflow.log`. Running the same run id again
//!   resumes it: done stages are not repeated, and a non-idempotent stage that was interrupted
//!   by a restart stops the run instead of running twice.
//!
//! The command exits with status 0 only when the verdict is `pass`.

use super::{approvals::audit_at, common::find_root, CliResult};
use clap::{Args as ClapArgs, Subcommand};
use plaesy_adapter_runstore::RunLog;
use plaesy_adapter_runtime::adapter::CancelFlag;
use plaesy_adapter_runtime::runtime::native::{NativeProcessAdapter, ENV_ALLOWLIST};
use plaesy_domain_workflow::investigate::{
    compare, criterion_results, execute, validate_stages, Criterion, CriterionResult, Evidence,
    Field, Report, StageRunner, StageSpec, Stop, Verdict,
};
use plaesy_domain_workflow::policy::approvals::ApprovalStore;
use plaesy_domain_workflow::policy::{may_run, Effect};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Default stage timeout when the spec gives none.
const DEFAULT_TIMEOUT_SECS: u64 = 60;

#[derive(Debug, ClapArgs)]
#[command(arg_required_else_help = true)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the stages in a spec file, resuming a run that already started, then print the
    /// evidence and the verdict of its criteria.
    Run {
        /// Workflow spec (JSON). Relative `work_dir` values resolve against its folder.
        #[arg(long)]
        spec: PathBuf,
        /// Run id. Defaults to the spec's `name`. Running the same id again resumes it.
        #[arg(long)]
        run: Option<String>,
    },
}

pub fn run(args: &Args) -> CliResult {
    match &args.command {
        Command::Run { spec, run } => run_spec(&find_root()?, spec, run.as_deref()),
    }
}

/// One stage as the runner needs it.
#[derive(Debug, Clone)]
struct Plan {
    program: PathBuf,
    args: Vec<String>,
    work_dir: PathBuf,
    timeout: Duration,
}

/// A parsed spec.
#[derive(Debug)]
struct Spec {
    name: String,
    stages: Vec<(StageSpec, Plan)>,
    criteria: Vec<Criterion>,
}

fn run_spec(root: &Path, spec_path: &Path, run_override: Option<&str>) -> CliResult {
    let text = std::fs::read_to_string(spec_path)
        .map_err(|error| format!("cannot read spec {}: {error}", spec_path.display()))?;
    let base = spec_path.parent().unwrap_or_else(|| Path::new("."));
    let spec = parse_spec(&text, base)?;
    let run_id = run_override.unwrap_or(&spec.name).to_owned();

    let dir = root.join(".plaesy");
    std::fs::create_dir_all(&dir)?;
    let log = RunLog::open(dir.join("workflow.log"));
    let stages: Vec<StageSpec> = spec.stages.iter().map(|(stage, _)| stage.clone()).collect();
    let plans = spec
        .stages
        .iter()
        .map(|(stage, plan)| (stage.id.clone(), plan.clone()))
        .collect();
    let mut runner = CommandRunner {
        root,
        approvals: ApprovalStore::new(RunLog::open(dir.join("approvals.log"))),
        external_effects: std::env::var("PLAESY_EXTERNAL_EFFECTS").is_ok_and(|v| v == "1"),
        plans,
    };
    let report = execute(&log, &run_id, &stages, &mut runner).map_err(|error| error.to_string())?;

    print_report(&spec.name, &run_id, &stages, &report);
    let results = criterion_results(&spec.criteria, &report.evidence);
    let verdict = compare(&spec.criteria, &report.evidence);
    for (criterion, (_, result)) in spec.criteria.iter().zip(&results) {
        println!(
            "criterion {} ({} {} = {}): {}",
            criterion.id,
            criterion.stage,
            field_name(criterion.field),
            criterion.expected,
            result_name(*result)
        );
    }
    println!("verdict: {}", verdict.as_str());
    if verdict == Verdict::Pass {
        Ok(())
    } else {
        Err(format!("workflow verdict is {}", verdict.as_str()).into())
    }
}

fn print_report(name: &str, run_id: &str, stages: &[StageSpec], report: &Report) {
    println!("workflow {name} run {run_id}");
    for stage in stages {
        match report.evidence.get(&stage.id) {
            Some(evidence) => println!(
                "stage {}: done exit={} sha256={} head={:?}",
                stage.id,
                evidence
                    .exit_code
                    .map_or_else(|| "none".to_owned(), |code| code.to_string()),
                &evidence.output_sha256[..12.min(evidence.output_sha256.len())],
                evidence.output_head
            ),
            None => println!("stage {}: {}", stage.id, stop_text(&report.stop, &stage.id)),
        }
    }
}

fn stop_text(stop: &Stop, stage: &str) -> String {
    match stop {
        Stop::Refused {
            stage: refused,
            reason,
        } if refused == stage => {
            format!("refused ({reason})")
        }
        Stop::Failed { stage: failed } if failed == stage => "failed".to_owned(),
        Stop::Interrupted { stage: interrupted } if interrupted == stage => {
            "interrupted by a restart; not repeated because the stage is not idempotent".to_owned()
        }
        _ => "not run".to_owned(),
    }
}

fn field_name(field: Field) -> &'static str {
    match field {
        Field::Exit => "exit",
        Field::OutputSha256 => "output_sha256",
        Field::OutputHead => "output_head",
    }
}

fn result_name(result: CriterionResult) -> &'static str {
    match result {
        CriterionResult::Pass => "pass",
        CriterionResult::Fail => "fail",
        CriterionResult::Unknown => "unknown",
    }
}

/// Runs stages as bounded native processes, after the approval gate.
struct CommandRunner<'a> {
    root: &'a Path,
    approvals: ApprovalStore<RunLog>,
    external_effects: bool,
    plans: BTreeMap<String, Plan>,
}

impl CommandRunner<'_> {
    fn plan(&self, stage: &StageSpec) -> Result<&Plan, String> {
        self.plans
            .get(&stage.id)
            .ok_or_else(|| format!("no plan for stage {}", stage.id))
    }
}

impl StageRunner for CommandRunner<'_> {
    fn admit(&mut self, stage: &StageSpec) -> Result<(), String> {
        let program = self.plan(stage)?.program.clone();
        let action = format!("exec:{}", program.display());
        let approved = self
            .approvals
            .is_approved(&action)
            .map_err(|error| error.to_string())?;
        let decision = may_run(Effect::External, approved, self.external_effects);
        let (allowed, reason) = match decision {
            Ok(()) => (true, "approved"),
            Err(block) => (false, block.reason()),
        };
        audit_at(self.root, &action, allowed, reason).map_err(|error| error.to_string())?;
        decision.map_err(|block| block.reason().to_owned())
    }

    fn run(&mut self, stage: &StageSpec) -> Result<Evidence, String> {
        let plan = self.plan(stage)?.clone();
        let adapter = NativeProcessAdapter::new(
            plan.program.clone(),
            plan.args.clone(),
            plan.work_dir.clone(),
            plan.timeout,
            vec![plan.program.clone()],
        )
        .with_external_effects(true);
        let captured = adapter.run_captured(&CancelFlag::new())?;
        let mut argv = vec![plan.program.display().to_string()];
        argv.extend(plan.args.iter().cloned());
        let env_keys = ENV_ALLOWLIST
            .iter()
            .filter(|name| std::env::var_os(name).is_some())
            .map(|name| (*name).to_owned())
            .collect();
        let digest: String = Sha256::digest(&captured.stdout)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Ok(Evidence::new(
            &stage.id,
            argv,
            env_keys,
            captured.exit_code,
            digest,
            &String::from_utf8_lossy(&captured.stdout),
        ))
    }
}

/// Parses the spec. Every stage has an absolute program. Criteria name existing stages and
/// known fields.
fn parse_spec(text: &str, base: &Path) -> Result<Spec, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|error| format!("spec is not valid JSON: {error}"))?;
    let name = required_str(&value, "name")?.to_owned();
    let stage_values = value
        .get("stages")
        .and_then(|v| v.as_array())
        .ok_or("spec needs a stages array")?;
    let mut stages = Vec::new();
    for item in stage_values {
        let id = required_str(item, "id")?.to_owned();
        let program = PathBuf::from(required_str(item, "program")?);
        if !program.is_absolute() {
            return Err(format!(
                "stage {id}: program must be an absolute path (no PATH lookup): {}",
                program.display()
            ));
        }
        let args = string_list(item, "args")?;
        let work_dir = base.join(optional_str(item, "work_dir")?.unwrap_or("."));
        let timeout_secs = match item.get("timeout_secs") {
            None => DEFAULT_TIMEOUT_SECS,
            Some(value) => value
                .as_u64()
                .filter(|secs| *secs > 0)
                .ok_or_else(|| format!("stage {id}: timeout_secs must be a positive integer"))?,
        };
        let idempotent = match item.get("idempotent") {
            None => false,
            Some(value) => value
                .as_bool()
                .ok_or_else(|| format!("stage {id}: idempotent must be true or false"))?,
        };
        stages.push((
            StageSpec {
                id: id.clone(),
                idempotent,
            },
            Plan {
                program,
                args,
                work_dir,
                timeout: Duration::from_secs(timeout_secs),
            },
        ));
    }
    let stage_specs: Vec<StageSpec> = stages.iter().map(|(stage, _)| stage.clone()).collect();
    validate_stages(&stage_specs)?;

    let mut criteria = Vec::new();
    if let Some(items) = value.get("criteria").and_then(|v| v.as_array()) {
        for item in items {
            let id = required_str(item, "id")?.to_owned();
            let stage = required_str(item, "stage")?.to_owned();
            if !stage_specs.iter().any(|spec| spec.id == stage) {
                return Err(format!("criterion {id}: unknown stage {stage}"));
            }
            let field_text = required_str(item, "field")?;
            let field = Field::parse(field_text)
                .ok_or_else(|| format!("criterion {id}: unknown field {field_text}"))?;
            let expected = required_str(item, "expected")?.to_owned();
            criteria.push(Criterion {
                id,
                stage,
                field,
                expected,
            });
        }
    }
    Ok(Spec {
        name,
        stages,
        criteria,
    })
}

fn required_str<'a>(value: &'a serde_json::Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("missing or empty string field: {key}"))
}

fn optional_str<'a>(value: &'a serde_json::Value, key: &str) -> Result<Option<&'a str>, String> {
    match value.get(key) {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .map(Some)
            .ok_or_else(|| format!("{key} must be a string")),
    }
}

fn string_list(value: &serde_json::Value, key: &str) -> Result<Vec<String>, String> {
    match value.get(key) {
        None => Ok(Vec::new()),
        Some(v) => v
            .as_array()
            .ok_or_else(|| format!("{key} must be an array of strings"))?
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{key} must be an array of strings"))
            })
            .collect(),
    }
}

#[cfg(test)]
#[path = "workflow_test.rs"]
mod workflow_test;
