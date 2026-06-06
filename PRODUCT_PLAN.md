# Wayfinder — Product Plan

## Product identity

Wayfinder is Friction Lab's interactive CLI navigation tool for macOS.
It lets developers browse, open, copy paths, `cd` into folders, and reveal files in Finder — all from the terminal.

Command: `way`
Language: Rust
Platform: macOS
Shell integration: zsh (required for `cd`, `open`, `copy path` actions)
Installer: `./scripts/install.sh`
Release distribution: zip bundle with `way`, `install.sh`, and `README.md`
Release packager: `./scripts/package-release.sh`

---

## Current stage

**MVP — maintenance and hardening / release-candidate candidate**

- Feature expansion: **paused**
- Priority: harden, document, test, collect feedback
- New features require real user feedback and a clear user request

---

## What Wayfinder is

- A keyboard-driven directory navigator launched from the terminal
- A fast way to `cd`, open files, copy paths, and reveal items in Finder
- A local fuzzy filter for the current directory
- A global search across developer folders (Desktop, Documents, Downloads)
- A two-engine global search: Wayfinder index and Spotlight fallback

## What Wayfinder is not

- Not a full file manager
- Not a file editor
- Not a network or remote filesystem browser
- Not a GUI application
- Not a replacement for `find`, `fd`, or Spotlight search
- Not a cross-platform tool (macOS only)

---

## Current MVP scope (frozen)

### Navigation
- Launch at the current working directory (no-arg launch)
- Browse a directory listing with fuzzy local search
- Navigate up/down with arrow keys
- Enter a folder (`Enter`)
- Go up a level (`Esc`)

### Actions (Tab → action mode)
- `c` — cd to the selected folder or the selected file's parent (`cd:/path`)
- `o` — open the selected item with the default macOS app (`open:/path`)
- `p` — copy the path to clipboard (`copy:/path`)
- `s` — reveal the selected item in Finder (direct, no shell integration required)
- `q` — quit from action mode
- `Esc` / `Tab` — cancel action mode, return to browse

### Direct actions (no shell integration required)
- `Enter` on a file — opens the file with macOS `open`
- `Tab` then `s` — reveals in Finder with `open -R`
- `Ctrl+C` — emergency quit from any mode

### Search
- Local search: fuzzy filter of the current directory
- Global search: Wayfinder index (default) or Spotlight fallback
- Toggle scope: `Tab` → `f`
- Switch engine: `Option+r`
- Rebuild index: `Tab` → `r`

### Shell integration
- zsh wrapper handles `cd:`, `open:`, `copy:` protocol strings
- Single public installer: `./scripts/install.sh`
- Release zip is the expected RC distribution path
- Installer places the binary at `~/.local/bin/way`
- Legacy PathPilot cache migration supported

### Release packaging
- Maintainer packaging is produced by `./scripts/package-release.sh`
- Generated artifacts live under `/releases/`
- `/releases/` is ignored by Git

---

## Frozen features

The following are complete and not scheduled for expansion:

- Two-pane mode or split views
- Bookmarks / pinned paths
- File operations (rename, delete, move, create)
- Git status overlays
- Custom themes or color configuration
- Plugin system
- Fish or bash shell integration (zsh only for now)
- Windows or Linux support
- Tree view
- Preview pane

---

## Deferred features (feedback-gated)

These may be considered only if real user feedback confirms demand:

- Custom global search roots via `wayfinder.toml`
- Fish or bash shell integration
- Additional keyboard shortcuts
- Sort modes (by date, size)
- Multi-select
- Jump list / history

Proposed config path (deferred): `~/Library/Application Support/Friction Lab/Wayfinder/wayfinder.toml`

---

## Audit rules

Before any change:
1. Read the affected file(s) before editing.
2. Do not add features beyond the frozen MVP scope.
3. Fix only clear bugs or release-blocking friction.
4. Do not redesign the TUI layout.
5. Do not add network, GUI, or cross-platform code.
6. Preserve the existing test suite; add tests for any bug fix.
7. Do not commit without running `cargo build`, `cargo test`, and `cargo clippy`.

---

## Release-candidate checklist

### Must-pass before RC

- [ ] `cargo build` — clean
- [ ] `cargo test` — all pass
- [ ] `cargo clippy` — no warnings
- [ ] `./scripts/install.sh` is the single public install path for RC users
- [ ] Release zip contains `way`, `install.sh`, and `README.md`
- [ ] `./scripts/package-release.sh` produces the RC zip under `/releases/`
- [ ] Installer places the binary at `~/.local/bin/way`
- [ ] Installer updates `~/.zshrc` idempotently for PATH and shell integration
- [ ] No-arg launch opens at the current working directory
- [ ] `q` in browse/search mode types into the search (does NOT quit)
- [ ] `q` in action mode quits cleanly
- [ ] `Ctrl+C` quits from any mode
- [ ] `Enter` on a file opens it with macOS `open`
- [ ] `Enter` on a folder navigates into it
- [ ] `Esc` with a query clears the query
- [ ] `Esc` with an empty query goes up one level (local) or returns to local (global)
- [ ] `Tab` → `c` cd works with shell integration
- [ ] `Tab` → `o` open works with shell integration
- [ ] `Tab` → `p` copy path works with shell integration
- [ ] `Tab` → `s` reveal in Finder works without shell integration
- [ ] Single installer runs cleanly on a fresh shell
- [ ] Single installer is idempotent (re-running does not duplicate the managed blocks)
- [ ] Legacy PathPilot cache migration does not crash
- [ ] Global search toggles correctly between local and global scope
- [ ] Global index rebuild works from action mode
- [ ] Spotlight engine fallback works
- [ ] Missing or deleted directory handled gracefully (error shown, no panic)
- [ ] Symlinks are not followed (invisible in listing)
- [ ] Terminal resize is handled (no crash, re-renders on next tick)
- [ ] README documents the correct `q` behavior (types into search in browse mode)

### Nice to have before RC

- [ ] Smoke test on a fresh macOS install (no prior Wayfinder state)
- [ ] Smoke test with an empty home directory (no Desktop/Documents/Downloads)
- [ ] Verify `type way` shows a function after shell integration install
- [ ] Verify `way` binary path in shell wrapper matches actual install location

---

## Feedback-driven roadmap

All roadmap decisions must come from real user feedback.

Do not add features because they seem useful. Do not add features to match other tools.

Collect feedback from:
- Direct user reports
- GitHub issues (when the repo is public)
- Internal Friction Lab usage

Only promote a deferred feature to active development when:
1. Multiple users independently request it, OR
2. It is needed to unblock a critical workflow

---

## Next actions

1. Complete release-candidate hardening pass (current)
2. Run the RC checklist manually on a clean machine
3. Tag `v0.1.0-rc1` when checklist passes
4. Distribute to a small set of real users
5. Collect feedback for 2–4 weeks
6. Triage feedback; decide what (if anything) to build next
