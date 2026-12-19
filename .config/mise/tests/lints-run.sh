#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../../.."
export MISE_PROJECT_ROOT
MISE_PROJECT_ROOT="$(mktemp -d)"
trap 'rm -rf "$MISE_PROJECT_ROOT"' EXIT
mkdir -p "$MISE_PROJECT_ROOT/.config/mise/lib"
stub="$MISE_PROJECT_ROOT/.config/mise/lib/lints.sh"
: > "$stub"

mise() { printf '%s\n' "$MISE_PROJECT_ROOT"; }
lints_library() { printf '%s\n' "$stub"; }
lints_exec() {
  [[ ${RUSTFLAGS-unset} == "$expected_plain" ]] || fail RUSTFLAGS
  [[ ${CARGO_ENCODED_RUSTFLAGS-unset} == "$expected_encoded" ]] || fail CARGO_ENCODED_RUSTFLAGS
  [[ $DYLINT_RUSTFLAGS == "$expected_dylint" ]] || fail DYLINT_RUSTFLAGS
  if [[ $scenario == default ]]; then
    [[ $* == *'--config build.rustflags=["-Dwarnings"]'* ]] || fail --config
  fi
  checked=true
}

fail() {
  echo "$scenario: unexpected $1" >&2
  exit 1
}

check_flags() (
  scenario="$1"
  unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
  [[ $2 == unset ]] || export RUSTFLAGS="$2"
  [[ $3 == unset ]] || export CARGO_ENCODED_RUSTFLAGS="$3"
  export DYLINT_RUSTFLAGS=-Wdead_code
  export usage_strict="$4"
  expected_plain="$5"
  expected_encoded="$6"
  expected_dylint="-Wdead_code${7-}"
  checked=false
  source .config/mise/tasks/lints/run
  [[ $checked == true ]] || fail "missing invocation"
)

check_flags default unset unset true unset unset
check_flags plain -Wwarnings unset true '-Wwarnings -Dwarnings' unset
check_flags empty '' unset true -Dwarnings unset
check_flags encoded -Wwarnings $'-C\x1fopt-level=1' true -Wwarnings $'-C\x1fopt-level=1\x1f-Dwarnings'
check_flags empty-encoded -Wwarnings '' true -Wwarnings -Dwarnings
check_flags advisory -Wwarnings unset false -Wwarnings unset ' --force-warn=multiple_types_per_file'
