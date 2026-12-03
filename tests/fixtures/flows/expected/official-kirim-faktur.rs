// Dibuat dari flow-ir/1 "kirim-faktur" (flw_01J9Z3K8). Jangan diedit manual.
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
pub fn kirim_faktur(input: &Value, runner: &dyn ActionRunner) -> Result<HashMap<String, Value>, FlowError> {
    let mut scope: HashMap<String, Value> = HashMap::new();
    let value = with_retry(Some(&RetryPolicy { max_attempts: 3, base_secs: 1, multiplier: 2, cap_secs: 60 }), || runner.action("billing.get_invoice", &json!({ "id": dig(input, &["invoice_id"]) }), 30)).map_err(|message| FlowError { module: "m1".to_owned(), message })?;
    scope.insert("m1".to_owned(), value);
    if dig(scope.get("m1").unwrap_or(&Value::Null), &["invoice", "status"]) == json!("draft") {
        return Err(FlowError { module: "m3".to_owned(), message: "modul m3 (approval) belum didukung: kind \"approval\" di luar cakupan codegen-rust".to_owned() });
        // parallel=true: dijalankan berurutan
        for item in dig(scope.get("m1").unwrap_or(&Value::Null), &["invoice", "lines"]).as_array().cloned().unwrap_or_default() {
            return Err(FlowError { module: "m5".to_owned(), message: "modul m5 (action) belum didukung: on_error \"continue\" belum didukung".to_owned() });
        }
    } else {
        scope.insert("m7".to_owned(), json!({ "status": json!("skipped") }));
    }
    return Err(FlowError { module: "m6".to_owned(), message: "modul m6 (while) belum didukung: kind \"while\" di luar cakupan codegen-rust".to_owned() });
    return Err(FlowError { module: "m8".to_owned(), message: "modul m8 (subflow) belum didukung: kind \"subflow\" di luar cakupan codegen-rust".to_owned() });
    let value = with_retry(None, || runner.action("billing.send_invoice", &json!({ "id": dig(scope.get("m1").unwrap_or(&Value::Null), &["invoice", "id"]) }), 0)).map_err(|message| FlowError { module: "m9".to_owned(), message })?;
    scope.insert("m9".to_owned(), value);
    let value = with_retry(None, || runner.action("billing.notify_failure", &json!({ "invoice_id": dig(input, &["invoice_id"]) }), 0)).map_err(|message| FlowError { module: "m10".to_owned(), message })?;
    scope.insert("m10".to_owned(), value);
    Ok(scope)
}
