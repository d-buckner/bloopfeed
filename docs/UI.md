# bloopfeed UI design

The UI is a quiet control room. A user adds a feed, copies the RSS link, sees
that new episodes are ready, and leaves. The interface stays neutral. Color
appears for actions, status, and results.

## Tokens

- Canvas: `#f9fafb` light, `#040a18` dark.
- Surface: `#ffffff` light, `#0f172a` dark.
- Ink: `#111827` light, `#f8fafc` dark. Muted ink: `#4b5563`, `#d6dfec`.
- Hairline: `#e5e7eb`, strong `#d1d5db`.
- Accent: `#2563eb` (hover `#1d4ed8`) for primary actions, focus, and
  selected items only.
- Danger: `#dc2626` (hover `#b91c1c`) for destructive actions only.
- Status tints: amber for paused and warning, green for ready, sky for
  processing, red for failed.

Use CSS custom properties for both themes. Do not write per-class dark mode
overrides. Role classes flip with the theme.

## Type and layout

- System sans for all copy. System mono with `tabular-nums` for durations,
  timestamps, sizes, and logs.
- Headline 24px/32px 600. Section title 18px/28px 600. Body 14px/20px.
  Labels 12px/16px 500.
- 48px header. Content panes scroll on their own inside `100dvh`.
- Above 1024px, home is a split view with the feed list on the left and the
  selected feed on the right. Below 1024px, the feed detail is a full-width
  panel with a back button.
- Cards use 8px corners and a hairline border. Controls use 6px corners and are
  36px tall, or 30px for compact controls. Status chips are pill shaped.
- Touch targets are at least 44px on coarse pointers.

## Components

- Primary button: accent fill, white label, scale to 0.96 on press.
- Secondary button: surface fill, strong hairline border.
- Danger button: danger fill, used only in confirmation dialogs.
- Input: surface fill, strong hairline border, accent border and soft halo on
  focus.
- Status chip: tinted background with matching dark ink, always with a text
  label.
- Feed card: 48px artwork, title, author, episode count, status summary.
  Selected card has an accent border and inset ring.
- Episode row: title, release date, duration, status chip, process action
  (Clean now, Retry, or Re-clean), and a small result summary when ads were removed.

## Pages

- Feeds home: add feed form, feed cards, selected feed episodes, RSS URL copy
  button, refresh button, feed settings.
- Discover: search the catalog, browse all shows with genre, studio, language,
  episode length, episode count, last updated, explicit, and library filters,
  open genre, studio, and show pages, or paste an RSS URL. Adding a show opens
  the backfill step: new episodes only, the latest 10 episodes, or all episodes.
- Jobs: active jobs with step and progress, recent jobs with status and error.
  Numbers update with tabular digits.
- Settings: sections for LLM, transcription, processing, and server. Fields
  locked by environment variables are disabled and show the variable name.
- Login: centered card with a local username and password form and an SSO
  button when the server enables OIDC. Hide the form when local login is off.
  Show a short error message when the SSO callback fails.

## Motion

Use short entrances with a light overshoot for cards and popovers, and plain
fast exits. Do not animate data values. Respect `prefers-reduced-motion: reduce`
for every transition. Keep the result summaries to one small touch of color
or motion per region.
