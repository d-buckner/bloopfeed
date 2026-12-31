use bloopfeed_core::auth::{
    generate_token, hash_password, hash_token, verify_password, verify_token_hash,
};

#[test]
fn password_hash_round_trips() {
    let hash = hash_password("correct horse battery staple").unwrap();
    assert_ne!(hash, "correct horse battery staple");
    assert!(verify_password("correct horse battery staple", &hash));
    assert!(!verify_password("wrong password", &hash));
}

#[test]
fn password_hash_uses_random_salt() {
    let a = hash_password("same password").unwrap();
    let b = hash_password("same password").unwrap();
    assert_ne!(a, b);
    assert!(verify_password("same password", &a));
    assert!(verify_password("same password", &b));
}

#[test]
fn verify_password_handles_invalid_hash() {
    assert!(!verify_password("anything", "not-a-hash"));
}

#[test]
fn tokens_are_random_and_url_safe() {
    let a = generate_token();
    let b = generate_token();
    assert_ne!(a, b);
    assert_eq!(a.len(), 43);
    assert!(a
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
}

#[test]
fn token_hash_is_stable_and_verifies() {
    let token = generate_token();
    let hash = hash_token(&token);
    assert_eq!(hash.len(), 64);
    assert_ne!(hash, token);
    assert_eq!(hash, hash_token(&token));
    assert!(verify_token_hash(&token, &hash));
    assert!(!verify_token_hash(&generate_token(), &hash));
    assert!(!verify_token_hash(&token, "short"));
}
