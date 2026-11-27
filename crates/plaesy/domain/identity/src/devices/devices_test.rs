use super::*;

const NOW: u64 = 1_000_000;

fn device(token: &str) -> Device {
    enroll(
        "dev_000000000001",
        "ponsel",
        vec![Scope {
            project: "prj_alpha".to_owned(),
            permissions: vec![Permission::Read],
        }],
        token,
        NOW,
        DEFAULT_TOKEN_TTL_SECS,
    )
}

#[test]
fn token_and_code_have_expected_shape() {
    let token = token_from_entropy(&[0xab; 32]);
    assert!(token.starts_with(TOKEN_PREFIX));
    assert_eq!(token.len(), TOKEN_PREFIX.len() + 64);

    let code = pairing_code_from_entropy(&[7u8; 64]).expect("enough entropy");
    assert!(code.starts_with(PAIRING_PREFIX));
    assert_eq!(code.len(), PAIRING_PREFIX.len() + PAIRING_LEN);
    assert!(code[PAIRING_PREFIX.len()..]
        .bytes()
        .all(|byte| PAIRING_ALPHABET.contains(&byte)));
}

#[test]
fn pairing_code_skips_biased_bytes_and_needs_enough_entropy() {
    // Byte 255 dibuang; 0 dan 1 memberi dua karakter pertama.
    let mut entropy = vec![255u8; 4];
    entropy.extend([0u8, 1u8]);
    entropy.extend(vec![2u8; PAIRING_LEN]);
    let code = pairing_code_from_entropy(&entropy).expect("code");
    assert_eq!(&code[PAIRING_PREFIX.len()..PAIRING_PREFIX.len() + 2], "AB");
    assert!(pairing_code_from_entropy(&[0u8; 5]).is_none());
}

#[test]
fn stored_secrets_are_hashes_not_plaintext() {
    let token = token_from_entropy(&[1; 32]);
    let record = device(&token);
    assert_ne!(record.token_hash, token);
    assert_eq!(record.token_hash, hash_secret(&token));
    assert_eq!(record.token_hash.len(), 64);
}

#[test]
fn current_token_is_accepted_until_expiry() {
    let token = token_from_entropy(&[2; 32]);
    let record = device(&token);
    assert_eq!(authenticate(&record, &token, NOW + 1), Ok(()));
    assert_eq!(
        authenticate(&record, &token, record.token_expires_at),
        Err(AuthError::Expired)
    );
}

#[test]
fn wrong_token_is_unknown_and_revoked_device_is_refused() {
    let token = token_from_entropy(&[3; 32]);
    let mut record = device(&token);
    assert_eq!(
        authenticate(&record, "plt_salah", NOW),
        Err(AuthError::Unknown)
    );
    revoke(&mut record, NOW + 5);
    assert_eq!(
        authenticate(&record, &token, NOW + 6),
        Err(AuthError::Revoked)
    );
}

#[test]
fn revoking_twice_keeps_the_first_time() {
    let mut record = device("plt_x");
    revoke(&mut record, NOW + 1);
    revoke(&mut record, NOW + 9);
    assert_eq!(record.revoked_at, Some(NOW + 1));
}

#[test]
fn rotation_keeps_old_token_for_grace_only() {
    let old = token_from_entropy(&[4; 32]);
    let new = token_from_entropy(&[5; 32]);
    let mut record = device(&old);
    rotate(&mut record, &new, NOW + 10, DEFAULT_TOKEN_TTL_SECS).expect("rotate");

    assert_eq!(authenticate(&record, &new, NOW + 11), Ok(()));
    assert_eq!(authenticate(&record, &old, NOW + 11), Ok(()));
    let after_grace = NOW + 10 + ROTATION_GRACE_SECS;
    assert_eq!(
        authenticate(&record, &old, after_grace),
        Err(AuthError::Expired)
    );
    assert_eq!(authenticate(&record, &new, after_grace), Ok(()));
}

#[test]
fn revoked_device_cannot_rotate() {
    let mut record = device("plt_x");
    revoke(&mut record, NOW);
    assert_eq!(
        rotate(&mut record, "plt_y", NOW + 1, DEFAULT_TOKEN_TTL_SECS),
        Err(AuthError::Revoked)
    );
}

#[test]
fn pairing_redeems_once_within_its_window_and_ignores_case() {
    let code = "PAIR-ABCDEFGHJKMN";
    let scopes = vec![Scope {
        project: "prj_alpha".to_owned(),
        permissions: vec![Permission::Read, Permission::Write],
    }];
    let mut pairing = new_pairing(code, scopes.clone(), NOW);
    assert_eq!(
        redeem_pairing(&mut pairing, "pair-abcdefghjkmn ", NOW + 1),
        Ok(())
    );
    assert_eq!(pairing.scopes, scopes);
    assert_eq!(
        redeem_pairing(&mut pairing, code, NOW + 2),
        Err(PairingError)
    );
}

#[test]
fn pairing_refuses_wrong_or_expired_code() {
    let code = "PAIR-ABCDEFGHJKMN";
    let mut pairing = new_pairing(code, Vec::new(), NOW);
    assert_eq!(
        redeem_pairing(&mut pairing, "PAIR-ZZZZZZZZZZZZ", NOW + 1),
        Err(PairingError)
    );
    assert_eq!(pairing.redeemed_at, None);
    assert_eq!(
        redeem_pairing(&mut pairing, code, NOW + PAIRING_TTL_SECS),
        Err(PairingError)
    );
}

#[test]
fn scope_parse_accepts_project_and_permissions() {
    let scope = Scope::parse("prj_alpha:read,write,read").expect("scope");
    assert_eq!(scope.project, "prj_alpha");
    assert_eq!(scope.permissions, vec![Permission::Read, Permission::Write]);
    assert!(Scope::parse("alpha:read").is_err());
    assert!(Scope::parse("prj_Alpha:read").is_err());
    assert!(Scope::parse("prj_alpha:admin").is_err());
    assert!(Scope::parse("prj_alpha").is_err());
    assert!(Scope::parse(&format!("prj_{}:read", "a".repeat(59))).is_err());
}

#[test]
fn constant_time_eq_matches_plain_equality() {
    assert!(constant_time_eq(b"abc", b"abc"));
    assert!(!constant_time_eq(b"abc", b"abd"));
    assert!(!constant_time_eq(b"abc", b"ab"));
}
