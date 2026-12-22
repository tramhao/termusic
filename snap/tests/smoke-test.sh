#!/usr/bin/env bash
# Smoke tests for the packaged termusic snap.
#
# Default: inspect the .snap metadata and contents without installing anything.
# --install: install/refresh the local snap, then check version, config hook,
#            and connections. Requires snapd and sudo.
# --tui:     also start and quit the TUI in a PTY. Implies --install and needs
#            a user session bus (/run/user/<uid>/bus). Does not require audio.
#
# Usage: snap/tests/smoke-test.sh [--install] [--tui] [path/to/termusic.snap]
set -euo pipefail

script_dir=$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo_root=$(CDPATH= cd -- "$script_dir/../.." && pwd)

snap_file=${SNAP_FILE:-}
do_install=0
do_tui=0
for arg in "$@"; do
    case "$arg" in
        --install) do_install=1 ;;
        --tui) do_install=1; do_tui=1 ;;
        --help|-h)
            sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        --*)
            echo "unknown option: $arg" >&2
            exit 2
            ;;
        *) snap_file=$arg ;;
    esac
done

if [ -z "$snap_file" ]; then
    snap_file=$(ls -t "$repo_root"/termusic_*.snap 2>/dev/null | head -n 1 || true)
fi
if [ -z "$snap_file" ] || [ ! -f "$snap_file" ]; then
    echo "no snap file found; run 'snapcraft pack' or pass a path" >&2
    exit 2
fi
snap_file=$(readlink -f "$snap_file")

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT

snap_cmd=$(command -v snap || true)
if [ -z "$snap_cmd" ]; then
    if [ "$do_install" -eq 1 ]; then
        echo "snap command not found" >&2
        exit 2
    fi
fi

total=0
failures=0
run_case() {
    local name=$1
    shift
    total=$((total + 1))
    if "$@" >"$tmp/case.out" 2>&1; then
        printf 'ok %d - %s\n' "$total" "$name"
    else
        printf 'not ok %d - %s\n' "$total" "$name"
        sed 's/^/  # /' "$tmp/case.out"
        failures=$((failures + 1))
    fi
}
skip_case() {
    total=$((total + 1))
    printf 'ok %d - %s # SKIP %s\n' "$total" "$1" "$2"
}

# ---------------------------------------------------------------- static checks
static_names=(
    "snap uses base core26"
    "snap is strictly confined"
    "app runs the wrapper"
    "both binaries and the wrapper are staged"
    "configure hook is staged"
    "MPRIS slots are declared"
    "ALSA layouts are declared"
    "snap version comes from a release tag"
    "ALSA plugin and library paths point into the snap"
)

if command -v unsquashfs >/dev/null 2>&1; then
    meta=$(unsquashfs -no-progress -cat "$snap_file" meta/snap.yaml)
    files=$(unsquashfs -no-progress -l "$snap_file")

    case_base() { printf '%s\n' "$meta" | grep -Eq '^base: core26$'; }
    case_confinement() { printf '%s\n' "$meta" | grep -Eq '^confinement: strict$'; }
    case_command() { printf '%s\n' "$meta" | grep -Fq 'command: bin/termusic-wrapper'; }
    case_binaries() {
        printf '%s\n' "$files" | grep -Eq '/bin/termusic$' &&
            printf '%s\n' "$files" | grep -Eq '/bin/termusic-server$' &&
            printf '%s\n' "$files" | grep -Eq '/bin/termusic-wrapper$'
    }
    case_hook() { printf '%s\n' "$files" | grep -Eq '/meta/hooks/configure$'; }
    case_mpris() {
        printf '%s\n' "$meta" | grep -Fq 'interface: mpris' &&
            printf '%s\n' "$meta" | grep -Fq 'interface: dbus' &&
            printf '%s\n' "$meta" | grep -Fq 'name: org.mpris.MediaPlayer2.termusic'
    }
    case_layouts() {
        printf '%s\n' "$meta" | grep -Fq 'layout:' &&
            printf '%s\n' "$meta" | grep -Fq '/usr/share/alsa:' &&
            printf '%s\n' "$meta" | grep -Fq '/etc/alsa:'
    }
    case_version_tag() { printf '%s\n' "$meta" | grep -Eq "^version: '?[0-9]+\.[0-9]+\.[0-9]+"; }
    case_runtime_paths() {
        local plugin_dir lib_dir
        plugin_dir=$(printf '%s\n' "$meta" | sed -n 's|^ *ALSA_PLUGIN_DIR: *\$SNAP/||p')
        lib_dir=$(printf '%s\n' "$meta" | sed -n 's|^ *LD_LIBRARY_PATH: *\$SNAP/\([^:]*\).*|\1|p')
        [ -n "$plugin_dir" ] && [ -n "$lib_dir" ] &&
            printf '%s\n' "$files" | grep -Fxq "squashfs-root/$plugin_dir/libasound_module_pcm_pulse.so" &&
            printf '%s\n' "$files" | grep -Fxq "squashfs-root/$lib_dir/libasound.so.2"
    }

    run_case "${static_names[0]}" case_base
    run_case "${static_names[1]}" case_confinement
    run_case "${static_names[2]}" case_command
    run_case "${static_names[3]}" case_binaries
    run_case "${static_names[4]}" case_hook
    run_case "${static_names[5]}" case_mpris
    run_case "${static_names[6]}" case_layouts
    run_case "${static_names[7]}" case_version_tag
    run_case "${static_names[8]}" case_runtime_paths
else
    for name in "${static_names[@]}"; do
        skip_case "$name" "unsquashfs not installed"
    done
fi

# --------------------------------------------------------------- installed tests
if [ "$do_install" -eq 1 ]; then
    if ! command -v sudo >/dev/null 2>&1; then
        echo "sudo is required for --install/--tui" >&2
        exit 2
    fi

    if [ "$(id -u)" -eq 0 ]; then
        if [ -z "${SUDO_USER:-}" ] || [ "$SUDO_USER" = root ]; then
            echo "run this as the desktop user (sudo is used for installation)" >&2
            exit 2
        fi
        target_user=$SUDO_USER
        user_home=$(getent passwd "$target_user" | cut -d: -f6)
    else
        target_user=$(id -un)
        user_home=$HOME
    fi
    if [ -z "$user_home" ] || [ ! -d "$user_home" ]; then
        echo "could not determine home directory for $target_user" >&2
        exit 2
    fi

    run_as_user() {
        if [ "$(id -u)" -eq 0 ]; then
            sudo -u "$target_user" env HOME="$user_home" "$@"
        else
            "$@"
        fi
    }

    config_dir="$user_home/snap/termusic/common/config"
    config_backup=""
    config_created=0
    prepare_config() {
        if [ -d "$config_dir" ]; then
            config_backup="${config_dir}.termusic-test.$$"
            mv "$config_dir" "$config_backup"
        else
            config_created=1
        fi
    }
    restore_config() {
        if [ -n "$config_backup" ] && [ -d "$config_backup" ]; then
            rm -rf "$config_dir"
            mv "$config_backup" "$config_dir"
        elif [ "$config_created" -eq 1 ]; then
            rm -rf "$config_dir"
        fi
    }
    cleanup() {
        if [ -n "$snap_cmd" ]; then
            sudo "$snap_cmd" unset termusic log-level >/dev/null 2>&1 || true
        fi
        restore_config
        rm -rf "$tmp"
    }

    case_install() { sudo "$snap_cmd" install --dangerous "$snap_file"; }
    case_version() {
        local out
        out=$(run_as_user "$snap_cmd" run termusic --version)
        printf '%s\n' "$out" | grep -Eq 'Termusic v'
    }
    case_config() {
        local out
        sudo "$snap_cmd" set termusic log-level=debug
        out=$(sudo "$snap_cmd" get termusic log-level)
        printf '%s\n' "$out" | grep -Fxq 'debug'
    }
    case_connections() {
        local out name
        out=$(sudo "$snap_cmd" connections termusic)
        for name in home audio-playback network network-bind; do
            printf '%s\n' "$out" | awk -v p="termusic:$name" '$2 == p && $3 != "-" {f = 1} END {exit !f}' || {
                printf 'plug not connected: %s\n' "$name" >&2
                return 1
            }
        done
        for name in mpris mpris-dbus; do
            printf '%s\n' "$out" | awk -v s="termusic:$name" '$3 == s {f = 1} END {exit !f}' || {
                printf 'slot not declared: %s\n' "$name" >&2
                return 1
            }
        done
    }

    run_case "snap installs" case_install
    run_case "installed termusic runs" case_version
    run_case "snap configuration hook works" case_config
    run_case "auto-connected plugs are connected and MPRIS slots declared" case_connections

    if [ "$do_tui" -eq 1 ]; then
        if ! command -v script >/dev/null 2>&1; then
            skip_case "TUI starts and quits" "script(1) not installed"
        else
            target_uid=$(id -u "$target_user")
            runtime_dir="/run/user/$target_uid"
            bus=${DBUS_SESSION_BUS_ADDRESS:-}
            if [ -z "$bus" ] && [ -S "$runtime_dir/bus" ]; then
                bus="unix:path=$runtime_dir/bus"
            fi
            if [ -z "$bus" ]; then
                skip_case "TUI starts and quits" "no user session bus"
            elif [ ! -d "$runtime_dir" ]; then
                skip_case "TUI starts and quits" "missing $runtime_dir"
            else
                prepare_config
                case_tui() {
                    local cmd
                    cmd="{ sleep 8; printf q; sleep 1; printf y; } | timeout 30 script -qec '$snap_cmd run termusic' /dev/null"
                    if [ "$(id -u)" -eq 0 ]; then
                        sudo -u "$target_user" env HOME="$user_home" \
                            TERM=xterm-256color \
                            XDG_RUNTIME_DIR="$runtime_dir" \
                            DBUS_SESSION_BUS_ADDRESS="$bus" \
                            sh -c "$cmd"
                    else
                        env HOME="$user_home" TERM=xterm-256color \
                            XDG_RUNTIME_DIR="$runtime_dir" \
                            DBUS_SESSION_BUS_ADDRESS="$bus" \
                            sh -c "$cmd"
                    fi
                }
                run_case "TUI starts and quits" case_tui
            fi
        fi
    fi
fi

printf '1..%d\n' "$total"
if [ "$failures" -ne 0 ]; then
    exit 1
fi
