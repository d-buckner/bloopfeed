use bloopfeed_core::config::TranscribeConfig;
use bloopfeed_core::prompt::SYSTEM_PROMPT;
use bloopfeed_media::classifier::OpenAiClassifier;
use bloopfeed_media::transcribe::OpenAiTranscriber;
use std::path::PathBuf;

fn base_url() -> String {
    std::env::var("BLOOPFEED_LIVE_BASE_URL")
        .unwrap_or_else(|_| "https://inference.thebloud.org/v1".to_string())
}

fn api_key() -> Option<String> {
    std::env::var("BLOOPFEED_LIVE_API_KEY")
        .ok()
        .or_else(|| std::env::var("OPENAI_API_KEY").ok())
        .filter(|k| !k.trim().is_empty())
}

fn llm_model() -> String {
    std::env::var("BLOOPFEED_LIVE_LLM_MODEL").unwrap_or_else(|_| "qwen4-35b-a3b".to_string())
}

fn stt_model() -> String {
    std::env::var("BLOOPFEED_LIVE_STT_MODEL").unwrap_or_else(|_| "whisper-large-v3-turbo".to_string())
}

#[tokio::test]
#[ignore = "calls a live OpenAI-compatible endpoint"]
async fn live_llm_classifies_short_transcript() {
    let classifier = OpenAiClassifier::new(
        base_url(),
        api_key(),
        llm_model(),
        1024,
        120,
    )
    .unwrap();
    let user_prompt = "You are analyzing \"Live Test Podcast\".\n\
Return only the JSON contract from the system prompt for the transcript excerpt below.\n\n\
[TRANSCRIPT START]\n\
[0] This episode is brought to you by Acme Widgets. Use code SHOW for 20 percent off at acme.example.\n\
[8] Now back to the show. Today we talk about Rust.\n\
[TRANSCRIPT END]";

    let system_prompt = format!(
        "{SYSTEM_PROMPT}\n\
Allowed content_type values: technical_discussion, educational/self_promo, \
         promotional_external, transition.\n"
    );
    let response = classifier
        .classify(0, &system_prompt, user_prompt)
        .await
        .unwrap();
    assert!(!response.ad_segments.is_empty());
    println!("live llm response: {response:?}");
}

#[tokio::test]
#[ignore = "calls a live OpenAI-compatible endpoint"]
async fn live_stt_transcribes_fixture() {
    let fixture: PathBuf =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/count_0_99.mp3");
    if !fixture.exists() {
        eprintln!("skipping live STT: fixture missing at {}", fixture.display());
        return;
    }

    let transcriber = OpenAiTranscriber::new(300).unwrap();
    let config = TranscribeConfig {
        endpoint_id: None,
        base_url: base_url(),
        api_key: api_key(),
        model: stt_model(),
        language: Some("en".to_string()),
        timeout_secs: 300,
        chunk_mb: 24,
    };
    let transcript = transcriber.transcribe_file(&fixture, &config).await.unwrap();
    assert!(!transcript.segments.is_empty(), "expected transcript segments");
    println!(
        "live stt: language={:?} segments={}",
        transcript.language,
        transcript.segments.len()
    );
}
