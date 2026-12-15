#!/usr/bin/env bash
# Run all Pidgin programs under tests/ (or PIDGIN_TEST_DIR), compare exit status to expectation.
#
# Usage:
#   ./scripts/run_pg_tests.sh [--help]
#
# Env:
#   PIDGIN_TEST_BIN   Path to pidgin executable (default: target/debug/pidgin after cargo build).
#   PIDGIN_TEST_DIR   Directory containing *.pg (default: repo root tests/).
#   RUN_PG_TESTS_TYPECHECK   If set to 1, runs with PIDGIN_TYPE_CHECK enabled (same as main.rs).
#
# Expectations:
#   - Filenames matching *error* or *duplicate_union* are expected to FAIL (non-zero exit).
#   - required_type_annotations_test.pg is expected to FAIL.
#   - Filenames matching *undefined* are expected to FAIL (undefined function calls, etc.).
#   - Files containing a line `// expect: typecheck-error` are expected to FAIL only when
#     type checking is enabled (programs the runtime accepts but the checker rejects).
#   - All other *.pg files are expected to SUCCEED.
#
set -e

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  sed -n '1,40p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi

BIN="${PIDGIN_TEST_BIN:-}"
if [[ -z "$BIN" ]]; then
  cargo build --quiet
  BIN="$ROOT/target/debug/pidgin"
fi

if [[ ! -x "$BIN" ]]; then
  echo "run_pg_tests: binary not executable: $BIN" >&2
  exit 2
fi

TEST_DIR="${PIDGIN_TEST_DIR:-$ROOT/tests}"
if [[ ! -d "$TEST_DIR" ]]; then
  echo "run_pg_tests: no directory: $TEST_DIR" >&2
  exit 2
fi

# Tests must not pick up a developer's .env (e.g. one that enables type checking).
export PIDGIN_NO_DOTENV=1

if [[ "${RUN_PG_TESTS_TYPECHECK:-}" == "1" ]]; then
  export PIDGIN_TYPE_CHECK=1
else
  unset PIDGIN_TYPE_CHECK PIDGIN_TYPE_CHECKER 2>/dev/null || true
fi

expects_fail() {
  local base
  base="$(basename "$1")"
  case "$base" in
    required_type_annotations_test.pg)
      return 0
      ;;
    *)
      ;;
  esac
  if [[ "$base" == *error* ]]; then
    return 0
  fi
  if [[ "$base" == *duplicate_union* ]]; then
    return 0
  fi
  if [[ "$base" == *undefined* ]]; then
    return 0
  fi
  # Static-only errors: the runtime accepts the program, the type checker must reject it.
  if [[ -n "${PIDGIN_TYPE_CHECK:-}" ]] && grep -q '^// expect: typecheck-error' "$1"; then
    return 0
  fi
  return 1
}

shopt -s nullglob

# Portable ordering (avoid sort -z / bash4-only process substitution).
tmp_list="$(mktemp "${TMPDIR:-/tmp}/run_pg_tests.XXXXXX")"
trap 'rm -f "$tmp_list"' EXIT
find "$TEST_DIR" -maxdepth 1 -name '*.pg' -type f | LC_ALL=C sort >"$tmp_list"

FILES=()
while IFS= read -r f || [[ -n "$f" ]]; do
  [[ -n "$f" ]] || continue
  FILES+=("$f")
done <"$tmp_list"

rm -f "$tmp_list"
trap - EXIT

if [[ "${#FILES[@]}" -eq 0 ]]; then
  echo "run_pg_tests: no .pg files in $TEST_DIR" >&2
  exit 2
fi

passed=0
failed=0
declare -a FAIL_LINES

run_file() {
  local f="$1"
  local ec=0

  echo -n "$(basename "$f") ... "
  # No stdin — avoids hangs on tests that call readLine() without prompting.
  if "$BIN" -q "$f" </dev/null >/dev/null 2>&1; then
    ec=0
  else
    ec=$?
  fi

  local expect_fail="$2"

  if $expect_fail; then
    if [[ "$ec" -ne 0 ]]; then
      echo "pass (expected failure, exit $ec)"
      passed=$((passed + 1))
    else
      echo "FAIL (expected failure but exited 0)"
      failed=$((failed + 1))
      FAIL_LINES+=("$f — expected failure but exited 0")
    fi
  else
    if [[ "$ec" -eq 0 ]]; then
      echo pass
      passed=$((passed + 1))
    else
      echo "FAIL (exit $ec)"
      failed=$((failed + 1))
      FAIL_LINES+=("$f — exit $ec")
    fi
  fi
}

echo "pidgin binary: $BIN"
echo "test dir:      $TEST_DIR"
if [[ "${RUN_PG_TESTS_TYPECHECK:-}" == "1" ]]; then
  echo "type check:    ON (PIDGIN_TYPE_CHECK)"
else
  echo "type check:    OFF (set RUN_PG_TESTS_TYPECHECK=1 to enable)"
fi
echo "---"

for f in "${FILES[@]}"; do
  if expects_fail "$f"; then
    run_file "$f" true
  else
    run_file "$f" false
  fi
done

echo "---"
echo "Summary: $passed passed, $failed failed"

if [[ "$failed" -gt 0 ]]; then
  printf '%s\n' "${FAIL_LINES[@]}" >&2
  exit 1
fi
