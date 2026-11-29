# Product

<!-- impeccable:product-schema 1 -->

## Platform

macos

Native macOS only (Rust, AppKit via objc2). Two surfaces: the terminal UI (`kat`) and a menu bar app (`kat ui`, planned). Design mockups are drawn in HTML on a claude.ai design canvas, but the shipping UI is native.

## Users

Developers on macOS. Mid-task, several times a day, they need to free a busy port (for example `:3000` held by a stale dev server) or quit memory-heavy apps fast, without hunting through Activity Monitor or `lsof`. Use is quick: open, act, close.

## Product Purpose

Quit running apps and stop processes that hold listening TCP ports, safely and in seconds. Success: the port is free or the app is gone, and nothing the user didn't mean to touch was harmed.

## Positioning

- **Readable port names.** Shows `next dev` in `~/code/shop` instead of `node 48211`.
- **Can't hurt yourself.** Finder, the exclude list, system processes, Docker/OrbStack, other users' processes and kat's own terminal are protected. Force quit and kill always confirm. One gate (`model::pick_targets`) decides every pid that gets a signal.
- **Free and has a cat.** Open source, installed with Homebrew, with a ginger pixel-art kitten mascot.

## Operating Context

- Installed with `brew install pregnantboy/tap/kat`; the menu bar app is started by `kat ui` and kept running at login with `brew services start kat`.
- No Apple Developer account: shipped as a Homebrew formula, not a signed `.app` cask.
- Two tabs: Apps (running apps with memory use) and Ports (listening TCP ports with name, project folder, pid).

## Capabilities and Constraints

- Apps: list, filter, select, polite quit, force quit (confirmed), show/hide background apps, sort by memory or name, exclusions from `~/.config/kat/exclude`.
- Ports: list listening TCP ports for the current user, stop (SIGTERM), kill (SIGKILL, confirmed), protected rows badged `this terminal`, `kat`, `other user`, `docker`, `system`.
- Pending quits show "quitting…"; a process that dies turns to dust; one still alive after 10s gets a "still open" notice.
- In the menu bar app there is no launching terminal, so the `this terminal` protection does not apply there.
- Undecided: native notifications (would need a `.app` bundle), global hotkey.

## Brand Commitments

- Name: `kat` (lowercase).
- The ginger pixel-art kitten (`src/kitten.rs`: 19×12 sprite; outline #5C3422, fur #F4A454, paws #FFF6E8, eyes #281C1C, inner ears #FF9EB2, blush #FFBABA, nose #E86080) is the mascot on every surface. It breathes, blinks, swats when a quit is sent, squints happily when a process dies.
- The kitten must never make destructive actions feel less serious.

## Evidence on Hand

- Real app icons are available at runtime (`apps::icon_png`). No testimonials, user counts or benchmarks exist; do not invent them.

## Product Principles

1. Safety before speed: protected things are visibly locked, destructive actions always confirm.
2. Name things the way a developer recognises them.
3. In and out in seconds: the common action is one click away.
4. Personality lives in the kitten's reactions to real events, never in the way of the task.
