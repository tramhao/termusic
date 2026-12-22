# Terminal Music and Podcast Player written in Rust

[![Build status](https://github.com/tramhao/termusic/actions/workflows/build.yml/badge.svg)](https://github.com/tramhao/termusic/actions)
[![crates.io](https://img.shields.io/crates/v/termusic.svg)](https://crates.io/crates/termusic)
[![dependency status](https://deps.rs/repo/github/tramhao/termusic/status.svg)](https://deps.rs/repo/github/tramhao/termusic)
[![MSRV](https://img.shields.io/badge/MSRV-1.90.0-blue)](https://releases.rs/docs/1.90.0/)

Listen to music and podcasts freely as both in freedom and free of charge!

<table>
    <tr>
        <td>
            <img src="https://github.com/tramhao/termusic/blob/master/screenshots/main.png?raw=true" alt="Main view" style="width: 500px;"/>
        </td>
        <td>
            <img src="https://github.com/tramhao/termusic/blob/master/screenshots/tageditor.png?raw=true" alt="Tag editor" style="width: 500px;"/>
        </td>
    </tr>
</table>

**Freedom**: As time goes by, online service providers control pretty much everything we listen to.
Complicated copyright issues make things worse.
If my favorite song cannot be found on a website, I'll probably just not listen to them for years.

**Free of charge**: You can download from YouTube, NetEase, Migu and KuGou for free.
No need to register for monthly paid memberships.

As a contributor of [GOMU](https://github.com/issadarkthing/gomu), I met serious problems during development. The main problem is data race condition.
So I rewrote the player in rust, and hope to solve the problem.

## Supported Formats

Below are the audio formats supported by the various backends.

In the case that metadata is not supported, an attempt will still be made to play the file.

| Container  | Rusty |  MPV  | Gstreamer | Metadata |
| :--------: | :---: | :---: | :-------: | :------: |
| MP4 / M4A  |  Yes  |  Yes  |    Yes    |   Yes    |
|    MP3     |  Yes  |  Yes  |    Yes    |   Yes    |
|    OGG     |  Yes  |  Yes  |    Yes    |   Yes    |
|    FLAC    |  Yes  |  Yes  |    Yes    |   Yes    |
|    ADTS    |  Yes  |  Yes  |    Yes    |   Yes    |
| WAV / AIFF |  Yes  |  Yes  |    Yes    |   Yes    |
|    CAF     |  Yes  |  Yes  |    Yes    |    No    |
| MKV / WebM |  Yes  |  Yes  |    Yes    |    No    |

|      Codec      | Rusty |  MPV  | Gstreamer |
| :-------------: | :---: | :---: | :-------: |
|     AAC-LC      |  Yes  |  Yes  |    Yes    |
|     HE-AAC      |  No   |  Yes  |    Yes    |
| MP3 / MP2 / MP1 |  Yes  |  Yes  |    Yes    |
|      FLAC       |  Yes  |  Yes  |    Yes    |
|       WAV       |  Yes  |  Yes  |    Yes    |
|     VORBIS      |  Yes  |  Yes  |    Yes    |
|      OPUS       | No*1  |  Yes  |    Yes    |
|      ADPCM      |  Yes  |  Yes  |    Yes    |
|       PCM       |  Yes  |  Yes  |    Yes    |

*1: `Opus` codec is supported in rusty backend if feature `rusty-libopus` is enabled.

## Installation

### Requirements

#### MSRV

The minimal Rust version required to build this project is `1.90.0`.

Note that using non-default features might increase the MSRV.

#### Dependencies

##### Linux

| Package name (ubuntu) | Package name (arch) | Required | Build-time-only |      Feature       |                      Description                      |   MSRV   |
| :-------------------: | :-----------------: | :------: | :-------------: | :----------------: | :---------------------------------------------------: | :------: |
|         `git`         |        `git`        |    X     |        X        |                    |                    version control                    |          |
|        `clang`        |       `clang`       |    X     |        X        |                    |       General Build tools (and sqlite compile)        |          |
|  `protobuf-compiler`  |     `protobuf`      |    X     |        X        |                    | communication protocol between server and client(tui) |          |
|    `libdbus-1-dev`    |       `dbus`        |    X     |     unknown     |                    |                  MPRIS media control                  |          |
|   `libasound2-dev`    |     `alsa-lib`      |    X     |     unknown     |                    |                     ALSA headers                      |          |
|       `yt-dlp`        |      `yt-dlp`       |          |                 |                    |                 Download some tracks                  |          |
|       `ffmpeg`        |      `ffmpeg`       |          |                 |                    |             Post-Processing for `yt-dlp`              |          |
|         `mpv`         |        `mpv`        |          |                 |       `mpv`        |                      MPV Backend                      |          |
|      `gstreamer`      |     `gstreamer`     |          |                 |       `gst`        |                   Gstreamer Backend                   |          |
|       `libopus`       |      `libopus`      |    X     |                 |  `rusty-libopus`   |          Opus codec support in rusty backend          | `1.89.0` |
|     `ueberzugpp`      |    `ueberzugpp`     |          |                 |  `cover-ueberzug`  |               Ueberzug protocol support               |          |
|     `libstdc++6`      |     `gcc-libs`      |          |                 | `rusty-soundtouch` |       Soundtouch requires linking to libstdc++        |          |

#### Windows

All the packages here can be installed via various sources, for ease of install the `winget` package name is listed.

|        Package name (winget)        |            Alternative Source             | Required | Build-time-only |      Feature       |                      Description                      |   MSRV   |
| :---------------------------------: | :---------------------------------------: | :------: | :-------------: | :----------------: | :---------------------------------------------------: | :------: |
|              `Git.Git`              |                                           |    X     |        X        |                    |                    version control                    |          |
| `Microsoft.VisualStudio.BuildTools` |                                           |    X     |        X        |                    |           General Windows (C++) build tools           |          |
|          `Google.Protobuf`          |                                           |    X     |        X        |                    | communication protocol between server and client(tui) |          |
|              `yt-dlp`               |                                           |          |                 |                    |                 Download some tracks                  |          |
|              `ffmpeg`               |                                           |          |                 |                    |             Post-Processing for `yt-dlp`              |          |
|               unknown               |                                           |          |                 |       `mpv`        |                      MPV Backend                      |          |
|               unknown               |                                           |          |                 |       `gst`        |                   Gstreamer Backend                   |          |
|             unavailable             | [libopus official site][libopus-download] |    X     |                 |  `rusty-libopus`   |          Opus codec support in rusty backend          | `1.89.0` |
|          *see list below*           |                                           |          |        X        | `rusty-soundtouch` |       Soundtouch requires linking to libstdc++        |          |

- See [MSVC Prerequisites: only the required components](https://rust-lang.github.io/rustup/installation/windows-msvc.html#installing-only-the-required-components-optional) for a minimal install

[libopus-download]: <https://opus-codec.org/downloads/> "Needs to be manually compiled for windows"

##### Windows `rusty-soundtouch`

Compiling feature `rusty-soundtouch` on windows requires a bunch extra dependencies that are otherwise not required.

It is recommended to just use the pre-built binaries by Github Actions to avoid installing ~2GB of extra C++ Dependencies and potentially having to mess around with dependencies.

If you actually still wanted to compile this yourself, you will need:

1. Install `C++ CMake tools for Windows` via `Microsoft.VisualStudio.BuildTools` (or also known as `Visual Studio Installer`)
2. Install a Clang compiler
  At the time of writing, `Microsoft.VisualStudio.BuildTools` does not provide a `clang.dll` / `libclang.dll`, which the `cc` crate needs for building C++.
  Instead, simply install `llvm` via `winget`: `winget install llvm`

This should be everything and feature `rusty-soundtouch` should compile without problems.

#### Backends

Default backend: `rusty`

|     Backend      | Requirements                                                                                                      |
| :--------------: | :---------------------------------------------------------------------------------------------------------------- |
| Symphonia(rusty) | On Linux [`libasound2-dev`](https://launchpad.net/ubuntu/noble/+package/libasound2-dev) is required for building. |
|    GStreamer     | [GStreamer](https://gstreamer.freedesktop.org)                                                                    |
|       MPV        | [MPV](https://mpv.io/)                                                                                            |

There are extra features for some backends:
Note that they are not enabled by default and potentially increase non-rust dependencies.

|      Feature       | Backend |                            Description                            | Extra Dependencies |   MSRV   |
| :----------------: | :-----: | :---------------------------------------------------------------: | :----------------: | :------: |
| `rusty-soundtouch` | `rusty` | Enable `soundtouch` compilation and use as default speed-modifier |                    |          |
|  `rusty-libopus`   | `rusty` |         Enable `libopus` support to support `opus` files          |     `libopus`      | `1.89.0` |

#### Album cover support

To display covers in the terminal itself, feature `cover` can be enabled.
To only enable specific protocols for cover support, see [tui/Cargo.toml#features](./tui/Cargo.toml).

Feature `cover-ueberzug` will require some ueberzug implementation to be present at runtime.

### Files

#### Configuration

Configuration files can be found in:

| System  |                   Path                    |
| :-----: | :---------------------------------------: |
|  Linux  |           `~/.config/termusic/`           |
|   Mac   | `~/Library/Application Support/termusic/` |
| Windows |           `%APPDATA%\termusic\`           |

Files & Folders:

|     Paths      |                   Description                    |
| :------------: | :----------------------------------------------: |
| `server.toml`  |             For server configuration             |
|   `tui.toml`   |              For TUI configuration               |
|   `themes/`    | Extra Themes to be selected in the Config Editor |
| `playlist.log` | The Playlist storing the current playlist/queue  |
| `library2.db`  |            The Indexed Music library             |
|   `data.db`    |               The Podcast Database               |

#### Logs

By default logs can be found in:

| System  |    Path    |
| :-----: | :--------: |
|  Linux  |  `/tmp/`   |
|   Mac   | `/tmp/`(?) |
| Windows |  `%TMP%\`  |

Files:

|         Files         |   Description   |
| :-------------------: | :-------------: |
| `termusic-server.log` | The server logs |
|  `termusic-tui.log`   |  The TUI logs   |
| `termusic-cover.EXT`  |   MPRIS cover   |

The default log level is `WARNING` (can be changed via [`RUST_LOG`](https://docs.rs/env_logger/latest/env_logger/#enabling-logging)).

Note that log files are only created on the first log line to be saved.

### Official Install Sources

#### Cargo

```bash
cargo install termusic termusic-server --locked
```

#### cargo-binstall

```bash
cargo binstall termusic termusic-server
```

#### Snap

```bash
sudo snap install termusic
```

The snap is strictly confined. Its configuration, library database and
playlists live in `~/snap/termusic/common/config/termusic/`, and its logs in
`~/snap/termusic/current/tmp/`.

What the snap can access:

- Read and write non-hidden files anywhere in your home directory, through the
  automatically connected `home` interface. termusic needs this for your music
  library, tag edits and podcast downloads. Hidden files and folders directly in
  your home (`~/.ssh`, `~/.config`, `~/.bashrc`) are denied, but hidden folders
  deeper down, such as a project's `.git`, are not.
- Outbound network access, for podcasts, streams, and lyrics, cover and song
  search; and accepting connections, used between the TUI and its server.
- Audio playback through PulseAudio or PipeWire (no recording), and MPRIS
  media controls on the session bus.
- Removable media (`/media`, `/run/media`, `/mnt`) only after
  `sudo snap connect termusic:removable-media`.

Downloading tracks from YouTube, NetEase, Migu or KuGou needs `yt-dlp`, which
the snap does not include, so it is not available in the snap.

##### Private library

To keep termusic away from the rest of your home directory, give it a library
inside its own snap folder and disconnect `home`:

```bash
mkdir -p ~/snap/termusic/common/Music
# Copy or move your music into ~/snap/termusic/common/Music, then start
# termusic once and quit it, so that it writes its default configuration.
sed -i \
  -e "s|^music_dirs = .*|music_dirs = [\"$HOME/snap/termusic/common/Music\"]|" \
  -e "s|^download_dir = .*|download_dir = \"$HOME/snap/termusic/common/Music/podcast\"|" \
  ~/snap/termusic/common/config/termusic/server.toml
sudo snap disconnect termusic:home
```

The disconnection survives snap updates. Tag edits and podcast downloads then
only touch files in that folder. `sudo snap connect termusic:home` undoes it.

The `.snap` files attached to GitHub releases carry signed build provenance.
Verify one with:

```bash
gh attestation verify termusic_<version>_amd64.snap --repo tramhao/termusic \
  --signer-workflow tramhao/termusic/.github/workflows/snap-release.yml
```

### From Source

```bash
git clone https://github.com/tramhao/termusic.git
cd termusic
make
```

Then install with:

```bash
make install
```

By default, termusic can display album covers in Kitty or iTerm2.
If you need album covers displayed on other terminals, you can enable the `sixel` protocol or use a ueberzug implementation(x11/xwayland only).

To build all backends and all cover protocols and install them in your home:

```bash
make full
```

Finally, you can run it with:

```bash
~/.local/share/cargo/bin/termusic
```

To build with all backends and all cover protocols without copying binaries elsewhere:

```bash
make all-backends
```

### Unofficial Install Sources

The following are ways to install termusic, but may differ in configuration and support.

They are not maintained by the termusic project itself.

#### Arch Linux

Arch Linux users can install `termusic` from the [official repositories](https://archlinux.org/packages/extra/x86_64/termusic) using [pacman](https://wiki.archlinux.org/title/pacman).

```bash
pacman -S termusic
```

#### Arch Linux GIT (AUR)

Arch Linux users can install [`termusic-git` from the AUR](https://aur.archlinux.org/packages/termusic-git) using [pamac](https://aur.archlinux.org/packages/pamac-cli) or any other [AUR helper](https://wiki.archlinux.org/title/AUR_helpers).

```bash
pamac install termusic-git
```

#### macOS

macOS users can install termusic from [Homebrew](https://brew.sh/) through its [Formula](https://formulae.brew.sh/formula/termusic)

```bash
brew install termusic
```

#### NetBSD

NetBSD users can install `termusic` from the official repositories.

```bash
pkgin install termusic
```

#### Nix/NixOS

Either in the user's environment:

```bash
nix-env --install termusic
```

Or declaratively in `/etc/nixos/configuration.nix`:

```nix
{
    environment.systemPackagess = with pkgs; [
      ...
      termusic
    ];
}
```

### Availability

[![Packaging status](https://repology.org/badge/vertical-allrepos/termusic.svg?columns=2)](https://repology.org/project/termusic/versions)

## TODO

- [ ] Better interface to adjust timestamp of lyric.
- [ ] Rating and sync support.
- [x] Multiple root and easy switch.
- [x] Save playlists.
- [x] Listen to rss feeds/Podcasts. Need a new layout.

## Contributing and issues 🤝🏻

Contributions, bug reports, new features and questions are welcome! 😉
If you have any question or concern, or you want to suggest a new feature, or you want just want to improve termusic, feel free to open an issue or a PR.

Please follow [our contributing guidelines](CONTRIBUTING.md)

## Contributors

hasezoey

## Thanks

- [tui-realm](https://github.com/veeso/tui-realm)
- [termscp](https://github.com/veeso/termscp)
- [netease-cloud-music-gtk](https://github.com/gmg137/netease-cloud-music-gtk)
- [alacritty-themes](https://github.com/rajasegar/alacritty-themes)
- [shellcaster](https://github.com/jeff-hughes/shellcaster)
- [stream-download](https://github.com/aschey/stream-download-rs)

## License

MIT License for main part of code.
GPLv3 for Podcast code under `lib/src/podcast/mod.rs`. Comes from shellcaster.
