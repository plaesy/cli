// Dibuat dari flow-ir/1 "kind-branch-one" (flw_kind_branch_one). Jangan diedit manual.
#![allow(dead_code, unused_imports, unreachable_code)]
use serde_json::{json, Value};
use std::collections::HashMap;
use std::thread::sleep;
use std::time::Duration;

/// Galat satu modul: nama modul dan pesan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowError {
    pub module: String,
    pub message: String,
}

/// Pemanggil operasi. Implementasi nyata berada di luar kode yang dihasilkan.
pub trait ActionRunner {
    fn action(&self, operation: &str, inputs: &Value, timeout_secs: u64) -> Result<Value, String>;
}

/// Kebijakan retry eksponensial dari flow-ir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_secs: u64,
    pub multiplier: u64,
    pub cap_secs: u64,
}

fn with_retry<F>(policy: Option<&RetryPolicy>, mut call: F) -> Result<Value, String>
where
    F: FnMut() -> Result<Value, String>,
{
    let Some(policy) = policy else {
        return call();
    };
    let mut delay = policy.base_secs;
    let mut attempt = 1u32;
    loop {
        match call() {
            Ok(value) => return Ok(value),
            Err(error) if attempt >= policy.max_attempts => return Err(error),
            Err(_) => {
                sleep(Duration::from_secs(delay.min(policy.cap_secs)));
                delay = delay.saturating_mul(policy.multiplier);
                attempt += 1;
            }
        }
    }
}

/// Membaca field bertingkat. Field yang tidak ada menghasilkan `null`.
fn dig(value: &Value, keys: &[&str]) -> Value {
    let mut current = value;
    for key in keys {
        match current.get(*key) {
            Some(next) => current = next,
            None => return Value::Null,
        }
    }
    current.clone()
}

#[allow(unused_mut, unused_variables)]
pub fn kind_branch_one(input: &Value, runner: &dyn ActionRunner) -> Result<HashMap<String, Value>, FlowError> {
    let mut scope: HashMap<String, Value> = HashMap::new();
    let value = with_retry(None, || runner.action("billing.get_invoice", &json!({ "id": dig(input, &["invoice_id"]) }), 0)).map_err(|message| FlowError { module: "m1".to_owned(), message })?;
    scope.insert("m1".to_owned(), value);
    if dig(scope.get("m1").unwrap_or(&Value::Null), &["invoice", "status"]) == json!("draft") {
        scope.insert("m3".to_owned(), json!({ "status": json!("draft") }));
    } else {
        scope.insert("m4".to_owned(), json!({ "status": json!("other") }));
    }
    Ok(scope)
}
