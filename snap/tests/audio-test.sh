#!/usr/bin/env bash
# Opt-in integration test for the installed snap's audio path.
#
# It creates a temporary 30s WAV in the user's ~/Music, loads a PulseAudio
# null sink, starts the TUI, loads the library with "L", and checks that a
# Pulse sink input appears. The snap config and Pulse default sink are restored
# on exit. The WAV and any created ~/Music directory are removed.
#
# --private-library: run the README's private-library recipe instead. The WAV
#   goes in ~/snap/termusic/common/Music, server.toml is pointed there with the
#   README's sed command, and termusic:home is disconnected. Also checks that a
#   probe file in the real home is readable before and unreadable after the
#   disconnection. home is reconnected on exit if it was connected before.
#   Needs root or sudo.
#
# Requires: installed termusic snap, a running PulseAudio or PipeWire (pactl),
# python3, script(1), timeout(1), and a user session (not root without
# SUDO_USER).
#
# Usage: snap/tests/audio-test.sh [--private-library]
set -euo pipefail

private_library=0
for arg in "$@"; do
    case "$arg" in
        --private-library) private_library=1 ;;
        --help|-h)
            sed -n '2,/^# Usage:/p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            echo "unknown option: $arg" >&2
            exit 2
            ;;
    esac
done

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT

skip_all() {
    printf '1..0 # SKIP %s\n' "$1"
    exit 0
}

if ! command -v snap >/dev/null 2>&1; then
    skip_all "snap command not found"
fi
snap_cmd=$(command -v snap)
pactl_cmd=$(command -v pactl || true)
python_cmd=$(command -v python3 || true)
for tool in script timeout; do
    command -v "$tool" >/dev/null 2>&1 || skip_all "$tool not installed"
done
[ -n "$pactl_cmd" ] || skip_all "pactl not installed"
[ -n "$python_cmd" ] || skip_all "python3 not installed"

if [ "$(id -u)" -eq 0 ]; then
    if [ -z "${SUDO_USER:-}" ] || [ "$SUDO_USER" = root ]; then
        skip_all "run as the desktop user, not root"
    fi
    target_user=$SUDO_USER
    user_home=$(getent passwd "$target_user" | cut -d: -f6)
else
    target_user=$(id -un)
    user_home=$HOME
fi
if [ -z "$user_home" ] || [ ! -d "$user_home" ]; then
    skip_all "could not determine home directory for $target_user"
fi
if [ "$private_library" -eq 1 ] && [ "$(id -u)" -ne 0 ] && ! command -v sudo >/dev/null 2>&1; then
    skip_all "sudo is required for --private-library"
fi

run_as_user() {
    if [ "$(id -u)" -eq 0 ]; then
        sudo -u "$target_user" env HOME="$user_home" "$@"
    else
        "$@"
    fi
}
run_snapd() {
    if [ "$(id -u)" -eq 0 ]; then "$snap_cmd" "$@"; else sudo "$snap_cmd" "$@"; fi
}
bail() {
    printf 'Bail out! %s\n' "$1"
    [ -n "${2:-}" ] && sed 's/^/  # /' "$2" | tail -20
    exit 1
}

run_as_user "$snap_cmd" list termusic >/dev/null 2>&1 ||
    skip_all "termusic snap is not installed"

target_uid=$(id -u "$target_user")
runtime_dir="/run/user/$target_uid"
[ -d "$runtime_dir" ] || skip_all "missing runtime directory $runtime_dir"

run_pactl() {
    if [ "$(id -u)" -eq 0 ]; then
        sudo -u "$target_user" env HOME="$user_home" \
            XDG_RUNTIME_DIR="$runtime_dir" "$pactl_cmd" "$@"
    else
        env HOME="$user_home" XDG_RUNTIME_DIR="$runtime_dir" "$pactl_cmd" "$@"
    fi
}

run_pactl info >/dev/null 2>&1 ||
    skip_all "PulseAudio/PipeWire is not reachable"

bus=${DBUS_SESSION_BUS_ADDRESS:-}
if [ -z "$bus" ] && [ -S "$runtime_dir/bus" ]; then
    bus="unix:path=$runtime_dir/bus"
fi

sink="termusic-test-$$"
if [ "$private_library" -eq 1 ]; then
    music_dir="$user_home/snap/termusic/common/Music"
else
    music_dir="$user_home/Music"
fi
wav="$music_dir/termusic-audio-test-$$.wav"
music_created=0
config_dir="$user_home/snap/termusic/common/config"
config_backup=""
config_created=0
pulse_module=""
previous_default=""
tui_pid=""
probe=""
opml=""
home_was_connected=0
home_disconnected=0

cleanup() {
    if [ -n "${tui_pid:-}" ] && kill -0 "$tui_pid" 2>/dev/null; then
        kill "$tui_pid" 2>/dev/null || true
        wait "$tui_pid" 2>/dev/null || true
    fi
    if [ -n "${previous_default:-}" ]; then
        run_pactl set-default-sink "$previous_default" >/dev/null 2>&1 || true
    fi
    if [ -n "${pulse_module:-}" ]; then
        run_pactl unload-module "$pulse_module" >/dev/null 2>&1 || true
    fi
    rm -f "$wav"
    rm -f "$probe" "$opml"
    if [ "${home_disconnected:-0}" -eq 1 ]; then
        run_snapd connect termusic:home >/dev/null 2>&1 || true
    fi
    if [ "${music_created:-0}" -eq 1 ]; then
        rmdir "$music_dir/podcast" 2>/dev/null || true
        rmdir "$music_dir" 2>/dev/null || true
    fi
    if [ -n "${config_backup:-}" ] && [ -d "$config_backup" ]; then
        rm -rf "$config_dir"
        mv "$config_backup" "$config_dir"
    elif [ "${config_created:-0}" -eq 1 ]; then
        rm -rf "$config_dir"
    fi
    rm -rf "$tmp"
}
trap cleanup EXIT

# Temporary null sink so the test does not need real speakers.
previous_default=$(run_pactl get-default-sink 2>/dev/null || true)
pulse_module=$(run_pactl load-module module-null-sink "sink_name=$sink")
run_pactl set-default-sink "$sink" >/dev/null 2>&1 || true

# Fresh snap config, so the library root is the default ~/Music.
if [ -d "$config_dir" ]; then
    config_backup="${config_dir}.termusic-audio-test.$$"
    mv "$config_dir" "$config_backup"
else
    config_created=1
fi

if [ ! -d "$music_dir" ]; then
    run_as_user mkdir -p "$music_dir"
    music_created=1
fi

run_as_user "$python_cmd" - "$wav" <<'PY'
import struct
import sys

sample_rate = 44100
frames = sample_rate * 30
data = b"\x00\x00" * frames
header = (
    b"RIFF"
    + struct.pack("<I", 36 + len(data))
    + b"WAVEfmt "
    + struct.pack("<IHHIIHH", 16, 1, 1, sample_rate, sample_rate * 2, 2, 16)
    + b"data"
    + struct.pack("<I", len(data))
)
with open(sys.argv[1], "wb") as output:
    output.write(header + data)
PY

total=0
failures=0
report() {
    total=$((total + 1))
    if [ "$2" -eq 0 ]; then
        printf 'ok %d - %s\n' "$total" "$1"
    else
        printf 'not ok %d - %s\n' "$total" "$1"
        failures=$((failures + 1))
    fi
}
report_skip() {
    total=$((total + 1))
    printf 'ok %d - %s # SKIP %s\n' "$total" "$1" "$2"
}

if [ "$private_library" -eq 1 ]; then
    if "$snap_cmd" connections termusic |
        awk '$2 == "termusic:home" && $3 != "-" {f = 1} END {exit !f}'; then
        home_was_connected=1
    fi

    # The name must not start with "s" or ".", which the home interface denies.
    probe="$user_home/termusic-home-probe-$$"
    run_as_user sh -c 'printf probe > "$1"' sh "$probe"
    read_probe() {
        run_as_user "$snap_cmd" run --shell termusic -c 'cat -- "$1"' sh "$probe" 2>&1
    }

    if [ "$home_was_connected" -eq 1 ]; then
        probe_status=0
        read_probe >/dev/null || probe_status=$?
        report "real home is readable with the home plug" "$probe_status"
    else
        report_skip "real home is readable with the home plug" "home was already disconnected"
    fi

    # Writes the same files as starting the TUI once: get_config runs before any subcommand.
    opml="$user_home/snap/termusic/common/termusic-audio-test-$$.opml"
    run_as_user env XDG_RUNTIME_DIR="$runtime_dir" "$snap_cmd" run termusic podcast export "$opml" \
        >"$tmp/export.log" 2>&1 || bail "termusic podcast export failed" "$tmp/export.log"
    server_toml="$config_dir/termusic/server.toml"
    [ -f "$server_toml" ] || bail "termusic did not write $server_toml"

    # The README's private-library command.
    run_as_user sed -i \
        -e "s|^music_dirs = .*|music_dirs = [\"$user_home/snap/termusic/common/Music\"]|" \
        -e "s|^download_dir = .*|download_dir = \"$user_home/snap/termusic/common/Music/podcast\"|" \
        "$server_toml"
    recipe_status=1
    if grep -Fxq "music_dirs = [\"$music_dir\"]" "$server_toml" &&
        grep -Fxq "download_dir = \"$music_dir/podcast\"" "$server_toml"; then
        recipe_status=0
    fi
    report "README recipe points server.toml at the snap folder" "$recipe_status"

    if [ "$home_was_connected" -eq 1 ]; then
        run_snapd disconnect termusic:home >/dev/null || bail "snap disconnect termusic:home failed"
        home_disconnected=1
    fi

    denied_status=1
    if ! probe_out=$(read_probe) && [[ "$probe_out" == *"Permission denied"* ]]; then
        denied_status=0
    fi
    report "real home is unreadable without the home plug" "$denied_status"
fi

run_tui() {
    local cmd
    cmd="{ sleep 5; printf L; sleep 20; printf q; sleep 1; printf y; } | timeout 40 script -qec '$snap_cmd run termusic' /dev/null"
    local -a env_args=(
        HOME="$user_home"
        TERM=xterm-256color
        XDG_RUNTIME_DIR="$runtime_dir"
    )
    if [ -n "$bus" ]; then
        env_args+=(DBUS_SESSION_BUS_ADDRESS="$bus")
    fi
    if [ "$(id -u)" -eq 0 ]; then
        sudo -u "$target_user" env "${env_args[@]}" sh -c "$cmd"
    else
        env "${env_args[@]}" sh -c "$cmd"
    fi
}

before=$(run_pactl list short sink-inputs | wc -l)
run_tui >"$tmp/tui.log" 2>&1 &
tui_pid=$!

observed=0
for _ in 1 2 3 4 5; do
    sleep 4
    after=$(run_pactl list short sink-inputs | wc -l)
    if [ "$after" -gt "$before" ]; then
        observed=1
        break
    fi
done

tui_status=0
wait "$tui_pid" || tui_status=$?
tui_pid=""

report "TUI exits cleanly" "$tui_status"
report "playback stream reaches Pulse" $((1 - observed))
printf '1..%d\n' "$total"

if [ "$failures" -ne 0 ]; then
    sed 's/^/  # /' "$tmp/tui.log" | tail -20
    exit 1
fi
