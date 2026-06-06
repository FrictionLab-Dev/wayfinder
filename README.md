# Wayfinder

Wayfinder is the Friction Lab directory navigator for macOS.

The preferred public command is `way`.

`way` is a Rust TUI directory navigator for macOS.

## Setup

Wayfinder has one public installer:

```sh
./scripts/install.sh
```

The installer:

- installs or replaces `~/.local/bin/way`
- uses a bundled `way` binary when one is shipped beside `install.sh`
- otherwise builds from source with Cargo
- installs the zsh shell integration automatically
- adds `~/.local/bin` to `PATH` in `~/.zshrc` if needed
- backs up `~/.zshrc` before changing managed Wayfinder blocks
- is safe to re-run when upgrading Wayfinder

### Release zip install

Release zip installs do not require Cargo.

```sh
unzip wayfinder-v0.1.0-rc1-macos-arm64.zip
cd wayfinder-v0.1.0-rc1-macos-arm64
./install.sh
source ~/.zshrc
way
```

### Source install

Source installs require Rust/Cargo.

```sh
git clone <repo-url>
cd wayfinder
./scripts/install.sh
source ~/.zshrc
way
```

After install, activate the shell function in your current terminal:

```sh
source ~/.zshrc
```

Or just open a new terminal.

Verify the preferred command:

```sh
type way
way
```

Notes:

- `./scripts/install.sh` is the only normal install path for this release candidate.
- Release zip installs use the bundled `way` binary beside `install.sh` and do not need Cargo.
- Source installs build `way` from source and do need Cargo.
- Re-running the installer is safe, idempotent, and replaces/upgrades the installed `~/.local/bin/way`.
- The wrapper uses a temp file plus `WAY_RESULT_FILE` because capturing stdout would break a full-screen TUI.
- `type way` should show a shell function after activation.
- The installed binary path is `~/.local/bin/way`.
- The installer automatically installs shell integration for `Tab` then `c`, `Tab` then `o`, and `Tab` then `p`.
- `Tab` then `c` requires shell integration because the binary cannot change the parent shell by itself.
- `Enter` on a file and `Tab` then `s` are direct Rust/macOS actions and do not need the shell wrapper.

## Maintainer release packaging

```sh
./scripts/package-release.sh v0.1.0-rc1 macos-arm64
```

This creates a release zip under `releases/<version>/`.

## Search scopes

Wayfinder now has two integrated search scopes that share the same search field:

- Local search filters only the current folder level.
- Global search uses the Wayfinder index by default.
- Spotlight acts as a macOS fallback engine.

Toggle scope with:

```text
Tab → f
```

Switch the global engine with:

```text
Option+r
```

Default global roots:

- `~/Desktop`
- `~/Documents`
- `~/Downloads`

Persistent global index cache:

- `~/Library/Caches/Friction Lab/Wayfinder/global_index.json`

Current development paths:

- Wayfinder writes its cache to `~/Library/Caches/Friction Lab/Wayfinder/global_index.json`
- If the new cache is missing, Wayfinder can still read the legacy PathPilot cache and will write refreshed caches back to the new Friction Lab path.

Global search is intentionally conservative:

- it does not scan your whole home directory
- it skips noisy folders such as `.git`, `node_modules`, `target`, `dist`, `DerivedData`, `.cache`, and `cmake-build-*`
- it does not follow symlinks blindly
- cached paths may remain until the next rebuild, even if files move or disappear

Engine notes:

- the current Wayfinder index is better for developer folders that Spotlight may miss
- Spotlight depends on macOS indexing status and privacy settings
- some terminals may require enabling "Use Option as Meta key" for `Option+r`

Global results show both the item name and its path so same-name files and folders can be distinguished easily.

If the cache is missing, malformed, or incompatible, Wayfinder falls back to incremental indexing and writes a fresh cache when the scan completes.

Wayfinder's current custom index is intended for developer folders that Spotlight may miss or not prioritize well.

When you are in global search:

- `Enter` on a folder switches back to local scope inside that folder
- `Enter` on a file opens it with the default macOS app
- `Tab` then `r` rebuilds the custom global index
- `Option+r` switches between the Wayfinder index and Spotlight

Future direction:

- custom roots may later come from `~/Library/Application Support/Friction Lab/Wayfinder/wayfinder.toml`
- likely format:

  ```toml
  global_roots = ["~/Desktop", "~/Documents", "~/Downloads", "~/Desktop/Friction Lab"]
  ```

## Key behavior

Normal mode:

- type to search (all printable characters, including `q`, go into the search query)
- `↑↓` move selection
- `Enter` opens a file or jumps into the selected folder
- `Esc` clears search or goes up in local scope
- `Esc` returns to local scope from global scope
- `Tab` enters action mode
- `Ctrl+C` quits from any mode

Action mode:

- `f` toggles local/global search scope
- `r` rebuilds the global index when you are in global scope
- `Option+r` switches the global engine
- `c` emits `cd:/path`
- `o` opens or uses the selected item with default macOS behavior
  - folder: opens that folder in Finder
  - file: opens that file with its default app
- `p` emits `copy:/path`
- `s` shows where the selected item is in Finder
  - opens the containing folder
  - highlights the selected item

## Action model

Running the raw binary directly, for example:

```zsh
$HOME/.local/bin/way
```

will launch the TUI correctly, but not every action is executed directly by Rust.

- `Enter` on a file is executed directly by Rust after terminal restore using macOS `open`.
- `Tab` then `s` is executed directly by Rust after terminal restore using `open -R`.
- `Tab` then `o` means "open/use this item" with default macOS behavior.
  - folder: equivalent to `open <path>`
  - file: equivalent to `open <path>`
- `Tab` then `s` means "show/reveal where this item is" in Finder.
  - equivalent to `open -R <path>`
- `Tab` then `c` emits `cd:/path` and needs shell integration to actually change your current shell directory.
- `Tab` then `o` emits `open:/path` and needs shell integration if you want that action to execute when using the raw binary.
- `Tab` then `p` emits `copy:/path` and needs shell integration if you want that action to copy to the clipboard when using the raw binary.

Without shell integration, emitted actions like `cd:/path`, `open:/path`, and `copy:/path` will just print their protocol string and then exit.

The installer places the raw binary at `~/.local/bin/way`. The shell integration is required for `Tab` then `c`, `Tab` then `o`, and `Tab` then `p` to do something visible in a normal shell session.

## zsh shell integration

`./scripts/install.sh` writes managed `Wayfinder` blocks into `~/.zshrc`. Re-running the installer updates those blocks in place instead of appending duplicates.

The shell wrapper calls the installed binary at `~/.local/bin/way` and handles:

- `cd:/path` by running `cd` in your current shell
- `open:/path` by calling macOS `open`
- `copy:/path` by piping the path to `pbcopy`
- `WAY_RESULT_FILE` by passing a temp-file path to the Rust binary, so the wrapper can receive emitted actions without stealing TUI stdout

This is why the binary alone cannot change the parent shell directory: `Tab` then `c` works by emitting a result that the shell function interprets after the TUI exits.
