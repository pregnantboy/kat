# kat ui: menu bar app

`kat ui` puts kat in the macOS menu bar. It has the same two tabs as the TUI (Apps and Ports), the same protection rules, and the same quit gate. The look is "Pocket pet" from the design canvas (https://claude.ai/artifact/2yRq8wrDnZsakSa2CPViLC) and `.impeccable/surfaces/kat-ui-menubar.md`.

## Running it

- `kat` with no argument opens the TUI, as before.
- `kat ui` starts the menu bar app in the background and returns, so closing the terminal doesn't close it. It re-runs itself as `kat ui --foreground` in a new session with stdio on `/dev/null`.
- `kat ui --foreground` stays attached. The Homebrew service (`brew services start kat`) uses it, because launchd's KeepAlive needs a process that doesn't fork away.
- One instance: the app holds an `flock` on `~/Library/Caches/kat/ui.lock`. A second `kat ui` finds the lock taken, posts the distributed notification `dev.pboy.kat.open`, and exits 0. The running one opens its popover when it gets that notification.
- `kat --help` and `kat --version` print short text. Any other argument prints the usage and exits 2.

## What stays the same as the TUI

- `Model` holds all state. The menu bar calls the same `Model` actions the TUI keys call (`set_tab`, `set_filter`, `set_cursor_pid`, `toggle_pid`, `toggle_all`, `toggle_hidden`, `set_sort`, `refresh_with_toast`, `request`, `confirm_yes`, `confirm_no`).
- No control passes a pid to act on. Rows only change selection or the cursor. Quit, Stop, Force Quit and Kill go through `Model::request`, which takes its targets from `pick_targets`, and the confirm sheet re-runs the gate on `confirm_yes`. `src/menubar/` never calls `apps::quit`, `apps::force_quit` or `ports::kill`.
- Protection: Finder and `~/.config/kat/exclude`, background apps with a `com.apple.*` or empty bundle ID, and the port badges (`kat`, `other user`, `docker`, `system`). Nothing launched the menu bar app, so there is no "this terminal": `terminal_pid` is `-1`.
- Pending quits, the 10 second "still open" message, dust on death, the refresh once dust settles, and the kitten's poses all come from `Model::tick` and `kitten::pose`.

## Status item and menu

- The status item shows a pixel-cat template image built at runtime from a 16×16 sprite, so it follows the menu bar's colour. No image files.
- Left click toggles the popover. The popover is transient: clicking outside closes it.
- Right click shows a native menu: Open kat in Terminal, Refresh, Sort by Memory, Sort by Name (checked one is current), Show Background Apps, Show Locked Ports (both checkable), Edit Exclusions…, Quit kat.
- "Launch at Login" is not in the menu. It needs a signed `.app`. `brew services start kat` does the same job, and the Homebrew caveats say so.
- Edit Exclusions… creates `~/.config/kat/exclude` with a comment if it's missing, then opens it with `open -t`. The exclude list is re-read each time the popover opens.

## Popover layout

400 pt wide. Its height follows the rows, up to 70% of the screen, after which the table scrolls. The whole popover is ginger, its arrow and outer edge included: a `Backdrop` view sits at the back of the popover's frame view, under the system material.

1. **Header (ginger shell, 92 pt).** Left: an inset LCD window with the full-colour kitten (the 19×12 sprite from `kitten.rs` at 4 pt per pixel) and one line of status. Right: the Apps / Ports segmented control with counts, and a refresh button.
2. **LCD body.** A search field ("Filter apps" / "Filter ports"), then the rows.
   - Apps row: checkbox, app icon, name, badge (`excluded`, `system`, `menu bar`, `helper`, `quitting…`), a 10-segment memory bar scaled to the largest visible row, and the size.
   - Ports row: checkbox, icon when the port belongs to an app bundle, `:port`, the readable name, the project or badge, and the pid.
   - Locked rows have a lock where the checkbox would be, and dim ink. Clicking a row moves the cursor; clicking the checkbox toggles selection. The cursor row is drawn LCD-inverted.
   - A pending row shows `quitting…` or `stopping…` in the status line colour. A gone row breaks into pixel dust over `kitten::PUFF_FOR`, then drops out at the next refresh.
   - Nothing matches the filter: "No apps match" / "No listening ports match".
3. **Footer (ginger shell).** Left: a switch, "Background 31" on Apps or "Locked 4" on Ports (the number is how many it would show). Right: a "Force Quit…" or "Kill…" button in danger red ink, and the primary "Quit N" or "Stop N" button. N counts the ticked rows `pick_targets` would act on. With nothing ticked the button reads just "Quit" or "Stop" and acts on the highlighted row, like Enter in the TUI. With nothing to act on, both buttons are disabled.

## Status line

Beside the kitten, first match wins. There is no separate notice line under the list.

- a problem, for its usual 3 seconds: `Slack still open (save dialog?)`, `Couldn't stop :3000 node`, `:3000 node still running, try Kill…`, a bad exclude file. Long ones wrap onto two lines. Confirmations such as `✓ Quitting Slack` and `↻ 12 apps · 5 ports` aren't shown.
- something pending: `quitting Slack` or `stopping :8765` (first label, then `+N`)
- a selection: `eyeing 1.9 GB` on Apps, `eyeing 2 ports` on Ports
- otherwise: `12 apps · 1.4 GB` or `5 ports`

## Force quit and kill

"Force Quit…" and "Kill…" open a sheet over the popover, in plain words and danger red, with no kitten: "Force quit 2 apps? Unsaved work is lost." or "Kill 1 process? It stops immediately.", then at most 8 names and "+N more", then Cancel (default, Esc) and the red action button. The action button calls `confirm_yes`, which re-runs the gate first.

## Look

Tokens live in `menubar::view::Palette`, one set for light and one for dark, following `NSApp.effectiveAppearance`:

| token | light | dark |
|---|---|---|
| shell | #E9823A | #7A3A14 |
| shell text | #2A1608 | #FFE9D6 |
| lcd | #DCE3C8 | #263022 |
| ink | #232A1C | #D6E4B4 |
| ink secondary | #4A5538 | #9DAA84 |
| danger | #B3261E | #FF8A80 |

Numbers (memory, ports, pids, counts, the status line) use the system font with fixed-width digits, medium weight, so columns line up. Names use the regular system font. An earlier build used the Pixelify Sans pixel font for numbers; it was hard to read at these sizes and was dropped.

The list scrolls freely. Only the arrow keys scroll it to the cursor; redraws from the timer leave the scroll position alone.

## Timing

While the popover is open, a timer calls `tick` every 250 ms, or every 80 ms while `animating()`. Closed, it ticks once a second only while something is pending, so the status is right on reopen. Opening the popover refreshes both lists.

## Code

- `src/menubar/view.rs`: pure. Turns `Model` into `Header`, `Row`s, `Footer` and `Sheet`. Unit tested like `model.rs`.
- `src/menubar/draw.rs`: AppKit custom views and table cells.
- `src/menubar/mod.rs`: `run(foreground)`, single instance, detach, status item, popover, menu, timer and target-action wiring.
