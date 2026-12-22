#!/usr/bin/env bash
# Tests snap/local/termusic-wrapper without snapd, root, or a built snap.
#
# It replaces snapctl and the termusic binary with stubs, then checks argument
# forwarding and the environment the wrapper constructs.
set -euo pipefail

script_dir=$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo_root=$(CDPATH= cd -- "$script_dir/../.." && pwd)
wrapper="$repo_root/snap/local/termusic-wrapper"

if [ ! -f "$wrapper" ]; then
    echo "missing wrapper: $wrapper" >&2
    exit 2
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

snap_root="$tmp/snap"
stub_bin="$tmp/bin"
real_home="$tmp/real-home"
snap_home="$tmp/snap-home"
common="$tmp/common"
snap_data="$tmp/snap-data"
mkdir -p "$snap_root/bin" "$stub_bin" \
    "$real_home" "$snap_home" "$common" "$snap_data"

cat > "$snap_root/bin/termusic" <<'STUB'
#!/bin/sh
printf 'argc=%s\n' "$#"
for arg in "$@"; do
    printf 'arg=%s\n' "$arg"
done
for var in HOME XDG_CONFIG_HOME XDG_CACHE_HOME XDG_DATA_HOME TMPDIR RUST_LOG \
    PULSE_SERVER PULSE_COOKIE; do
    eval "value=\${$var-<unset>}"
    printf 'env_%s=%s\n' "$var" "$value"
done
exit "${STUB_EXIT:-0}"
STUB
chmod +x "$snap_root/bin/termusic"

cat > "$stub_bin/snapctl" <<'STUB'
#!/bin/sh
case "${2:-}" in
    log-level) printf '%s\n' "${STUB_LOG_LEVEL:-}" ;;
esac
exit 0
STUB
chmod +x "$stub_bin/snapctl"

base_env=(
    SNAP="$snap_root" SNAP_USER_COMMON="$common" SNAP_USER_DATA="$snap_data"
    SNAP_REAL_HOME="$real_home" HOME="$snap_home" PATH="$stub_bin:$PATH"
)

run_wrapper() {
    env -u RUST_LOG -u PULSE_SERVER -u PULSE_COOKIE "${base_env[@]}" \
        STUB_LOG_LEVEL="${STUB_LOG_LEVEL:-}" STUB_EXIT="${STUB_EXIT:-0}" \
        sh "$wrapper" "$@"
}

# Runs the wrapper with one snapd-provided variable removed.
run_wrapper_without() {
    local var=$1 entry
    shift
    local -a kept=()
    for entry in "${base_env[@]}"; do
        [[ $entry == "$var="* ]] || kept+=("$entry")
    done
    env -u RUST_LOG -u PULSE_SERVER -u PULSE_COOKIE -u "$var" "${kept[@]}" \
        sh "$wrapper" "$@"
}

assert_line() {
    local output=$1 expected=$2
    if ! printf '%s\n' "$output" | grep -Fxq -- "$expected"; then
        printf 'missing line: %s\n' "$expected" >&2
        printf 'output:\n%s\n' "$output" >&2
        exit 1
    fi
}

assert_eq() {
    local expected=$1 actual=$2
    if [ "$expected" != "$actual" ]; then
        printf 'expected: %s\nactual:   %s\n' "$expected" "$actual" >&2
        exit 1
    fi
}

total=0
failures=0
run_case() {
    local name=$1
    shift
    total=$((total + 1))
    # Each case runs in a subshell and the assert helpers exit it. A bare `return`
    # would not stop the case: errexit is ignored while it runs under `if`, so
    # only the last assertion of a case would count.
    if ( "$@" ) >"$tmp/case.out" 2>&1; then
        printf 'ok %d - %s\n' "$total" "$name"
    else
        printf 'not ok %d - %s\n' "$total" "$name"
        sed 's/^/  # /' "$tmp/case.out"
        failures=$((failures + 1))
    fi
}

case_syntax() {
    sh -n "$wrapper"
}

case_no_args() {
    local out
    out=$(run_wrapper)
    assert_line "$out" "argc=0"
    if printf '%s\n' "$out" | grep -q '^arg='; then
        printf 'unexpected argument forwarded\n' >&2
        return 1
    fi
}

case_args_preserved() {
    local out
    out=$(run_wrapper --version "a b" --)
    assert_line "$out" "argc=3"
    assert_line "$out" "arg=--version"
    assert_line "$out" "arg=a b"
    assert_line "$out" "arg=--"
}

case_exit_status() {
    local status=0
    STUB_EXIT=3 run_wrapper >/dev/null || status=$?
    assert_eq 3 "$status"
}

case_missing_snap_env() {
    local out status=0
    out=$(run_wrapper_without SNAP_USER_DATA 2>&1) || status=$?
    if [ "$status" -eq 0 ]; then
        printf 'wrapper succeeded without SNAP_USER_DATA\n' >&2
        return 1
    fi
    if printf '%s\n' "$out" | grep -q '^argc='; then
        printf 'application started\n' >&2
        return 1
    fi
}

case_environment() {
    local out
    out=$(run_wrapper --version)
    assert_line "$out" "env_HOME=$real_home"
    assert_line "$out" "env_XDG_CONFIG_HOME=$common/config"
    assert_line "$out" "env_XDG_DATA_HOME=$common/data"
    assert_line "$out" "env_XDG_CACHE_HOME=$snap_data/cache"
    assert_line "$out" "env_TMPDIR=$snap_data/tmp"
    assert_line "$out" "env_RUST_LOG=<unset>"
}

case_home_fallback() {
    local out
    out=$(run_wrapper_without SNAP_REAL_HOME --version)
    assert_line "$out" "env_HOME=$snap_home"
}

case_log_level() {
    local out
    out=$(STUB_LOG_LEVEL=debug run_wrapper --version)
    assert_line "$out" "env_RUST_LOG=debug"
}

run_case "wrapper parses with sh -n" case_syntax
run_case "no arguments are forwarded" case_no_args
run_case "explicit arguments are preserved" case_args_preserved
run_case "application exit status is forwarded" case_exit_status
run_case "missing snap environment fails before exec" case_missing_snap_env
run_case "HOME and per-user Snap data are redirected" case_environment
run_case "HOME falls back to snapd's value without SNAP_REAL_HOME" case_home_fallback
run_case "snap log-level becomes RUST_LOG" case_log_level

printf '1..%d\n' "$total"
if [ "$failures" -ne 0 ]; then
    exit 1
fi
