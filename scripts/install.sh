#!/usr/bin/env bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [[ -f "${SCRIPT_DIR}/Cargo.toml" ]]; then
  PROJECT_ROOT="${SCRIPT_DIR}"
elif [[ -f "${SCRIPT_DIR}/../Cargo.toml" ]]; then
  PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
else
  PROJECT_ROOT=""
fi

INSTALL_DIR="${HOME}/.local/bin"
INSTALL_BIN="${INSTALL_DIR}/way"
ZSHRC="${HOME}/.zshrc"

DISPLAY_INSTALL_DIR="~/.local/bin"
DISPLAY_INSTALL_BIN="~/.local/bin/way"
DISPLAY_ZSHRC="~/.zshrc"

PATH_START_MARKER="# >>> Wayfinder PATH >>>"
PATH_END_MARKER="# <<< Wayfinder PATH <<<"
INTEGRATION_START_MARKER="# >>> Wayfinder shell integration >>>"
INTEGRATION_END_MARKER="# <<< Wayfinder shell integration <<<"
LEGACY_INTEGRATION_START_MARKER="# >>> wayfinder shell integration >>>"
LEGACY_INTEGRATION_END_MARKER="# <<< wayfinder shell integration <<<"
LEGACY_PNAV_START_MARKER="# >>> pnav shell integration >>>"
LEGACY_PNAV_END_MARKER="# <<< pnav shell integration <<<"

VERBOSE=0

if [[ "${WAYFINDER_INSTALL_VERBOSE:-0}" == "1" ]]; then
  VERBOSE=1
fi

while [[ $# -gt 0 ]]; do
  case "$1" in
    --verbose|-v)
      VERBOSE=1
      shift
      ;;
    --help|-h)
      cat <<'EOF'
Wayfinder installer

Usage:
  ./install.sh [--verbose]

Environment:
  WAYFINDER_INSTALL_VERBOSE=1  Enable verbose install logging
EOF
      exit 0
      ;;
    *)
      printf 'Error: unknown argument: %s\n' "$1" >&2
      exit 1
      ;;
  esac
done

BACKUP_PATH=""
BACKUP_CREATED=0
BINARY_SOURCE=""
INSTALL_ACTION="Installed"
PATH_STATUS="already available"
PATH_BLOCK_INSTALLED=0
INTEGRATION_STATUS="installed"
INTEGRATION_REPLACED=0

TMP_FILES=()

cleanup() {
  local path
  for path in "${TMP_FILES[@]:-}"; do
    if [[ -n "${path}" && -e "${path}" ]]; then
      rm -f "${path}"
    fi
  done

  return 0
}

trap cleanup EXIT

make_temp_file() {
  local path
  path="$(mktemp)"
  TMP_FILES+=("${path}")
  printf '%s\n' "${path}"
}

header() {
  printf 'Wayfinder installer\n\n'
}

status() {
  printf '✓ %s\n' "$1"
}

warn() {
  printf '! %s\n' "$1"
}

verbose() {
  if [[ "${VERBOSE}" -eq 1 ]]; then
    printf '  %s\n' "$1"
  fi
}

fail() {
  printf 'Error: %s\n' "$1" >&2
  exit 1
}

ensure_backup() {
  if [[ "${BACKUP_CREATED}" -eq 1 ]]; then
    return 0
  fi

  if [[ ! -e "${ZSHRC}" ]]; then
    touch "${ZSHRC}"
  fi

  BACKUP_PATH="${ZSHRC}.wayfinder-backup.$(date +%Y%m%d%H%M%S)"
  cp "${ZSHRC}" "${BACKUP_PATH}"
  BACKUP_CREATED=1
  verbose "Backed up ${DISPLAY_ZSHRC} to ${BACKUP_PATH}"
}

replace_block() {
  local file="$1"
  local start_marker="$2"
  local end_marker="$3"
  local block_file="$4"
  local legacy_start_one="${5:-}"
  local legacy_end_one="${6:-}"
  local legacy_start_two="${7:-}"
  local legacy_end_two="${8:-}"
  local output_file

  output_file="$(make_temp_file)"

  awk \
    -v start="${start_marker}" \
    -v end="${end_marker}" \
    -v block_file="${block_file}" \
    -v legacy_start_one="${legacy_start_one}" \
    -v legacy_end_one="${legacy_end_one}" \
    -v legacy_start_two="${legacy_start_two}" \
    -v legacy_end_two="${legacy_end_two}" '
BEGIN {
  in_block = 0
  replaced = 0
}
($0 == start) || (legacy_start_one != "" && $0 == legacy_start_one) || (legacy_start_two != "" && $0 == legacy_start_two) {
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
($0 == end) || (legacy_end_one != "" && $0 == legacy_end_one) || (legacy_end_two != "" && $0 == legacy_end_two) {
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
' "${file}" > "${output_file}"

  mv "${output_file}" "${file}"
}

check_platform() {
  if [[ "$(uname -s)" != "Darwin" ]]; then
    fail "Wayfinder v0.1.0-rc1 installer currently supports macOS only."
  fi

  status "macOS detected"

  if [[ "${SHELL:-}" != */zsh ]]; then
    warn "Current shell is not zsh. This installer will still configure ${DISPLAY_ZSHRC}."
  fi
}

find_bundled_binary() {
  local candidate="${SCRIPT_DIR}/way"
  if [[ -x "${candidate}" ]]; then
    printf '%s\n' "${candidate}"
    return 0
  fi
  return 1
}

build_release_binary() {
  local build_log
  build_log="$(make_temp_file)"

  if [[ -z "${PROJECT_ROOT}" ]]; then
    fail "No bundled way binary was found beside install.sh, and no Cargo project was detected for a source build."
  fi

  if ! command -v cargo >/dev/null 2>&1; then
    fail "Cargo is required for source installs when no bundled way binary is present. Release zip installs should include a ready-to-install way binary."
  fi

  verbose "Building from source in ${PROJECT_ROOT}"

  if [[ "${VERBOSE}" -eq 1 ]]; then
    cargo build --release --bin way --manifest-path "${PROJECT_ROOT}/Cargo.toml"
  else
    if ! cargo build --release --bin way --manifest-path "${PROJECT_ROOT}/Cargo.toml" >"${build_log}" 2>&1; then
      printf 'Error: Failed to build the Wayfinder release binary.\n' >&2
      printf 'Re-run ./scripts/install.sh --verbose for full Cargo output.\n' >&2
      tail -n 20 "${build_log}" >&2 || true
      exit 1
    fi
  fi

  BINARY_SOURCE="${PROJECT_ROOT}/target/release/way"
  [[ -x "${BINARY_SOURCE}" ]] || fail "Cargo reported success, but the release binary was not found at ${BINARY_SOURCE}."
  status "Built release binary"
}

install_binary() {
  mkdir -p "${INSTALL_DIR}"

  if [[ -x "${INSTALL_BIN}" ]]; then
    INSTALL_ACTION="Updated"
  fi

  if BINARY_SOURCE="$(find_bundled_binary)"; then
    status "Using bundled release binary"
  else
    build_release_binary
  fi

  install -m 755 "${BINARY_SOURCE}" "${INSTALL_BIN}"
  [[ -x "${INSTALL_BIN}" ]] || fail "Installed binary is missing or not executable: ${INSTALL_BIN}"

  if [[ "${INSTALL_ACTION}" == "Updated" ]]; then
    status "Updated way at ${DISPLAY_INSTALL_BIN}"
  else
    status "Installed way to ${DISPLAY_INSTALL_BIN}"
  fi

  verbose "Binary source: ${BINARY_SOURCE}"
}

install_path_block() {
  local existing_path_block=0
  local block_file

  if grep -qF "${PATH_START_MARKER}" "${ZSHRC}" 2>/dev/null; then
    existing_path_block=1
  fi

  if [[ ":${PATH}:" == *":${INSTALL_DIR}:"* ]]; then
    PATH_STATUS="already available in current PATH"
    status "PATH already includes ${DISPLAY_INSTALL_DIR}"
    verbose "No PATH block update needed because current PATH already includes ${INSTALL_DIR}"
    return 0
  fi

  ensure_backup

  block_file="$(make_temp_file)"
  cat > "${block_file}" <<'EOF'
# >>> Wayfinder PATH >>>
case ":$PATH:" in
  *":$HOME/.local/bin:"*)
    ;;
  *)
    export PATH="$HOME/.local/bin:$PATH"
    ;;
esac
# <<< Wayfinder PATH <<<
EOF

  replace_block "${ZSHRC}" "${PATH_START_MARKER}" "${PATH_END_MARKER}" "${block_file}"
  export PATH="${INSTALL_DIR}:${PATH}"
  PATH_BLOCK_INSTALLED=1

  if [[ "${existing_path_block}" -eq 1 ]]; then
    PATH_STATUS="already managed in ${DISPLAY_ZSHRC}"
  else
    PATH_STATUS="configured in ${DISPLAY_ZSHRC}"
  fi

  status "PATH ${PATH_STATUS}"
  verbose "Updated PATH block in ${ZSHRC}"
}

install_shell_integration() {
  local integration_block_file

  if grep -qF "${INTEGRATION_START_MARKER}" "${ZSHRC}" 2>/dev/null \
    || grep -qF "${LEGACY_INTEGRATION_START_MARKER}" "${ZSHRC}" 2>/dev/null \
    || grep -qF "${LEGACY_PNAV_START_MARKER}" "${ZSHRC}" 2>/dev/null; then
    INTEGRATION_STATUS="updated"
    INTEGRATION_REPLACED=1
  fi

  ensure_backup

  integration_block_file="$(make_temp_file)"
  cat > "${integration_block_file}" <<'EOF'
# >>> Wayfinder shell integration >>>
_wayfinder_dispatch() {
  local wayfinder_bin="$HOME/.local/bin/way"
  local result_file
  local result=""
  local exit_status

  if [[ ! -x "$wayfinder_bin" ]]; then
    printf 'Wayfinder binary is missing at %s\n' "$wayfinder_bin" >&2
    return 1
  fi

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
# <<< Wayfinder shell integration <<<
EOF

  replace_block \
    "${ZSHRC}" \
    "${INTEGRATION_START_MARKER}" \
    "${INTEGRATION_END_MARKER}" \
    "${integration_block_file}" \
    "${LEGACY_INTEGRATION_START_MARKER}" \
    "${LEGACY_INTEGRATION_END_MARKER}" \
    "${LEGACY_PNAV_START_MARKER}" \
    "${LEGACY_PNAV_END_MARKER}"

  if [[ "${INTEGRATION_REPLACED}" -eq 1 ]]; then
    status "Shell integration updated"
  else
    status "Shell integration installed"
  fi

  verbose "Shell integration target: ${ZSHRC}"
}

verify_installation() {
  [[ -x "${INSTALL_BIN}" ]] || fail "Verification failed: ${DISPLAY_INSTALL_BIN} is not executable."
  grep -qF "${INTEGRATION_START_MARKER}" "${ZSHRC}" || fail "Verification failed: Wayfinder shell integration is missing from ${DISPLAY_ZSHRC}."

  if [[ "${PATH_BLOCK_INSTALLED}" -eq 1 ]]; then
    grep -qF "${PATH_START_MARKER}" "${ZSHRC}" || fail "Verification failed: Wayfinder PATH block is missing from ${DISPLAY_ZSHRC}."
  fi

  if /bin/zsh -lc "source \"${ZSHRC}\" >/dev/null 2>&1 && type way >/dev/null 2>&1"; then
    status "Verified installation"
  else
    fail "Verification failed: a fresh zsh session could not resolve the way shell function."
  fi

  verbose "Fresh zsh successfully resolved way after sourcing ${ZSHRC}"
}

print_next_steps() {
  printf '\nTo activate in this terminal:\n'
  printf '  source ~/.zshrc\n'
  printf 'Or open a new terminal.\n'
  printf '\nSmoke test:\n'
  printf '  type way\n'
  printf '  way\n'

  if [[ "${VERBOSE}" -eq 1 ]]; then
    printf '\nVerbose details:\n'
    printf '  zshrc path: %s\n' "${ZSHRC}"
    if [[ "${BACKUP_CREATED}" -eq 1 ]]; then
      printf '  backup path: %s\n' "${BACKUP_PATH}"
    fi
    printf '  binary source: %s\n' "${BINARY_SOURCE}"
    printf '  install target: %s\n' "${INSTALL_BIN}"
    printf '  PATH status: %s\n' "${PATH_STATUS}"
    printf '  shell integration: %s\n' "${INTEGRATION_STATUS}"
  fi
}

main() {
  header
  check_platform
  install_binary
  install_path_block
  install_shell_integration
  verify_installation
  print_next_steps
}

main
