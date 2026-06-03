#!/usr/bin/env bash

set -euo pipefail

START_MARKER="# >>> wayfinder shell integration >>>"
END_MARKER="# <<< wayfinder shell integration <<<"
LEGACY_START_MARKER="# >>> pnav shell integration >>>"
LEGACY_END_MARKER="# <<< pnav shell integration <<<"
ZSHRC="${HOME}/.zshrc"

if [[ "$(uname -s)" != "Darwin" ]]; then
  printf 'Error: this installer currently supports macOS only.\n' >&2
  exit 1
fi

if [[ "${SHELL:-}" != */zsh ]]; then
  printf 'Note: your current shell is not zsh, but this installer will update %s anyway.\n' "$ZSHRC"
fi

find_real_binary() {
  if [[ -n "${WAY_REAL_BIN:-}" && -x "${WAY_REAL_BIN}" ]]; then
    printf '%s\n' "${WAY_REAL_BIN}"
    return 0
  fi

  if [[ -x "${HOME}/.cargo/bin/way" ]]; then
    printf '%s\n' "${HOME}/.cargo/bin/way"
    return 0
  fi

  local detected
  detected="$(type -P way 2>/dev/null || true)"
  if [[ -n "${detected}" && -x "${detected}" ]]; then
    printf '%s\n' "${detected}"
    return 0
  fi

  return 1
}

REAL_BINARY="$(find_real_binary || true)"
if [[ -z "${REAL_BINARY}" ]]; then
  printf 'Error: could not find the real Wayfinder binary (`way`).\n' >&2
  printf 'Install it first with:\n' >&2
  printf '  cargo install --path . --force --bin way\n' >&2
  exit 1
fi

if [[ ! -e "${ZSHRC}" ]]; then
  touch "${ZSHRC}"
fi

BACKUP_PATH="${ZSHRC}.wayfinder-backup.$(date +%Y%m%d%H%M%S)"
cp "${ZSHRC}" "${BACKUP_PATH}"

BLOCK_FILE="$(mktemp)"
OUTPUT_FILE="$(mktemp)"
trap 'rm -f "${BLOCK_FILE}" "${OUTPUT_FILE}"' EXIT

cat > "${BLOCK_FILE}" <<EOF
${START_MARKER}
case ":\$PATH:" in
  *":\$HOME/.cargo/bin:"*)
    ;;
  *)
    export PATH="\$HOME/.cargo/bin:\$PATH"
    ;;
esac

_wayfinder_dispatch() {
  local wayfinder_bin="${REAL_BINARY}"
  local result_file
  local result=""
  local exit_status

  result_file="\$(mktemp -t way-result.XXXXXX)" || return 1

  WAY_RESULT_FILE="\$result_file" "\$wayfinder_bin" "\$@"
  exit_status=\$?

  if [[ -f "\$result_file" ]]; then
    result="\$(cat "\$result_file")"
    rm -f "\$result_file"
  fi

  if [[ \$exit_status -ne 0 ]]; then
    return \$exit_status
  fi

  case "\$result" in
    cd:*)
      cd "\${result#cd:}"
      ;;
    open:*)
      open "\${result#open:}"
      ;;
    copy:*)
      printf "%s" "\${result#copy:}" | pbcopy
      ;;
    "")
      ;;
    *)
      printf "%s\n" "\$result"
      ;;
  esac
}

way() {
  _wayfinder_dispatch "\$@"
}
${END_MARKER}
EOF

awk -v start="${START_MARKER}" -v end="${END_MARKER}" -v legacy_start="${LEGACY_START_MARKER}" -v legacy_end="${LEGACY_END_MARKER}" -v block_file="${BLOCK_FILE}" '
BEGIN {
  in_block = 0
  replaced = 0
}
$0 == start || $0 == legacy_start {
  if (!replaced) {
    while ((getline line < block_file) > 0) {
      print line
    }
    close(block_file)
    replaced = 1
  }
  in_block = 1
  next
}
$0 == end || $0 == legacy_end {
  if (in_block) {
    in_block = 0
    next
  }
}
!in_block {
  print
}
END {
  if (!replaced) {
    if (NR > 0) {
      print ""
    }
    while ((getline line < block_file) > 0) {
      print line
    }
    close(block_file)
  }
}
' "${ZSHRC}" > "${OUTPUT_FILE}"

mv "${OUTPUT_FILE}" "${ZSHRC}"

printf 'Installed Wayfinder shell integration into %s\n' "${ZSHRC}"
printf 'Backup saved to %s\n' "${BACKUP_PATH}"
printf '\nNext steps:\n'
printf '  source ~/.zshrc\n'
printf '  type way\n'
printf '  way\n'
