#!/usr/bin/env bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

VERSION="${1:-}"
PLATFORM="${2:-macos-arm64}"

PACKAGE_BASENAME=""
RELEASE_DIR=""
PACKAGE_DIR=""
ZIP_PATH=""
DISPLAY_ARTIFACT=""

header() {
  printf 'Wayfinder release packager\n\n'
}

status() {
  printf '✓ %s\n' "$1"
}

fail() {
  printf 'Error: %s\n' "$1" >&2
  exit 1
}

require_args() {
  if [[ -z "${VERSION}" ]]; then
    fail "Missing version argument. Usage: ./scripts/package-release.sh <version> [platform]"
  fi
}

check_tools() {
  command -v cargo >/dev/null 2>&1 || fail "Cargo is required to build the release binary."
  command -v zip >/dev/null 2>&1 || fail "zip is required to create the release artifact."
}

prepare_paths() {
  PACKAGE_BASENAME="wayfinder-${VERSION}-${PLATFORM}"
  RELEASE_DIR="${REPO_ROOT}/releases/${VERSION}"
  PACKAGE_DIR="${RELEASE_DIR}/${PACKAGE_BASENAME}"
  ZIP_PATH="${RELEASE_DIR}/${PACKAGE_BASENAME}.zip"
  DISPLAY_ARTIFACT="releases/${VERSION}/${PACKAGE_BASENAME}.zip"
}

build_binary() {
  local build_log

  build_log="$(mktemp)"

  if ! (cd "${REPO_ROOT}" && cargo build --release >"${build_log}" 2>&1); then
    printf 'Error: cargo build --release failed while packaging %s.\n' "${VERSION}" >&2
    tail -n 20 "${build_log}" >&2 || true
    rm -f "${build_log}"
    exit 1
  fi

  rm -f "${build_log}"
  [[ -x "${REPO_ROOT}/target/release/way" ]] || fail "Release binary target/release/way was not found after cargo build --release."
  status "Built release binary"
}

prepare_package_dir() {
  rm -rf "${PACKAGE_DIR}"
  rm -f "${ZIP_PATH}"
  mkdir -p "${PACKAGE_DIR}"
  status "Created package directory"
}

copy_artifacts() {
  [[ -f "${REPO_ROOT}/scripts/install.sh" ]] || fail "scripts/install.sh is missing."
  [[ -f "${REPO_ROOT}/README.md" ]] || fail "README.md is missing."

  install -m 755 "${REPO_ROOT}/target/release/way" "${PACKAGE_DIR}/way"
  install -m 755 "${REPO_ROOT}/scripts/install.sh" "${PACKAGE_DIR}/install.sh"
  cp "${REPO_ROOT}/README.md" "${PACKAGE_DIR}/README.md"

  [[ -x "${PACKAGE_DIR}/way" ]] || fail "Packaged way binary is not executable."
  [[ -x "${PACKAGE_DIR}/install.sh" ]] || fail "Packaged install.sh is not executable."

  status "Copied way, install.sh, README.md"
}

create_zip() {
  (
    cd "${RELEASE_DIR}"
    zip -qr "${ZIP_PATH}" "${PACKAGE_BASENAME}"
  )

  [[ -f "${ZIP_PATH}" ]] || fail "Release zip was not created."
  status "Created zip artifact"
}

verify_package() {
  [[ -d "${PACKAGE_DIR}" ]] || fail "Package directory is missing after packaging."
  [[ -f "${PACKAGE_DIR}/way" ]] || fail "Packaged way binary is missing."
  [[ -f "${PACKAGE_DIR}/install.sh" ]] || fail "Packaged install.sh is missing."
  [[ -f "${PACKAGE_DIR}/README.md" ]] || fail "Packaged README.md is missing."
  [[ -x "${PACKAGE_DIR}/way" ]] || fail "Packaged way binary is not executable."
  [[ -x "${PACKAGE_DIR}/install.sh" ]] || fail "Packaged install.sh is not executable."
  [[ -f "${ZIP_PATH}" ]] || fail "Release zip is missing."
  status "Verified package"
}

print_summary() {
  local size
  size="$(du -h "${ZIP_PATH}" | awk '{print $1}')"

  printf '\nArtifact:\n'
  printf '  %s\n' "${DISPLAY_ARTIFACT}"
  printf 'Size:\n'
  printf '  %s\n' "${size}"
}

main() {
  header
  require_args
  check_tools
  prepare_paths
  build_binary
  prepare_package_dir
  copy_artifacts
  create_zip
  verify_package
  print_summary
}

main "$@"
