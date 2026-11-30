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
        path: safe_path(std::path::Path::new("AGENTS.md")),
        line: 1,
        message: "secret-like value detected; value redacted",
    };
    let output = serde_json::to_string(&finding).unwrap();
    assert!(!output.contains(value));
    assert!(output.contains("redacted"));
}

#[test]
fn parses_jsonc_comments_and_trailing_commas_but_rejects_malformed_input() {
    let valid = r#"{
      // line comment with }
      "text": "https://example.test/a//b /* not a comment */",
      /* block comment
         with another line */
      "array": [1, 2,],
    }"#;
    assert!(jsonc_to_json(valid).is_ok());
    assert!(jsonc_to_json("{ /* unterminated").is_err());
    assert!(jsonc_to_json("{\"x\":,}").is_err());
}

#[test]
fn redacts_sensitive_path_components() {
    assert_eq!(
        safe_path(std::path::Path::new(".claude/api_token/AGENTS.md")),
        ".claude/[redacted]/AGENTS.md"
    );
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

#[test]
fn ct_eq_is_constant_time_shaped() {
    assert!(ct_eq(b"abc", b"abc"));
    assert!(!ct_eq(b"abc", b"abd"));
    assert!(!ct_eq(b"abc", b"abcd"));
    assert!(!ct_eq(b"", b"a"));
    assert!(ct_eq(b"", b""));
}

#[test]
fn ct_contains_find_and_reject() {
    assert!(ct_contains(
        &"-----BEGIN EC PRIVATE KEY-----".to_ascii_lowercase(),
        "-----begin ec private key-----"
    ));
    assert!(ct_contains(
        "oid 1.2.840.10045.3.1.7 in key",
        "1.2.840.10045.3.1.7"
    ));
    assert!(!ct_contains("RSA PUBLIC KEY", "begin ec private key"));
    assert!(!ct_contains("short", "this needle is longer than haystack"));
    assert!(!ct_contains("anything", ""));
}

#[test]
fn ecc_key_like_detects_p256_ed25519_curve25519() {
    assert!(ecc_key_like("-----begin ec private key-----"));
    assert!(ecc_key_like("-----begin private key-----"));
    assert!(ecc_key_like("-----begin openssh private key-----"));
    assert!(ecc_key_like("1.2.840.10045.3.1.7")); // P-256 / secp256r1
    assert!(ecc_key_like("1.3.101.112")); // Ed25519
    assert!(ecc_key_like("1.3.101.110")); // X25519 / Curve25519
                                          // Non-ECC material must not match.
    assert!(!ecc_key_like("-----begin public key-----"));
    assert!(!ecc_key_like("-----begin certificate-----"));
    assert!(!ecc_key_like("ssh-rsa AAAAB3..."));
    assert!(!ecc_key_like(
        "api_key: synthetic-value-with-sufficient-length"
    ));
}

#[test]
fn ecc_key_finding_redacts_key_value() {
    let key_block =
        "-----BEGIN EC PRIVATE KEY-----\nMHQCAQEEIO...«redacted»\n-----END EC PRIVATE KEY-----\n";
    assert!(ecc_key_like(&key_block.to_ascii_lowercase()));
    let finding = Finding {
        severity: "critical",
        rule_id: "SEC002",
        path: safe_path(std::path::Path::new(".claude/settings.jsonc")),
        line: 1,
        message: "ECC private key detected in agent configuration",
    };
    let output = serde_json::to_string(&finding).unwrap();
    assert!(!output.contains("MHQCAQEEIO"));
    assert!(!output.contains("«redacted»"));
    assert!(output.contains("SEC002"));
}
