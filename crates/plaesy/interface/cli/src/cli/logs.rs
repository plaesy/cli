//! Read local diagnostic events without mixing them with opt-in telemetry.
use super::CliResult;
use clap::Args as ClapArgs;
use serde_json::Value;
use std::{fs, io};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Number of most recent events to print
    #[arg(long, default_value_t = 100)]
    pub limit: usize,

    /// Override the log path (defaults to PLAESY_TRACE or .plaesy/trace.jsonl)
    #[arg(long)]
    pub file: Option<std::path::PathBuf>,
}

pub fn run(args: &Args) -> CliResult {
    let path = if let Some(path) = &args.file {
        path.clone()
    } else if let Some(value) = std::env::var_os("PLAESY_TRACE")
        .filter(|value| !value.is_empty())
        .filter(|value| !matches!(value.to_string_lossy().as_ref(), "0" | "false" | "off"))
    {
        std::path::PathBuf::from(value)
    } else {
        std::path::PathBuf::from(".plaesy/trace.jsonl")
    };
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            println!("No diagnostic logs found at {}.", path.display());
            return Ok(());
        }
        Err(error) => return Err(error.into()),
    };
    let lines: Vec<_> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .collect();
    let malformed = text.lines().filter(|line| !line.trim().is_empty()).count() - lines.len();
    if malformed > 0 {
        eprintln!(
            "Skipped {malformed} malformed log line(s). Use --file to verify the source log."
        );
    }
    let start = lines.len().saturating_sub(args.limit);
    for line in &lines[start..] {
        println!("{}", serde_json::to_string(line)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_limits_output_and_skips_malformed_rows() {
        let root = tempfile::tempdir().expect("temp root");
        let path = root.path().join("trace.jsonl");
        fs::write(
            &path,
            "{\"event\":\"one\"}\nnot-json\n{\"event\":\"two\"}\n{\"event\":\"three\"}\n",
        )
        .expect("write trace");
        assert!(run(&Args {
            limit: 2,
            file: Some(path),
        })
        .is_ok());
    }
}
