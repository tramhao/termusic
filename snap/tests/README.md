# Snap tests

These tests are not part of `make test`; they exercise `snap/` packaging and the
installed snap. `make snap-test` runs all of them.

`.github/workflows/snap-build.yml` packs amd64 and arm64 snaps, installs them,
and runs the [installed snap checks](#installed-snap-checks), on pull requests
only.

`.github/workflows/snap-release.yml` packs and releases both architectures on
pushes to `master` and on `vX.Y.Z` tag pushes, and can be dispatched manually
with optional `tag` and `channel` inputs. It requires the
`SNAPCRAFT_STORE_CREDENTIALS` secret in the `snap-store` environment; see
[Release setup](#release-setup). A tag without a channel goes to
`<major>/stable`; a channel without a tag uses the default branch; with neither,
the default branch goes to `latest/edge`. A missing non-`latest` track makes the
release fail with an error; create the track in the Snap Store (or request it
on the Snapcraft forum), then re-run the failed job.

The `mpris-dbus` session-bus slot needs a one-time Snap Store declaration.
Request it in the Snapcraft forum's store-requests category before the first
upload, or the first revision stays in manual review.

Both workflows run `snapcraft pack`, which builds in a clean LXD instance. A
separate `attest` job, the only one with `id-token: write`, signs SLSA build
provenance for both `.snap` files before anything is uploaded. Tagged releases
attach both `.snap` files (`amd64` and `arm64`) to the GitHub release.

## Release setup

The release job runs in the `snap-store` GitHub environment, and only that job
can read the store credentials. A repository admin sets it up once:

1. Settings -> Environments -> New environment `snap-store`. Under
   "Deployment branches and tags", choose "Selected branches and tags" and add
   the branch `master` and the tag pattern `v*`. Required reviewers are
   optional; they also hold every `latest/edge` release from `master`.
2. Export credentials limited to this snap, to the upload and release ACLs
   (`package_access` is needed for the track check), and to one year:

   ```sh
   snapcraft export-login --snaps=termusic \
     --acls package_access,package_push,package_update,package_release \
     --expires "$(date -d '+1 year' +%F)" snapcraft-credentials.txt
   gh secret set SNAPCRAFT_STORE_CREDENTIALS --env snap-store < snapcraft-credentials.txt
   rm snapcraft-credentials.txt
   ```

   They are not limited with `--channels`, because releases go to
   `latest/edge`, `<major>/stable`, or whichever channel a dispatch names.
3. Delete any repository-level secret of the same name:
   `gh secret delete SNAPCRAFT_STORE_CREDENTIALS`.

Re-export before the expiry date; an expired credential fails the upload step.
Start manual dispatches from `master` or a `v*` tag, because the environment
rejects other refs. The `tag` input still selects what is built.

## Run all snap tests

```sh
sudo snap install --dangerous termusic_*.snap
sudo apt install goss pulseaudio-utils
sudo -v
make snap-test
```

This runs the installed snap checks and the audio test.

## Installed snap checks

```sh
goss -g snap/tests/goss.yaml validate --max-concurrent 1
```

[`goss.yaml`](goss.yaml) holds [goss](https://github.com/goss-org/goss) checks
that use the installed snap from the outside: `snap`, the `termusic` command,
the session bus, the sound server, and the files left in your home.

Run them as your normal user in a session with a session bus and a running Pulse
or PipeWire server, with termusic closed. The `log-level` check calls `sudo -n`,
so run `sudo -v` first unless sudo needs no password; it unsets `log-level`
afterwards. The TUI check assumes the default termusic config.

## Audio integration test

```sh
# The snap must already be installed.
./snap/tests/audio-test.sh
```

Requires a running PulseAudio or PipeWire server with `pactl`, plus `python3`,
`script(1)`, and `timeout(1)`. The test:

- backs up the snap config and restores it,
- creates `~/Music` only if missing and adds a temporary 30 s WAV,
- loads a Pulse null sink and makes it the default,
- starts the TUI, loads the library with `L`, and checks that a Pulse sink input
  appears,
- removes the WAV, restores the default sink, and restores the config.

It reports a TAP `# SKIP` and exits 0 when its prerequisites are unavailable.

To test the private-library recipe from the top-level README instead:

```sh
sudo ./snap/tests/audio-test.sh --private-library
```

This keeps the WAV in `~/snap/termusic/common/Music`, applies the README's
`sed` command to a fresh `server.toml`, disconnects `termusic:home`, and checks
that a probe file in the real home is readable before and denied after.
`home` is reconnected on exit if it was connected. It needs root or sudo and
is not part of `make snap-test`.
