# agent-status

Overlay for Windows: shows the status of all Claude Code sessions (VS Code, CLI, Desktop) and answers permission
requests, questions and plans with a click. The user interface is in German.

Design and decisions: [PLAN.md](PLAN.md). Look: [STYLE.md](STYLE.md) (both in German).

## Requirements

- Windows 10 or 11
- [Claude Code](https://claude.com/claude-code), signed in (VS Code extension, CLI or Desktop)
- [Git](https://git-scm.com/download/win)
- [Rust](https://rustup.rs) (current stable version, MSVC toolchain). If the Visual Studio Build Tools with
  `Desktop development with C++` are missing, `rustup-init` offers to install them.

Git and Rust are only needed if you build it yourself.

## Download

1. Download the ZIP from [Releases](https://github.com/xSporti/agent-status-overlay/releases/latest).
2. Extract it to `%LOCALAPPDATA%\Programs\agent-status`.
3. Set `$target` in PowerShell, then continue with steps 3 to 5 of [Setup](#setup):

```powershell
$target = "$env:LOCALAPPDATA\Programs\agent-status"
```

The exe files are not signed, so Windows SmartScreen may warn on first start.

## Setup

Run all commands in PowerShell.

**1. Clone and build**

```powershell
git clone https://github.com/xSporti/agent-status-overlay.git
cd agent-status-overlay
cargo build --release
```

**2. Copy to a permanent location**

This way you can later move the source folder or run `cargo clean` without breaking anything.

```powershell
$target = "$env:LOCALAPPDATA\Programs\agent-status"
New-Item -ItemType Directory -Force $target | Out-Null
Copy-Item target\release\agent-status.exe, target\release\agent-status-overlay.exe $target
```

**3. Add the hook and start**

```powershell
& "$target\agent-status.exe" install
& "$target\agent-status-overlay.exe"
```

`install` adds the hook for permission requests to `~/.claude/settings.json` (an existing file is backed up first) and
creates the Start menu entry `agent-status`. Both point to the folder of the exe that ran `install`.

**4. Enable autostart**

```powershell
Set-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name agent-status -Value "`"$target\agent-status-overlay.exe`""
```

The overlay now starts by itself at the next sign-in. To turn that off again:

```powershell
Remove-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name agent-status
```

**5. Check**

Start a new Claude Code session and give it a task. The overlay appears and shows it.
While no session is running, it stays hidden. The tray icon (possibly behind the `^` arrow) shows it anyway.

By default the overlay sits on `\\.\DISPLAY2`, without that one on another secondary monitor, otherwise on the only
monitor. Move it with the `‹` and `›` arrows or by dragging.

## Update

First quit the overlay through the tray icon (right click, `Beenden`), otherwise the exe cannot be overwritten. Then,
in the source folder:

```powershell
git pull
cargo build --release
$target = "$env:LOCALAPPDATA\Programs\agent-status"
Copy-Item target\release\agent-status.exe, target\release\agent-status-overlay.exe $target
& "$target\agent-status.exe" install
& "$target\agent-status-overlay.exe"
```

## Uninstall

Quit the overlay through the tray icon, then:

```powershell
$target = "$env:LOCALAPPDATA\Programs\agent-status"
& "$target\agent-status.exe" uninstall   # hook and Start menu entry
Remove-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name agent-status
Remove-Item -Recurse $target
Remove-Item -Recurse "$env:APPDATA\agent-status"   # settings and history
```

## Behavior

- A left click on the tray icon shows or hides the overlay, even when no session is running.
  Right click: `Anzeigen`/`Verstecken` (show/hide) and `Beenden` (quit). Windows puts new icons behind the `^` arrow at first.
- A hidden overlay stays hidden until you show it again. Sounds still play.
- Otherwise it is visible while a session is working, waiting or has finished within the last 24 hours.
- Each session shows title, age and one line: the current step or the result.
  A click expands the latest steps, your task, project and context size.
- If the answer ends with a question, the session shows as `Rückfrage` (follow-up question) in orange.
- The rings at the top show the 5-hour limit on the left and the weekly limit on the right, in percent. Hovering shows
  the name and the time until reset. They turn orange from 75 % and red from 90 %. Next to them: how many sessions are
  waiting, working and finished.
- If a session needs input, the whole card is orange. Follow-up questions and finished sessions turn gray after
  30 minutes and no longer count as waiting. Open permission requests stay orange.
- Two quiet tones mean a session needs input, a single tone means it is finished.
  The speaker button turns them off and on.
- `Erledigt` (done) lists finished sessions, including closed ones. `Leeren` (clear) tidies up.
  If only done sessions are left, the overlay collapses to a bar.
- Without a running overlay, Claude asks in VS Code as usual.
- VS Code and the overlay show the same request. The first answer wins.
- Dragging the bar moves the window, the `‹` and `›` arrows move it to the monitor on the left or right. Both are saved.

Settings: `%APPDATA%\agent-status\config.json`

| Field | Meaning | Default |
|---|---|---|
| `display` | Number from `\\.\DISPLAY<n>` | 2 |
| `right`, `top` | Distance from the right and top edge in pixels | 16 |
| `finished_minutes` | How long finished sessions keep a full card | 10 |
| `done_hours` | How long they are listed under `Erledigt`, counted from the end | 24 |
| `highlight_minutes` | How long follow-up questions and results stay colored | 30 |
| `usage_minutes` | Interval for fetching the limits while something is running (otherwise six times as long). `0` turns it off | 5 |
| `sound` | Sounds on or off | `true` |

Claude Code fetches the limits itself: the overlay calls `claude -p /usage` (costs no tokens) and then reads the cache
in `~/.claude.json`. It does not touch your login credentials. Should the call ever trigger a model request, the overlay
stops making it until restarted.

Finished sessions are stored next to the settings in `history.json`, with the task, the beginning of the last answer and
the latest steps (descriptions, otherwise also commands).

## Tests

```powershell
cargo test             # logic, pipe and UI without a window
python tests/e2e.py    # against real Claude Code, uses a few Haiku tokens
```

## License

[MIT](LICENSE)
