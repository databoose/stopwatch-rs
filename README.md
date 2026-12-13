# stopwatch
Basic graphical stopwatch (Iced), formerly a terminal UI.

Usage: `./stopwatch [label]` — the optional argument becomes the label of the
first timer when there is no saved state.

Multiple timers run simultaneously and keep counting while the app is
closed: state is autosaved to `timers.toml` next to the executable every
3 minutes and on quit, and elapsed time since the last save is restored
from the wall clock on startup.

## Shortcuts

| Key | Action |
| --- | --- |
| `ctrl + q` | Quit (confirmation prompt, then saves) |
| `ctrl + a` | Add timer (max 24) |
| `ctrl + d` | Delete selected timer |
| `ctrl + r` | Reset selected timer |
| `tab` | Next timer |
| `l` | Set label for timer |
| `h` | Toggle help |
| `↑` / `↓` | Increase / decrease UI FPS |
| `esc` | Cancel label input / confirmation |
| `ctrl + p` | Show debug log |

Every shortcut is also available as a button, and clicking a timer card
selects it.
