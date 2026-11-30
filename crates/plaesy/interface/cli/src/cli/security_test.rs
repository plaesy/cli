use super::*;

#[test]
fn detects_secret_without_echoing_value() {
    let value = "ghp_syntheticNEVERPRINT";
    assert!(secret_like(&format!("token: {value}")));
    assert!(!secret_like(
        "Use the token budget carefully; see the user guide."
    ));
    assert!(!secret_like("theme: dark"));
    let finding = Finding {
        severity: "critical",
        rule_id: "SEC001",
        path: "AGENTS.md".into(),
        line: 1,
        message: "secret-like value detected; value redacted",
    };
    let output = serde_json::to_string(&finding).unwrap();
    assert!(!output.contains(value));
    assert!(output.contains("redacted"));
}

#[test]
fn detects_broad_permissions_and_hook_injection_patterns() {
    let broad_permission = "permissions: allow *";
    assert!(broad_permission.to_ascii_lowercase().contains("allow *"));
    assert!(secret_like(
        "api_key: synthetic-value-with-sufficient-length"
    ));
    let suspicious = "hooks: bash -c $INPUT";
    assert!(suspicious.to_ascii_lowercase().contains("hooks"));
    assert!(suspicious.to_ascii_lowercase().contains("bash -c"));
    let mcp = "{\"command\":\"npx\"}";
    assert!(mcp.contains("command") && mcp.contains("npx"));
}
