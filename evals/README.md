# Ad detection evals

Known episodes with ground-truth ad ranges. Use them to check that ad
detection removes every ad and to A/B test the system prompt.

## Fixtures

| File | Show | Ads |
|------|------|-----|
| `criminal-viral-photo.json` | Criminal | 3 blocks |
| `planet-money.json` | Planet Money | 4 blocks |
| `99pi.json` | 99% Invisible | 3 blocks |
| `daily.json` | The Daily | 4 blocks |
| `sysk.json` | Stuff You Should Know | 5 blocks |
| `rest-is-history.json` | The Rest Is History | 3 blocks |
| `pivot.json` | Pivot | 6 blocks |
| `freakonomics.json` | Freakonomics Radio | 2 blocks |
| `wtf.json` | WTF with Marc Maron | none (negative) |

Each fixture stores its transcript and `expected_ad_ranges`. Expect only
ad content. Adjacent transitions such as "we'll be right back" are
optional. Self-promotion for the show itself is excluded. See `notes`
in each fixture for edge cases.

## Run

Set the endpoint and model. There are no defaults:

    export BLOOPFEED_LIVE_BASE_URL=https://your-openai-compatible-host/v1
    export BLOOPFEED_LIVE_LLM_MODEL=your-model
    # optional: export BLOOPFEED_LIVE_API_KEY=...

Run all fixtures with the built-in prompt:

    cargo test -p bloopfeed-media --test prompt_eval \
      live_prompt_eval_on_known_episodes -- --ignored --nocapture

Run with a prompt file to A/B test:

    BLOOPFEED_EVAL_PROMPT_FILE=/tmp/prompt.txt \
    cargo test -p bloopfeed-media --test prompt_eval \
      live_prompt_eval_on_known_episodes -- --ignored --nocapture

Filter one fixture with `BLOOPFEED_EVAL_FILTER=99pi`.

## Pass rules

- Each expected ad range must be at least 98 percent covered, ignoring
  the first and last 2 seconds of the range.
- At most 3 seconds of predicted ads may fall outside the expected
  ranges plus 5 seconds on each side. Gaps of at most `merge_gap_secs`
  between expected ads are ignored because `plan_cuts` merges them.

## Add an episode

Add a JSON file with `name`, `podcast_title`, `title`, `duration_secs`,
`expected_ad_ranges`, `notes`, and `transcript` (the same structure as
the stored transcripts). An empty `expected_ad_ranges` is valid for an
ad-free episode.
