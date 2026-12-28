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

## Installed snap checks

```sh
sudo snap install --dangerous termusic_*.snap
sudo apt install goss pulseaudio-utils shellcheck
sudo -v
make snap-test
```

`make snap-test` first runs `make snap-lint`, which needs no snap: `shellcheck`
on the wrapper, the configure hook and `session.sh`.

[`goss.yaml`](goss.yaml) holds [goss](https://github.com/goss-org/goss) checks
that use the installed snap from the outside: `snap`, the `termusic` command,
the session bus, the sound server, and the files left in your home. They cover
audio playback and the private-library recipe from the snap's description. The
checks that start termusic share their setup and cleanup in
[`session.sh`](session.sh).

Run them as your normal user in a session with a session bus and a running Pulse
or PipeWire server, with termusic closed. The checks that start termusic:

- move your snap config to `~/snap/termusic/common/config.goss` and restore it
  afterwards,
- play into a temporary null sink, so nothing reaches your speakers,
- fail without changing anything while a termusic server is running or
  `config.goss` exists.

The `log-level` and private-library checks call `sudo -n`, so run `sudo -v` first
unless sudo needs no password. A run leaves `log-level` unset, and disconnects
and reconnects `termusic:home`.

Ctrl-C and goss timeouts don't stop a running check. It restores your setup by
itself within a minute, so wait for that before starting termusic. If
a run is killed outright, replace `config` with `config.goss` yourself and check
`snap connections termusic` for `home`.
