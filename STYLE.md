# Style

Look of the overlay: iOS notifications in dark mode. Neutral graphite, one accent color, subtle glass.
The values live in [theme.rs](crates/overlay/src/theme.rs). If code and this document differ, the code wins and the
document gets updated. UI texts exist in German and English, written side by side with `tr(german, english)`.

## Principles

1. **Calm.** Color carries meaning, never decoration. No gradients, no glow, no colorful surfaces.
2. **Only what needs the user stands out.** Orange means "your turn", red means "almost out". After 30 minutes,
   follow-up questions and results lose their color. Open permission requests keep it.
3. **One main action.** Each request has exactly one blue button. Everything else is gray.
4. **Readable before pretty.** Text has a contrast of at least 4.5:1, even over a white desktop.
5. **Quiet.** No permanent animation. The overlay sits beside the work, not on top of it.

## Colors

Surfaces are white or black veils, so they work on glass and on the opaque background.

| Token | Value | Use |
|---|---|---|
| `GLASS` | `#1C1C1E`, 86 % | Window over the blurred desktop |
| `SOLID` | `#1C1C1E` | Window when Windows offers no blur |
| `CARD` | White, 7 % | Card |
| `EDGE` | White, 9 % | Light edge of the card, 1 px |
| `FILL` | White, 11 % | Gray buttons, choice rows, icon buttons |
| `FILL_HOVER`, `FILL_PRESSED` | White, 14 % and 7 % | Hover, pressed |
| `INSET` | Black, 28 % | Input fields, commands, plans |
| `TEXT` | `#F5F5F7` | Titles and content |
| `MUTED` | `#BEBEC4` | Secondary info on window, card and `INSET` |
| `MUTED_ON_FILL` | `#E4E4E9` | Secondary info on `FILL` |
| `ACCENT` | `#0A6CE0` | Main button, check mark. Darker than the iOS blue so white text stays readable |
| `LINK` | `#84C1FF` | Links, focus ring |
| `WAITING` | `#FFB340` | Waiting and follow-up question: dot and text |
| `ALERT`, `ALERT_EDGE` | Orange, 15 % and 63 % | Surface and border of a card that needs input |
| `CRITICAL`, `CRITICAL_FILL` | `#FFADA6`, `#FF453A` | Text and ring from 90 % |
| `WORKING` | `#409CFF` | Working: open circle. Limit ring in the normal range |
| `FINISHED` | `#30D158` | Finished: dot only |

## Type

Segoe UI, for titles and buttons Segoe UI Semibold. SF Pro is not licensed for Windows.
Commands and plans use egui's monospace font.

| Token | Size | Use |
|---|---|---|
| `SIZE_BODY` | 13 | Titles, questions, buttons, fields |
| `SIZE_SMALL` | 11.5 | Preview, history, descriptions, commands |
| `SIZE_GAUGE` | 10.5 | Number in the limit ring |

## Dimensions

| Token | Value |
|---|---|
| `RADIUS_CARD` | 16 |
| `RADIUS_CONTROL` | 10, for buttons, fields, choice rows and `INSET` surfaces |
| `WINDOW_MARGIN`, `CARD_MARGIN` | 10 and 14 |
| `CARD_GAP`, `SECTION_GAP` | 8 between cards, 6 more between sections |
| `CONTROL_HEIGHT` | 34, minimum height of buttons and choice rows |
| `ICON_SIZE`, `GAUGE_SIZE` | 24 and 30 |
| `MARK_SIZE` | 8, status mark and history column |

The window is 400 wide. Windows draws its rounded corners and the shadow.

## Building blocks

New UI uses these functions from `theme.rs` instead of setting its own colors or radii.

| Function | Rule |
|---|---|
| `level`, `gauge` | Color and numbered ring for limits: normal, orange from 75 %, red from 90 %. Name and reset in the tooltip |
| `card` | One card per session. `alert` only when it is the user's turn. No card inside a card |
| `button` | `main` only for the main action. It sits left, "Deny" right, both equally wide |
| `choice` | The whole row is clickable, check mark on the right. Same look for single and multiple choice |
| `field` | Single-line input field with a hint |
| `icon` | Drawn symbol, 1.5 px line. Surface only on hover. Needs a name and a tooltip |
| `mark`, `count` | Status mark: open circle for running, otherwise a dot. The name is in the details or the tooltip |
| `timeline` | Steps on a line as in `git log --graph`, newest on top, your task open at the bottom |
| `chevron` | Shows that a row expands. The whole row takes the click |
| `lines` | Text with a fixed number of lines, then "…" |
| `row` | Clickable row: head of each session |
| `strong`, `small` | Semibold text and gray secondary info |

## Content

The preview only answers: what is it about, and what is happening now? Everything else is behind a click or hover.

- **Sentences instead of raw data.** Claude's own words and descriptions before commands and paths: "Reading theme.rs".
- **Preview:** title, age and at most one line. Working: current step. Finished: result or open question.
- **Details:** the latest steps, the task, then status, project, program and context. Only one session is open.
- **Done:** title and age only. One more line while a follow-up question is fresh.
- **Permission requests never truncate.** What the user allows is shown in full. Claude's description only adds to it.

## Sound

- Two rising tones: input needed. One tone: finished. There are no other sounds.
- Quiet and short, 10 % volume, under a second. The tones are generated in [sound.rs](crates/overlay/src/sound.rs).
- One sound per piece of news. Starting the overlay stays silent.

## States

- **Hover:** surface slightly lighter, main button slightly darker.
- **Pressed:** surface darker. Nothing moves or grows.
- **Disabled:** egui fades the element. Also applies to the 600 ms click lock after new requests.
- **Focus:** ring in `LINK`, 1.5 px. Custom-drawn elements need it too.

## Glass

The blur comes from `Window::blur` in [window.rs](crates/overlay/src/window.rs). The documented Windows effect
(`DWMWA_SYSTEMBACKDROP_TYPE`) turns opaque as soon as the window is inactive, which is the normal case here.
So the overlay uses the undocumented `SetWindowCompositionAttribute`. If it is missing, `SOLID` applies.
Only the window is glass. Cards get no blur of their own.

## Checking changes

1. `cargo test -p agent-status-overlay` checks behavior and contrast. Add new color pairs to the test in `theme.rs`.
2. `cargo run --example gallery -- <scene>` shows sample data. Scenes: `permission`, `question`, `plan`, `status`.
   Add `solid` to run without blur, `open` to include the details of the working session, `english` for the English
   texts.
3. Look at it over a light and a dark background.
