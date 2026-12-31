use bloopfeed_core::prompt::{build_user_prompt, SYSTEM_PROMPT};

#[test]
fn system_prompt_defines_strict_json_contract() {
    assert!(SYSTEM_PROMPT.contains("ad_segments"));
    assert!(SYSTEM_PROMPT.contains("segment_offset"));
    assert!(SYSTEM_PROMPT.contains("confidence"));
    assert!(SYSTEM_PROMPT.to_lowercase().contains("advertisement"));
}

#[test]
fn user_prompt_contains_title_and_excerpt() {
    let prompt = build_user_prompt("My {Show}", "[1] hello\n[2] world");
    assert!(prompt.contains("My {Show}"));
    assert!(prompt.contains("[1] hello\n[2] world"));
    assert!(prompt.contains("JSON"));
}
