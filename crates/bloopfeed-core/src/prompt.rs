pub const SYSTEM_PROMPT: &str = include_str!("prompt.md");

pub fn build_user_prompt(podcast_title: &str, transcript_excerpt: &str) -> String {
    format!(
        "You are analyzing \"{podcast_title}\".\n\
Return only the JSON contract from the system prompt for the transcript excerpt below.\n\n\
{transcript_excerpt}"
    )
}
