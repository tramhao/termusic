# shellcheck shell=sh
# Sourced by the goss.yaml checks that start termusic, as goss has no setup or
# teardown: default config, a null sink so nothing is audible, both undone on
# exit.
#
# goss does not kill a check that times out, so the limits in the scripts must
# end it, cleanup included, before its goss timeout.

retry() { for _ in $(seq 10); do "$@" && return; sleep 1; done; return 1; }
server_gone() { ! pgrep -u "$(id -u)" -x termusic-server >/dev/null; }
cfg="$HOME/snap/termusic/common/config"
tmp='' module=''
undo() { :; }
cleanup() {
  # A second Ctrl-C, or output to a goss that is gone, must not stop this.
  trap '' HUP INT PIPE TERM
  retry server_gone || { pkill -KILL -u "$(id -u)" -x termusic-server; retry server_gone; }
  undo
  rm -rf "$cfg" "$tmp"
  [ ! -d "$cfg.goss" ] || mv "$cfg.goss" "$cfg"
  [ -z "$module" ] || pactl unload-module "$module"
}
# Touch nothing while termusic runs or an earlier backup is in the way.
server_gone && [ ! -e "$cfg.goss" ] || exit 1
{ [ ! -d "$cfg" ] || mv "$cfg" "$cfg.goss"; } || exit 1
trap cleanup EXIT
trap 'exit 1' HUP INT PIPE TERM
tmp=$(mktemp -d "$HOME/termusic-goss.XXXXXX") || exit 1
module=$(pactl load-module module-null-sink sink_name=termusic-goss) || exit 1
export PULSE_SINK=termusic-goss TERM=xterm-256color

# A loud 60 s tone.
tone() {
  python3 -c 'import math, struct, sys, wave
with wave.open(sys.argv[1], "wb") as w:
    w.setparams((1, 2, 8000, 0, "NONE", ""))
    w.writeframes(b"".join(struct.pack("<h", int(30000 * math.sin(i / 3))) for i in range(8000 * 60)))' "$1"
}

# Silence records as zeros. The low bar tolerates a turned-down mixer.
audible() {
  timeout 2 parec -d "$PULSE_SINK.monitor" --latency-msec=100 --raw --format=s16le --channels=1 --rate=8000 |
    od -An -v -td2 -w2 | awk '$1 > 20 {found=1} END {exit !found}'
}

# Run the TUI, press L (load the library) until sound arrives, then quit.
play() {
  exec 3>&1
  {
    for _ in $(seq 5); do sleep 2; printf L; audible && echo audible >&3 && break; done
    printf q; sleep 1; printf y
  } | timeout 30 script -qec "snap run termusic ${1:+\"$1\"}" /dev/null >/dev/null
}
