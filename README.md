# Wayfinder

Wayfinder is the Friction Lab directory navigator for macOS.

The preferred public command is `way`.

`way` is a Rust TUI directory navigator for macOS.

## Setup

Install the raw binary:

```sh
cargo install --path . --force --bin way
```

Install zsh shell integration:

```sh
./scripts/install-shell-integration.sh
source ~/.zshrc
```

Verify the preferred command:

```sh
which way
type way
way
```

Notes:

- `cargo install --path . --force --bin way` installs the raw Wayfinder binary.
- The shell integration is required for `Tab` then `c`, `Tab` then `o`, and `Tab` then `p`.
- The wrapper uses a temp file plus `WAY_RESULT_FILE` because capturing stdout would break a full-screen TUI.
- `type way` should show a shell function after integration.
- The real binary usually lives at `$HOME/.cargo/bin/way`.
- `Enter` on a file and `Tab` then `s` are direct Rust/macOS actions and do not need the shell wrapper.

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
$HOME/.cargo/bin/way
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

`cargo install --path . --force --bin way` installs the raw binary. The shell integration step is required for `Tab` then `c`, `Tab` then `o`, and `Tab` then `p` to do something visible in a normal shell session.

## zsh shell integration

The installer script writes a managed `way` wrapper function into `~/.zshrc`. The wrapper calls the real binary by absolute path and handles:

- `cd:/path` by running `cd` in your current shell
- `open:/path` by calling macOS `open`
- `copy:/path` by piping the path to `pbcopy`
- `WAY_RESULT_FILE` by passing a temp-file path to the Rust binary, so the wrapper can receive emitted actions without stealing TUI stdout

If you prefer to install the wrapper manually, this is the function the installer adds. Replace the binary path if your real `way` binary is not at the default Cargo location:

```zsh
_wayfinder_dispatch() {
  local wayfinder_bin="$HOME/.cargo/bin/way"
  local result_file
  local result=""
  local exit_status

  result_file="$(mktemp -t way-result.XXXXXX)" || return 1

  WAY_RESULT_FILE="$result_file" "$wayfinder_bin" "$@"
  exit_status=$?

  if [[ -f "$result_file" ]]; then
    result="$(cat "$result_file")"
    rm -f "$result_file"
  fi

  if [[ $exit_status -ne 0 ]]; then
    return $exit_status
  fi

  case "$result" in
    cd:*)
      cd "${result#cd:}"
      ;;
    open:*)
      open "${result#open:}"
      ;;
    copy:*)
      printf "%s" "${result#copy:}" | pbcopy
      ;;
    "")
      ;;
    *)
      printf "%s\n" "$result"
      ;;
  esac
}

way() {
  _wayfinder_dispatch "$@"
}
```

If you already installed the older wrapper, re-run:

```zsh
./scripts/install-shell-integration.sh
source ~/.zshrc
```
