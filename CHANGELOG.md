# Changelog

<!--The following ones were manually written before release-plz-->

## [v0.14.0](https://github.com/tramhao/termusic/compare/0.13.2..0.14.0)

Released on: 2026.12.24

### Highlights

This release includes a lot of changes, so here are the most important highlights.

#### Upgraded Playlist

A new custom Component has been made for the `Playlist`(Queue), which improves the usability a lot.
It also allows for easier customization to our needs.

The playlist, both on the server and the TUI have been changed to only load the track data that is necessary,
resulting in startup and additions being a lot faster on slower mediums (like HDDs).

#### TUI Coloring

We made a couple of passes through the coloring of the TUI and it should now be a lot more consistent.

Additionally, Catppuccin themes have been added. (Note that existing installs will need to clear existing themes first)

#### Playlist Sorting

A option to sort the current playlist/queue has been added. It can be accessed by default via `,`(comma) keybinding.
Current sort options:
- Alphanumeric
- Most Played
- Recency
- First Added / First seen in database
- Frecency (Frequency + Recency, zoxide like)
- Duration

#### Change of default Tempo Stretcher for `rusty`

In previous versions we had introduced `soundtouch` as a alternative non-default Tempo Stretcher for the `rusty` backend.
Now we introduced `wsola` as the default Tempo Stretcher over the naive rodio one. No extra dependencies necessary.

#### TUI CLI subcommands

The TUI now has subcommands for quickly running some changes against a live server, instead of having to fully open the TUI.
The highlighted subcommands being:
- next / previous
- play / pause / toggle-pause
- volume-up / volume-down
- speed-up / speed-down
- seek-forwards / seek-backward
- restart-track
- quit

#### Usage of XDG directories

Previously termusic made inconsistent use of XDG directories (or equivalent on other systems).
Now termusic makes use of `XDG_MUSIC_DIR` instead of static `~/Music` as the default music directory.
This changes nothing for existing installations.

### Breaking Changes

- Add podcast refresh and playlist sort subcommands ([#750](https://github.com/tramhao/termusic/pull/750))
  - **BREAKING CHANGE**: move podcast export & import from `termusic CMD` to `termusic podcast CMD`

- *lib::config::v2::tui::theme::styles*: Correctly map "Foreground" and "Background" colors to "Reset" ([#756](https://github.com/tramhao/termusic/pull/756))
  - **BREAKING CHANGE**: Using the native theme, "Foreground" and "Background" colors are now mapped according to the terminals "Foreground" and "Background" instead of into "White" and "Black".

### Features

- Add podcast refresh and playlist sort subcommands ([#750](https://github.com/tramhao/termusic/pull/750))
- Change MSRV to 1.90 ([#715](https://github.com/tramhao/termusic/pull/715))
- Allow customizing the volume step in server config ([#792](https://github.com/tramhao/termusic/pull/792))
- *cli*: Refactor to use Playback wrapper, add Play/Pause commands ([#733](https://github.com/tramhao/termusic/pull/733))
- *cli*: Add volumeup/volumedown aliases ([#733](https://github.com/tramhao/termusic/pull/733))
- *lib*: Add migration 002, DB columns, frecency, upsert fix ([#743](https://github.com/tramhao/termusic/pull/743))
- *lib*: Expose added_at in TrackRead for first-added sort ([#746](https://github.com/tramhao/termusic/pull/746))
- *lib*: Add rpc definition for restart track ([#717](https://github.com/tramhao/termusic/pull/717))
- *lib::config*: Use XDG-style variables for default music paths ([#837](https://github.com/tramhao/termusic/pull/837))
- *lib::library::SearchTracksDatabase*: Add options to resolve directory and playlist ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::proto::library*: Attach a request_id to the search ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::proto::library*: Add rpc functions for searching for playlists & directories ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::proto::library*: Add rpc function for getting random tracks ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::proto::library*: Add track search ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::proto::library*: Add database search functions except tracks ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::proto::library*: Add service ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::proto::library::SearchDatabaseRequest*: Add text search ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::proto::server*: Add rpc "Info" to fetch server information ([#780](https://github.com/tramhao/termusic/pull/780))
- *lib::track::full_track*: Add more fields ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::track::full_track*: Load lyric from .lrc file if no embedded exist ([#760](https://github.com/tramhao/termusic/pull/760))
- *lig::proto::library*: Add function for database scan path ([#830](https://github.com/tramhao/termusic/pull/830))
- *playback*: Restart current track on SkipPrevious when past configurable threshold ([#739](https://github.com/tramhao/termusic/pull/739))
- *playback*: Add track cache & track loader ([#824](https://github.com/tramhao/termusic/pull/824))
- *playback*: Implement DB-dependent sort logic and play-count tracking ([#743](https://github.com/tramhao/termusic/pull/743))
- *playback*: Enable macOS media key support via AppKit run loop ([#726](https://github.com/tramhao/termusic/pull/726))
- *playback::rusty::source*: Add wsola as a custom speed modifier ([#794](https://github.com/tramhao/termusic/pull/794))
- *playback::rusty::source::custom_speed*: Change default timestrecher to be wsola ([#798](https://github.com/tramhao/termusic/pull/798))
- *proto*: Add DB-dependent SortCriterion values ([#743](https://github.com/tramhao/termusic/pull/743))
- *proto*: Add SortCriterion base values and SortPlaylist RPC ([#746](https://github.com/tramhao/termusic/pull/746))
- *server*: Add SortPlaylist handler, gRPC client, and sort logic ([#746](https://github.com/tramhao/termusic/pull/746))
- *server*: Serve library service ([#830](https://github.com/tramhao/termusic/pull/830))
- *server & playback*: Lazy load playlist value ([#824](https://github.com/tramhao/termusic/pull/824))
- *tui*: Re-enable playlist title duration again ([#832](https://github.com/tramhao/termusic/pull/832))
- *tui*: Implement new tracks text search ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui*: Implement grpc random tracks ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui*: Implement directory & playlist search rpc ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui*: Implement grpc track search ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui*: Implement database search via grpc except tracks ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui*: Move database path scanning to server ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui*: Replace TMPTrackLoader with grpc ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui*: Add playlist nerdfont symbols and option for custom symbols ([#752](https://github.com/tramhao/termusic/pull/752))
- *tui*: Add sort popup with DB-dependent criteria and UX polish ([#743](https://github.com/tramhao/termusic/pull/743))
- *tui*: Add playlist sort popup with key bindings ([#746](https://github.com/tramhao/termusic/pull/746))
- *tui*: Add help description for restart track ([#717](https://github.com/tramhao/termusic/pull/717))
- *tui*: Subscribe to key event for restart track ([#717](https://github.com/tramhao/termusic/pull/717))
- *tui*: Add config editor option for restart track ([#717](https://github.com/tramhao/termusic/pull/717))
- *tui*: Define & link client function to keybinding for restart track ([#717](https://github.com/tramhao/termusic/pull/717))
- *tui*: Add Catppuccin themes (latte, frappe, macchiato, mocha) ([#732](https://github.com/tramhao/termusic/pull/732))
- *tui*: Define keybinding for restart track ([#717](https://github.com/tramhao/termusic/pull/717))
- *tui::ui*: Lazy load playlist values ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::components::config_editor::general*: Add field for volume_step ([#840](https://github.com/tramhao/termusic/pull/840))
- *tui::ui::components::database*: Debounce and cancel old requests ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui::ui::components::playlist*: Grey-out previously played entries in specific loop modes ([#745](https://github.com/tramhao/termusic/pull/745))
- *tui::ui::components::playlist*: Create new custom component for better handling ([#745](https://github.com/tramhao/termusic/pull/745))
- *tui::ui::components::search_data_loading*: Add component ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::model::tmp_trackloader*: Add cancel options ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::model::tmp_trackloader*: Add function to load data which is not cached ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::server_req_actor*: Add a taskpool for parallel requests ([#836](https://github.com/tramhao/termusic/pull/836))
- *tui::ui::server_req_actor*: Add "library" service ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui::ui::track_cache*: Add function to get track with special notify ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::track_cache*: Add module ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::track_id*: Add module ([#785](https://github.com/tramhao/termusic/pull/785))

### Bug Fixes

- Persist sort order and restore album cover on popup dismiss ([#746](https://github.com/tramhao/termusic/pull/746))
- Add "mp4" as supported filetype ([#724](https://github.com/tramhao/termusic/pull/724))
- *cli*: Address review feedback - remove ToggleGapless, remove stop alias, use RunningStatus, print results ([#733](https://github.com/tramhao/termusic/pull/733))
- *cli*: Satisfy clippy if_not_else lint ([#733](https://github.com/tramhao/termusic/pull/733))
- *lib*: Send a User-Agent for podcast feed and episode download requests ([#804](https://github.com/tramhao/termusic/pull/804))
- *lib*: Enable foreign keys on all database connections ([#803](https://github.com/tramhao/termusic/pull/803))
- *lib*: Add context on which database the migration failed ([#764](https://github.com/tramhao/termusic/pull/764))
- *lib::config::v2::tui::theme::styles*: Correctly map "Foreground" and "Background" colors to "Reset" ([#756](https://github.com/tramhao/termusic/pull/756))
- *lib::config::v2::tui::theme::styles*: Change "Progress"'s foreground color to also be "foreground" ([#704](https://github.com/tramhao/termusic/pull/704))
- *lib::new_database::migrate*: Add config field "last_updated_with" ([#781](https://github.com/tramhao/termusic/pull/781))
- *lib::new_database::migrate*: Serialize concurrent library database migrations ([#778](https://github.com/tramhao/termusic/pull/778))
- *lib::podcast::download_file*: Use a BufWriter ([#833](https://github.com/tramhao/termusic/pull/833))
- *lib::proto::library*: Rename returned TrackResponse to GetTrackResponse ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::songtag::lrc*: Change to allow missing milliseconds in time parsing ([#806](https://github.com/tramhao/termusic/pull/806))
- *lib::track::full_track*: Return empty LyricData instead of error ([#761](https://github.com/tramhao/termusic/pull/761))
- *lib::track::read_metadata*: Support reading unsynced lyric frames from id3v2 (mp3) again ([#761](https://github.com/tramhao/termusic/pull/761))
- *lib::xywh*: Fit cover size to terminal width and height ([#826](https://github.com/tramhao/termusic/pull/826))
- *playback*: Write cover art to temp file for MPRIS Now Playing ([#726](https://github.com/tramhao/termusic/pull/726))
- *playback*: Fix mpris & discord to show "Stopped" state correctly ([#719](https://github.com/tramhao/termusic/pull/719))
- *playback,server*: Reset next_track_index after shuffle & sort_by_mode ([#748](https://github.com/tramhao/termusic/pull/748))
- *playback::backends::rusty*: Send a User-Agent for podcast and radio streams ([#804](https://github.com/tramhao/termusic/pull/804))
- *playback::backends::rusty*: Dont panic on cpal error, log it instead ([#711](https://github.com/tramhao/termusic/pull/711))
- *playback::mpris*: Reduce position / progress flicker on PAUSE ([#719](https://github.com/tramhao/termusic/pull/719))
- *playback::mpris*: Reduce position / progress flicker on RESUME ([#719](https://github.com/tramhao/termusic/pull/719))
- *playback::mpris*: Dont set Running Status in "set_track" ([#719](https://github.com/tramhao/termusic/pull/719))
- *playback::mpv*: Resume backend after loading new track when previously paused ([#744](https://github.com/tramhao/termusic/pull/744))
- *playback::playlist*: Continue correctly after swapping current track positions ([#711](https://github.com/tramhao/termusic/pull/711))
- *playback::playlist::shuffle*: Mark playlist as modified ([#746](https://github.com/tramhao/termusic/pull/746))
- *playback::playlist::sort_by_mode*: Restore tracks on error ([#824](https://github.com/tramhao/termusic/pull/824))
- *playback::rusty*: Remove "radio_downloaded" ([#801](https://github.com/tramhao/termusic/pull/801))
- *playback::rusty::decoder::decode_loop*: Use "Packet::pts" over "Packet::dts" ([#791](https://github.com/tramhao/termusic/pull/791))
- *playback::rusty::source::soundtouch*: In bypass, take CHANNEL amount at once and output that before transitioning ([#794](https://github.com/tramhao/termusic/pull/794))
- *playback::rusty::source::wsola*: Implement 1.0 speed bypass ([#794](https://github.com/tramhao/termusic/pull/794))
- *server*: Play specific track is now working again ([#697](https://github.com/tramhao/termusic/pull/697))
- *server*: Increase stream capacity to 64 events ([#749](https://github.com/tramhao/termusic/pull/749))
- *server::player_eos*: Take enqueued status ([#824](https://github.com/tramhao/termusic/pull/824))
- *server::start_playlist_save_interval*: Avoid deadlock by using dedicated blocking threadpool ([#824](https://github.com/tramhao/termusic/pull/824))
- *tui*: Preserve Kitty cover art aspect ratio ([#811](https://github.com/tramhao/termusic/pull/811))
- *tui*: Dont change terminal mode before logger is adapted ([#800](https://github.com/tramhao/termusic/pull/800))
- *tui*: Refuse to start if the tui binary is part of the termusic workspace, but no server binary is present ([#779](https://github.com/tramhao/termusic/pull/779))
- *tui*: Add fallback log information if no server logs could be collected during startup ([#772](https://github.com/tramhao/termusic/pull/772))
- *tui*: Wait until the last events are send to the server before exiting ([#735](https://github.com/tramhao/termusic/pull/735))
- *tui*: Retain Kitty cover sizing limits ([#811](https://github.com/tramhao/termusic/pull/811))
- *tui,server,playback*: Address review nits ([#746](https://github.com/tramhao/termusic/pull/746))
- *tui::ui*: Add selected track on enter in database search ([#839](https://github.com/tramhao/termusic/pull/839))
- *tui::ui*: Adjust some cache loading defaults to have more cached ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui*: Add msg reload theme for non-remount components ([#768](https://github.com/tramhao/termusic/pull/768))
- *tui::ui::components*: Send a User-Agent for podcast search and image requests ([#804](https://github.com/tramhao/termusic/pull/804))
- *tui::ui::components*: Change all search results to use a consistent "No matches" table ([#783](https://github.com/tramhao/termusic/pull/783))
- *tui::ui::components*: Fix remainder of components not setting "inactive(bg)" ([#769](https://github.com/tramhao/termusic/pull/769))
- *tui::ui::components*: Log errors when fetching lyrics ([#761](https://github.com/tramhao/termusic/pull/761))
- *tui::ui::components*: Common footer styling ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components*: Fix "List" having changed their Attribute and Value type ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components*: Change highlight REVERSE to be the same as before tuirealm 4.0 ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components*: Change highlight coloring to be the same as before tuirealm 4.0 ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components::config_editor*: Actually save theme style value from "important popup" and "fallback" to the config ([#725](https://github.com/tramhao/termusic/pull/725))
- *tui::ui::components::config_editor*: Consistently use "fallback" style ([#725](https://github.com/tramhao/termusic/pull/725))
- *tui::ui::components::config_editor::color*: Cycle up/down focus within color pane items instead of wrapping into the theme select table ([#734](https://github.com/tramhao/termusic/pull/734))
- *tui::ui::components::config_editor::general*: Have color for selected highlight ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components::config_editor::general*: Change inactive inputs to not reset ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components::database*: Change database search to use exact names ([#817](https://github.com/tramhao/termusic/pull/817))
- *tui::ui::components::database*: Change default text to indicate that no search was done yet ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components::database::database_add_all_results*: Make sure tracks are unique ([#817](https://github.com/tramhao/termusic/pull/817))
- *tui::ui::components::database::database_update_search_tracks*: Handle "None" being returned ([#817](https://github.com/tramhao/termusic/pull/817))
- *tui::ui::components::labels::DownloadSpinner*: Dont step if not shown ([#784](https://github.com/tramhao/termusic/pull/784))
- *tui::ui::components::lyric*: Increase max title length ([#795](https://github.com/tramhao/termusic/pull/795))
- *tui::ui::components::orx_music_library*: Change search to actually show a message if no matches ([#783](https://github.com/tramhao/termusic/pull/783))
- *tui::ui::components::orx_music_library*: Fix "MusicLibData::new" not actually using the verified "cell" ([#766](https://github.com/tramhao/termusic/pull/766))
- *tui::ui::components::playlist*: Always try to clamp the view ([#745](https://github.com/tramhao/termusic/pull/745))
- *tui::ui::components::playlist*: Fix re-select after shuffle ([#745](https://github.com/tramhao/termusic/pull/745))
- *tui::ui::components::playlist*: Reset offset once list clears ([#745](https://github.com/tramhao/termusic/pull/745))
- *tui::ui::components::playlist::playlist_add*: Filter-out directories as those are invalid paths for "PlaylistAdd" ([#749](https://github.com/tramhao/termusic/pull/749))
- *tui::ui::components::playlist::playlist_comp*: Fix accidental conditions being wrongly evaluated ([#787](https://github.com/tramhao/termusic/pull/787))
- *tui::ui::components::podcast*: Change search to actually show a message if no matches ([#783](https://github.com/tramhao/termusic/pull/783))
- *tui::ui::components::popups::message*: Fix never unmounting message ([#784](https://github.com/tramhao/termusic/pull/784))
- *tui::ui::components::tag_editor::te_input*: Change to not reset broder color on unfocused ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components::xywh::fetch_podcast_image*: Remove intermediate lofty image parsing ([#737](https://github.com/tramhao/termusic/pull/737))
- *tui::ui::model::playlist*: Update "current track index" on swap ([#711](https://github.com/tramhao/termusic/pull/711))
- *tui::ui::model::playlist*: Update "current track index" on delete ([#711](https://github.com/tramhao/termusic/pull/711))
- *tui::ui::model::update*: Always reload all things on "TrackChanged" ([#711](https://github.com/tramhao/termusic/pull/711))
- *tui::ui::server_req_actor::handle_library_gettracks*: Try loading from cache again ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui::ui::track_cache*: Use a weak sender ([#830](https://github.com/tramhao/termusic/pull/830))

### Performance

- *lib::new_database::artist_ops::get_all_artists_like*: Use cached statement ([#817](https://github.com/tramhao/termusic/pull/817))
- *tui::ui::run*: De-duplicate "ForceRedraw" messages ([#785](https://github.com/tramhao/termusic/pull/785))

### Dependencies

- *lib::prost-types*: Add dependency ([#830](https://github.com/tramhao/termusic/pull/830))
- *pinyin*: Move to only be in tui ([#737](https://github.com/tramhao/termusic/pull/737))
- *playback*: Upgrade to symphonia "0.6.0" ([#697](https://github.com/tramhao/termusic/pull/697))
- *playback::assert_fs*: Add dev-dependency ([#749](https://github.com/tramhao/termusic/pull/749))
- *playback::async-ringbuf*: Remove unused dependency ([#800](https://github.com/tramhao/termusic/pull/800))
- *playback::async-trait*: Remove dependency ([#790](https://github.com/tramhao/termusic/pull/790))
- *playback::criterion*: Remove unused dependency ([#800](https://github.com/tramhao/termusic/pull/800))
- *playback::indoc*: Add dev-dependency ([#749](https://github.com/tramhao/termusic/pull/749))
- *playback::predicates*: Add dev-dependency ([#749](https://github.com/tramhao/termusic/pull/749))
- *playback::rodio-async-sync-bridge*: Update to 0.2.0 ([#800](https://github.com/tramhao/termusic/pull/800))
- *playback::rodio-async-sync-bridge*: Add dependency ([#800](https://github.com/tramhao/termusic/pull/800))
- *playback::wsola*: Add dependency ([#794](https://github.com/tramhao/termusic/pull/794))
- *server::shellexpand & walkdir*: Add dependency ([#830](https://github.com/tramhao/termusic/pull/830))
- *tuirealm*: Update to 4.1.0 ([#704](https://github.com/tramhao/termusic/pull/704))

### Miscellaneous Tasks

- Remove shellexpand from tui & server ([#837](https://github.com/tramhao/termusic/pull/837))
- Update crate descriptions & basic README outline ([#801](https://github.com/tramhao/termusic/pull/801))
- *Cargo.toml*: Move outdated extra version info ([#737](https://github.com/tramhao/termusic/pull/737))
- *Cargo.toml*: Remove feature "rusty-simd" as it is now enabled by default ([#697](https://github.com/tramhao/termusic/pull/697))
- *Cargo.toml*: Remove transistive "cc" dependency workaround ([#704](https://github.com/tramhao/termusic/pull/704))
- *Cargo.toml*: Move "objc2" dependency to workspace list ([#737](https://github.com/tramhao/termusic/pull/737))
- *cargo.toml*: Remove redundant "homepage" ([#801](https://github.com/tramhao/termusic/pull/801))
- *lib::Cargo.toml*: Remove "alphanumeric-sort" dependency ([#737](https://github.com/tramhao/termusic/pull/737))
- *lib::Cargo.toml*: Remove "wildmatch" dependency ([#737](https://github.com/tramhao/termusic/pull/737))
- *lib::Cargo.toml*: Remove "unicode-width" dependency ([#737](https://github.com/tramhao/termusic/pull/737))
- *lib::Cargo.toml*: Remove "textwrap" dependency ([#737](https://github.com/tramhao/termusic/pull/737))
- *lib::Cargo.toml*: Remove "escaper" dependency ([#737](https://github.com/tramhao/termusic/pull/737))
- *playback::rusty::source*: Remove unused "sonic" rust rewrite ([#794](https://github.com/tramhao/termusic/pull/794))

### Refactor

- Fix clippy issue ([#837](https://github.com/tramhao/termusic/pull/837))
- Remove a bunch of Track -> TrackId convertion expects ([#824](https://github.com/tramhao/termusic/pull/824))
- Move "TrackId" struct to lib ([#824](https://github.com/tramhao/termusic/pull/824))
- Move protobuf server and client into sub-folders ([#773](https://github.com/tramhao/termusic/pull/773))
- Move "frecency_score" to playback ([#749](https://github.com/tramhao/termusic/pull/749))
- More information about seek commands and errors ([#790](https://github.com/tramhao/termusic/pull/790))
- *lib*: Document some functions regarding metadata & lyric ([#761](https://github.com/tramhao/termusic/pull/761))
- *lib::build*: Recursively collect proto file ([#830](https://github.com/tramhao/termusic/pull/830))
- *lib::config::v2*: Use FromStr over TryFrom<&str> ([#845](https://github.com/tramhao/termusic/pull/845))
- *lib::podcast::db*: Change to be share & clonable ([#784](https://github.com/tramhao/termusic/pull/784))
- *lib::proto*: Split queue(playlist) commands into separate file ([#773](https://github.com/tramhao/termusic/pull/773))
- *lib::proto*: Split stream commands into separate file ([#773](https://github.com/tramhao/termusic/pull/773))
- *lib::proto*: Split server-level commands into separate file ([#773](https://github.com/tramhao/termusic/pull/773))
- *lib::proto*: Rename the service to "PlayerControl" ([#773](https://github.com/tramhao/termusic/pull/773))
- *lib::proto*: Move some common types into separate file ([#773](https://github.com/tramhao/termusic/pull/773))
- *lib::proto*: Change main player to be in the "termusic" namespace ([#773](https://github.com/tramhao/termusic/pull/773))
- *lib::proto*: Remove "title" and "duration" info from "PlaylistAddTrack" ([#749](https://github.com/tramhao/termusic/pull/749))
- *lib::proto::player*: Change seeking to be a single call ([#774](https://github.com/tramhao/termusic/pull/774))
- *lib::proto::player*: Change speed setting to be a single call ([#774](https://github.com/tramhao/termusic/pull/774))
- *lib::proto::player*: Change volume setting to be a single call ([#774](https://github.com/tramhao/termusic/pull/774))
- *lib::proto::player*: Allow setting specific running state ([#774](https://github.com/tramhao/termusic/pull/774))
- *lib::proto::player*: Remove response type from seek requests ([#773](https://github.com/tramhao/termusic/pull/773))
- *lib::proto::queue*: Change "ChangeLoopMode" to allow setting specific mode ([#774](https://github.com/tramhao/termusic/pull/774))
- *lib::proto::stream*: Change "add_track" to return multiple ([#774](https://github.com/tramhao/termusic/pull/774))
- *lib::taskpool*: Add function to get a child cancel token ([#785](https://github.com/tramhao/termusic/pull/785))
- *lib::track*: Move metadata fetching to own module ([#749](https://github.com/tramhao/termusic/pull/749))
- *lib::track*: Move duration formatting to own module ([#749](https://github.com/tramhao/termusic/pull/749))
- *lib::track*: Move to module directory ([#749](https://github.com/tramhao/termusic/pull/749))
- *lib::track::full_tack*: Remove unused "new" functions ([#824](https://github.com/tramhao/termusic/pull/824))
- *lib::track::full_track*: Clarify "get_lyrics" types ([#761](https://github.com/tramhao/termusic/pull/761))
- *lib::track::full_track*: Use TrackId checks ([#824](https://github.com/tramhao/termusic/pull/824))
- *lib::track::track_id*: Move checks to separate function ([#824](https://github.com/tramhao/termusic/pull/824))
- *playback*: Move "RunInfo" to own module ([#790](https://github.com/tramhao/termusic/pull/790))
- *playback*: Move "PlayerCmd" to own module ([#790](https://github.com/tramhao/termusic/pull/790))
- *playback*: Move "PlayerTrait" to own module ([#790](https://github.com/tramhao/termusic/pull/790))
- *playback*: Move "current_track" tracking out of "Playlist" ([#711](https://github.com/tramhao/termusic/pull/711))
- *playback*: Move "RunningStatus" out of "Playlist" ([#711](https://github.com/tramhao/termusic/pull/711))
- *playback / server*: Move database creation to main instead of GeneralPlayer ([#830](https://github.com/tramhao/termusic/pull/830))
- *playback::GeneralPlayer*: Remove need for "current_track_updated" tracking ([#711](https://github.com/tramhao/termusic/pull/711))
- *playback::GeneralPlayer*: Dont impl "PlayerTrait" ([#790](https://github.com/tramhao/termusic/pull/790))
- *playback::PlayerCmd*: Remove unused variant "GetProgress" ([#711](https://github.com/tramhao/termusic/pull/711))
- *playback::PlayerTrait*: Inline fn "add_volume" and "add_speed" ([#790](https://github.com/tramhao/termusic/pull/790))
- *playback::PlayerTrait*: Inline fn "position" ([#790](https://github.com/tramhao/termusic/pull/790))
- *playback::PlayerTrait*: Remove "async-trait" ([#790](https://github.com/tramhao/termusic/pull/790))
- *playback::player_cmd*: Remove "ReloadTracks" command ([#790](https://github.com/tramhao/termusic/pull/790))
- *playback::playlist*: Rename "find_index_from_file" to "find_index_for_track" ([#824](https://github.com/tramhao/termusic/pull/824))
- *playback::playlist*: Remove unused "remove" function ([#824](https://github.com/tramhao/termusic/pull/824))
- *playback::playlist*: Remove unused "load_from_grpc" function ([#824](https://github.com/tramhao/termusic/pull/824))
- *playback::playlist*: Remove unused "add_track" function ([#824](https://github.com/tramhao/termusic/pull/824))
- *playback::playlist*: Remove unused "add_playlist" function ([#824](https://github.com/tramhao/termusic/pull/824))
- *playback::playlist*: Remove unused "add_episode" function ([#824](https://github.com/tramhao/termusic/pull/824))
- *playback::playlist*: Move save to file & load from file to own module ([#749](https://github.com/tramhao/termusic/pull/749))
- *playback::playlist*: Move sorting to own module ([#749](https://github.com/tramhao/termusic/pull/749))
- *playback::playlist*: Move to module directory ([#749](https://github.com/tramhao/termusic/pull/749))
- *playback::playlist*: Remove unused "swap_(up|down)" functions ([#711](https://github.com/tramhao/termusic/pull/711))
- *playback::playlist*: Use more understandable functions ([#711](https://github.com/tramhao/termusic/pull/711))
- *playback::playlist::save_load::load*: Dont fetch all episodes of all podcasts ([#817](https://github.com/tramhao/termusic/pull/817))
- *playback::playlist::sort_by_mode*: Reduce need for title cloning ([#746](https://github.com/tramhao/termusic/pull/746))
- *playback::playlist::sort_by_mode*: Reduce cloning of each value ([#746](https://github.com/tramhao/termusic/pull/746))
- *playback::playlist::sort_scored*: Reduce code duplication ([#746](https://github.com/tramhao/termusic/pull/746))
- *playback::rusty*: Replace async-ring with external crate ([#800](https://github.com/tramhao/termusic/pull/800))
- *playback::rusty*: Abstract away the audio buffer ([#697](https://github.com/tramhao/termusic/pull/697))
- *playback::rusty::async_ring*: Change "Result<T, ()>" to "Option<T>" ([#759](https://github.com/tramhao/termusic/pull/759))
- *playback::rusty::source*: Move soundtouch to be a single file ([#794](https://github.com/tramhao/termusic/pull/794))
- *playback::track_cache*: Remove pinned tracks ([#824](https://github.com/tramhao/termusic/pull/824))
- *playback::track_cache*: Change "pinned" to be a simple HashMap ([#824](https://github.com/tramhao/termusic/pull/824))
- *server*: Create podcast database once ([#824](https://github.com/tramhao/termusic/pull/824))
- *server*: Remove immediate progress setting for "PlayerStats" after seek ([#711](https://github.com/tramhao/termusic/pull/711))
- *server*: Remove need to store gapless in "PlayerStats" ([#711](https://github.com/tramhao/termusic/pull/711))
- *server*: Remove need to store speed in "PlayerStats" ([#711](https://github.com/tramhao/termusic/pull/711))
- *server*: Remove need to store volume in "PlayerStats" ([#711](https://github.com/tramhao/termusic/pull/711))
- *server::services*: Dont clone commands, as they are included in the error ([#801](https://github.com/tramhao/termusic/pull/801))
- *server::services::library*: Remove unused "command" fn ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui*: Move "TuiCmdSender" to the actor itself ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui*: Move the stderr logging disable to be later ([#780](https://github.com/tramhao/termusic/pull/780))
- *tui*: Change actual playlist to be shared ([#745](https://github.com/tramhao/termusic/pull/745))
- *tui*: Move playlist component to folder ([#745](https://github.com/tramhao/termusic/pull/745))
- *tui*: Remove vendoring of "ProgressBar" ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::clients*: Change all Consumers to be clone-able ([#836](https://github.com/tramhao/termusic/pull/836))
- *tui::main*: Use endpoints instead of creating a service directly ([#773](https://github.com/tramhao/termusic/pull/773))
- *tui::ui*: Remove unnecessary intermediate function ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components*: Move search related things to search module ([#783](https://github.com/tramhao/termusic/pull/783))
- *tui::ui::components*: Change some simple umount to be ignored ([#771](https://github.com/tramhao/termusic/pull/771))
- *tui::ui::components*: Change all umount operations to not have a "mounted" check ([#771](https://github.com/tramhao/termusic/pull/771))
- *tui::ui::components*: Change to have a consistent umount return signature ([#771](https://github.com/tramhao/termusic/pull/771))
- *tui::ui::components*: Move remainder stray "umount" / "mount" operations to their components ([#771](https://github.com/tramhao/termusic/pull/771))
- *tui::ui::components*: Change remainder "assert!" mount / remount / umount into results ([#771](https://github.com/tramhao/termusic/pull/771))
- *tui::ui::components*: Use the subscription api for ReloadTheme propagation ([#770](https://github.com/tramhao/termusic/pull/770))
- *tui::ui::components*: Remove vendoing of "Input" properly ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components::config_editor::color*: Change a "todo!" into a "unimplemented!" ([#783](https://github.com/tramhao/termusic/pull/783))
- *tui::ui::components::config_editor::key_combo*: Make use of CommonProps ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components::config_editor::view*: Reduce duplication for the "general" view ([#737](https://github.com/tramhao/termusic/pull/737))
- *tui::ui::components::database*: Remove unncessary vector creating and extends ([#817](https://github.com/tramhao/termusic/pull/817))
- *tui::ui::components::database*: Change all search criteria functions to use a similar style ([#817](https://github.com/tramhao/termusic/pull/817))
- *tui::ui::components::database::database_get_tracks_by_criteria*: Split into multiple functions ([#817](https://github.com/tramhao/termusic/pull/817))
- *tui::ui::components::labels*: Make use of manual spinner stepping ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::components::lyric*: Reduce need of a variable ([#783](https://github.com/tramhao/termusic/pull/783))
- *tui::ui::components::playlist*: Remove old Table code ([#745](https://github.com/tramhao/termusic/pull/745))
- *tui::ui::components::playlist*: Change impl to be 2 traits for acquire and work ([#745](https://github.com/tramhao/termusic/pull/745))
- *tui::ui::components::podcast*: Move mounting logic to be within the same file ([#770](https://github.com/tramhao/termusic/pull/770))
- *tui::ui::components::popups*: Cleanup exports ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::components::popups::general_search*: Reduce "Matchable" impls ([#784](https://github.com/tramhao/termusic/pull/784))
- *tui::ui::components::tag_editor::te_counter_delete_lyric*: Make use of CommonProps ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::model*: Remove Database from being connected ([#830](https://github.com/tramhao/termusic/pull/830))
- *tui::ui::model::check_enough_cached*: Reduce complexity ([#824](https://github.com/tramhao/termusic/pull/824))
- *tui::ui::model::ports::stream_events*: Make use of port errors ([#704](https://github.com/tramhao/termusic/pull/704))
- *tui::ui::model::tmp_trackloader*: Change "PinnedVec" to be "HashSet" ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::model::tmp_trackloader*: Add temporary module ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::model::update*: Pass messages by value where better ([#784](https://github.com/tramhao/termusic/pull/784))
- *tui::ui::msg::Msg*: Remove "Eq" requirement and impl ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::msg::NotificationMsg*: Use Arc<str> over String ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::msg::NotificationMsg*: Use Arc<str> over String ([#784](https://github.com/tramhao/termusic/pull/784))
- *tui::ui::run*: Print a message on abnormal message counts ([#835](https://github.com/tramhao/termusic/pull/835))
- *tui::ui::server_req_actor*: Attach a Cancel token for Duration requests ([#836](https://github.com/tramhao/termusic/pull/836))
- *tui::ui::server_req_actor*: Move durations fetching to separate function ([#836](https://github.com/tramhao/termusic/pull/836))
- *tui::ui::server_req_actor*: Batch together many single track loads ([#835](https://github.com/tramhao/termusic/pull/835))
- *tui::ui::track_cache*: Track in-flight requests ([#835](https://github.com/tramhao/termusic/pull/835))
- *tui::ui::track_cache*: Change "pinned" to be a HashMap ([#824](https://github.com/tramhao/termusic/pull/824))
- *tui::ui::track_cache*: Change "insert*" functions to return the track value ([#785](https://github.com/tramhao/termusic/pull/785))
- *tui::ui::track_cache*: Add public MIN_CACHE_SIZE const and capacity function ([#785](https://github.com/tramhao/termusic/pull/785))

### Testing

- *lib*: Share temporary-directory helper ([#803](https://github.com/tramhao/termusic/pull/803))
- *playback::playlist::save_load*: Add tests ([#749](https://github.com/tramhao/termusic/pull/749))
- *tui::ui::components::playlist::playlist_mock*: Add very basic test ([#745](https://github.com/tramhao/termusic/pull/745))

### Documentation

- *README*: Note that libopus is not required on windows ([#838](https://github.com/tramhao/termusic/pull/838))

### Other (unconventional)

- Fix clippy::manual_filter lint in tui/build.rs and server/build.rs ([#741](https://github.com/tramhao/termusic/pull/741))
- Add CLI media control commands (next, toggle-pause, volume, etc.) ([#733](https://github.com/tramhao/termusic/pull/733))
- Implement dir entries filter by the audio mime type #727 ([#730](https://github.com/tramhao/termusic/pull/730))

### Commit Statistics

- 300 commit(s) contributed to the release.
- 0 day(s) passed between the first and last commit.
- 20811 day(s) passed between releases.

## [v0.13.2]
- Released on: May 6, 2026.
- Change: updated MSRV to 1.88.
- Change: enable feature `rusty-soundtouch` for linux, macos & windows CI builds
- Change: enable feature `rusty-simd` on macos CI builds
- Change: provide arm64 binaries for macos
- Change: add `cargo-binstall` metadata to tui and server crates for pre-built binary installs.
- Fix: change default port to `5101` to be below 49k
- Fix server cannot be closed properly under windows, configuration are not saved.
- Fix(tui): fix that "native" and "termusic default" theme also get auto-selected in config editor, if active.
- Fix(tui): fix a bunch of places where colors were not applied at all or not correctly applied.
- Fix(tui): fix help popup not having "fast navigation" (like PageUp / PageDown, Home / End).
- Fix(tui): change to use `icy_sixel`, removing the need for `libsixel`.
- Fix(tui): fix `alphanumeric-sort` not building due to yanked versions.
- Fix(tui): change search popup load keys to use `library_keys.load_track` instead of `navigation_keys.right`.
- Fix(tui): fix yt-dlp download error caused by orx treeview.
- Fix(tui): fix netease lyric download error.
- Fix(tui): fix migu search/lyric download error.
- Fix(tui): in tag editor, dont save the track on lyric delete (now only on "Save" action is the change actually persistet).
- Fix(tui): on tag editor close, force reload of lyrics if the current track was modified.
- Fix(server): on rusty backend with `soundtouch`, fix a issue causing seemingly long delay between tempo changes.
- Fix(server): on rusty backend with `soundtouch`, fix not being able to build on "eager" linkers (ex windows-msvc and windows-gnu)
- Feat: add ability to control startup playing state behavior.
- Feat: add playlist loop mode to only play the playlist once, then stop.
- Feat(tui): change default theme to be "Native".
- Feat(tui): update to tuirealm 4.x. This fixes a bunch of extra styling issues.
- Feat(server): change volume scaling from linear to cubic for better perceptual volume consistency.

## [v0.13.1]
- Yanked due to mistake during publish.

## [v0.13.0]
- Yanked due to mistake during publish.

## [V0.12.1]
- Released on: December 11, 2025.
- Change: change default log level to `info` (from `warn`).
- Change: log the termusic version used.
- Change(tui): on windows, properly spawn the server as a detached process.
- Feat(tui): allow disabling individual cover-art protocols, even if compiled-in.
- Fix: populate media title changes (like radio stream titles) to the TUI again.
- Fix(tui): update status bar (status, volume, speed, gapless) on [volume, speed, gapless] changes, not just status changes.
- Fix(tui): properly set lyric content on reload (like exiting the config editor).
- Fix(tui): populate "Stopped" state to everything instead of showing stale data.
- Fix(tui): change how progress time is displayed to now be `--:--` if unavailable / stopped, and dont show total duration if unavailable.
- Fix(tui): dont show error popup if `cover-ueberzug` is compiled-in but `ueberzug` command is not available.
- Fix(tui): change the progressbar to use less-than-full blocks for smoother display.
- Fix(tui): change Database `Playlist` search to work on all music roots, instead of current library root.
- Fix(tui): change tokio runtime shutdown to have a timeout. This fixes infinitely stuck process on windows.
- Fix(tui): correctly kill the server on windows systems if config option `behavior.quit_server_on_exit` is enabled.
- Fix(tui): in Music Library, when pressing `RIGHT` on a non-loaded directory, will now load the directory (without having to step-into it).
  - Note that non-loaded and empty directories currently do not draw differently than files.
- Fix(server): on rusty backend, update symphonia to fix various issues.
- Fix(server): on rusty backend, update `rusty-libopus` to dynamic link without custom environment variable.
- Fix(server): dont panic if backend in config is unavailable when overridden by cli argument.
- Fix(server): if volume changed via MPRIS, populate the new volume back to mpris.
- Fix(server): round MPRIS volume change to nearest integer (so that `0.4999` does not become `4` but `5`).

## [V0.12.0]
- Released on: October 10, 2025.
- Change: updated MSRV to 1.85.
- Change: updated to `2024` edition.
- Change(tui): increase connection timeout from 5s to 30s, but print a message on original time.
- Change(tui): change config editor's theme preview elements to be in a dynamic grid.
- Change(tui): convert event-loop to be practically fully event-driven. (less cpu cycles wasted)
- Feat(tui): make the Config editor dynamically size elements.
- Feat(tui): make the Config editor (at least rudementally) scrollable.
- Feat(tui): collect spawned server logs until connected for better error, in case server exits before being connected.
- Feat(tui): add config editor fields for `com.address`, `com.protocol`, `com.socket_path`, `player.backend`
- Feat(server): add extra config section for metadata scanning and parsing.
- Feat(server): on rusty backend, allow configuring output sample rate, now defaulting to 48_000Hz (instead of rodio default 44_100Hz).
- Feat(server): on rusty backend, allow usage of `libopus` for `opus` files, if feature `rusty-libopus` is enabled. (requires `libopus` dependency)
- Feat(server): on mpv backend, add option to configure `audio-device` property.
- Feat: re-implement the Track database to allow for more search options. (Note that the old database is NOT automatically deleted)
- Fix(tui): allow usage of key `Home`/`Pos1` in search lists.
- Fix(tui): allow usage of key `Home`/`Pos1` and `End` in youtube search list.
- Fix(tui): faster music library node open/close (right/left).
- Fix(tui): when in podcast layout, always show the currently selected episode's description (instead of only when moving to it).
- Fix(tui): properly reset lyric text once leaving podcast layout.
- Fix(tui): always properly show Progress component's title (Status, Volume, Speed, etc).
- Fix(tui): reword some config editor field titles.
- Fix(server): when adding multiple tracks to the playlist, dont exit on first error and add remaining possible tracks.
- Fix(server): on linux+mpris, set volume on start instead of only on change.
- Fix(server): on rusty backend, behave correctly when a next/previous occurs while a source is pre-fetched.
- Fix(server): on rusty backend, handle the case of symphonia having a initial 0-length buffer.
- Fix(server): on mpv backend and linux compile, dont force `ao` to be `pulse`.
- Fix: due to the Track database re-implementation, a bug where the database could grow with duplicated paths is fixed.
- Fix: correctly find images in track's parent directory, if available.

## [V0.11.0]
- Released on: July 1, 2025.
- Change: updated MSRV to 1.82.
- Change: support Unix Domain Sockets in addition to HTTP transport. (Note that UDS is only available for `unix` targets)
- Change: change default transport protocol to be UDS on `unix` systems.
- Change: the internal `Track` structure has been rewritten, reducing RAM usage when having many tracks in the playlist. (by not having all pictures in the playlist loaded all the time)
- Change(tui): rename cli option `--disable-cover`  to `--hide-cover`.
- Change(tui): dont depend on `termusicplayback` anymore.
- Feat: allow setting the backend in the `server.toml` config.
- Feat(tui): add new cli option `--disable-cover` which actually disables all cover probing and behaves as if no cover features are enabled.
- Feat(tui): add native theme support. Useful for example for `pywal`.
- Feat(tui): allow using "add single / add all" keys on Database `Result` view.
- Feat(tui): add option to add extra arguments to the yt-dl command.
- Feat(server): for rusty backend, add feature `rusty-simd` to enable SIMD instructions for decoding.
- Feat(server): on rusty backend, do async decoding instead of JIT decoding for music and podcast files. (fixes #191)
- Feat(server): on rusty backend, allow choosing which speed modifier to use in the config.
- Feat(server): on rusty backend, allow configuring file buffer size.
- Feat(server): on rusty backend, allow configuring decoded(ring) buffer size.
- Fix(tui): set `ueberzug` command to `--silent`.
- Fix(tui): force viuer to use the terminal image protocol that was probed at the beginning.
- Fix(tui): add CTRL+C handler for when TUI key-reading is not active yet or not active anymore.
- Fix(tui): on track change, dont select "current track" playlist item if the old "current track" was not selected.
- Fix(tui): re-select the (approximately) same playlist item after a shuffle.
- Fix(tui): escape key will now no longer also act as a quit key.
- Fix(tui): changed the music library tree loading to be async.
- Fix(tui): in the music library tree, when stepping out now the correct node if focused instead of the root node.
- Fix(tui): limit Database `DataBase`(criteria) widget to size of elements it contains, now it won't grow beyond that and leave unused space.
- Fix(server): with `rusty-soundtouch` on `rusty` backend, dont take initial samples until necessary.
- Fix(server): on rusty backend, always decode and use `f32` samples. (instead of `i16`)
- Fix(server): on rusty backend, update `soundtouch` version to fix build issues on latest arch & gcc 15.
- Fix(server): on mpv backend, fix possible race condition that could cause a panic by having `time-pos` event before `duration` event.
- Fix(server): periodically save the playlist to disk, if modified. (Instead of only on exit)
- Fix(server): on mpv backend, when seeking while paused, it now stays paused.
- Fix(server): on mpv backend, skip to next track on error (Like "File Not Found").
- Fix(server): on gst backend, skip to next track if the current one has a error (Like "File Not Found"). Note that this has a limitation about not working with enqueuement.
- Fix(server): on rusty backend, skip to next track on error (Like "File Not Found" or "Unknown Codec").
- Fix: dont consider non-path Urls (podcasts, radio) for removal after a delete.
- Fix: allow `--log-file` arguments that dont have a directory component without error.

## [V0.10.0]
- Released on: March 8, 2025.
- Change: move the "no backend selected" compile error to the "-server" package instead of "-playback" (no need to specify a feature when compiling "termusic"(tui) now)
- Change: enable `lto` (Link Time Optimizations) for the `release` profile.
- Change: updated MSRV to 1.79.
- Change: update some dependencies.
- Change: remove unused dependencies from all packages.
- Change: move many playlist operations to be executed by the server and listend to by clients. (see #152)
- Change(server): on rusty backend, use upstream rodio again.
- Feat: more immediate event changes (Example: updated via mpris)
- Feat(server): on rusty backend, enable `aiff` codec support.
- Feat(tui): show default theme as a preview option.
- Fix: change default config ip address to `::1` instead of `::` (any old values on windows will need to be changed manually)
- Fix: check for other tag types instead of just the primary tag type (for example a wav file with riff metadata instead of id3v2 would not get metadata)
- Fix: report errors reading metadata to the log
- Fix: correctly write LRC milliseconds.
- Fix: change Lyric::adjust_offset to not work invertedly for below 10 seconds anymore.
- Fix: fix accidental inversion of `is_absolute` for path playlist values causing items to not have the correct path.
- Fix: create and save config if it does not exist, without needing a successful connect first.
- Fix: in `rusty` backend, correctly track the time before speed change.
- Fix(tui): base "no lyrics available" message on the same value as actual parsed lyrics.
- Fix(tui): not being able to parse themes that use `0x` as the prefix.
- Fix(tui): change that the default Theme is not using bad colors.
- Fix(tui): change that the default `add_random_(song|album)` keys were inverted.
- Fix(tui): change Theme preview to not reset to index 0 each preview.
- Fix(tui): not having the current theme selected when entering Theme preview tab.
- Fix(tui): actually report any errors when adding to the playlist. (Like "invalid file type")
- Fix(tui): sort Music-Library content Alphanumerically.
- Fix(tui): consistent numbering of results in a search popup.
- Fix(tui): let `ueberzug` command inherit `stdout` to display chafa.
- Fix(tui): in Tag-Editor, show index of lyric frame and either description or as fallback the set language. (no more empty "Select Lyric" texts)
- Fix(tui): in Tag-Editor, properly reflect selected index in the "Delete" Lyric option. (no more 0/99 if empty; no more always maxed)
- Fix(tui): in Tag-Editor, fix messed-up lyric text display if the text contains `\r`(carriage returns).
- Fix(tui): in Tag-Editor, change "Search" to not be blocking anymore and give feedback that something is happening.

## [V0.9.1]
- Released on: August 21, 2024.
- Change: enable `log-to-file` by default.
- Change: updated MSRV to 1.77.
- Change: on backend rusty when using `rusty-soundtouch`(default feature), require `clang` and `soundtouch` as system-dependencies.
- Change: update some dependencies.
- Change: use more specific versions instead of just the major version (lib.rs suggestion).
- Change: remove unused dependencies from all packages.
- Change: add config options to customize Important Popup colors (`style_color_symbol.important_popup_*`).
- Change: add config options to customize fallback colors (`style_color_symbol.fallback_*`).
- Change(tui): move version display to be the last instead of first element in the bottom-bar.
- Change(tui): rename previous feature `cover` to `cover-ueberzug`
- Feat: Add `TM_LOGTOFILE` and `TMS_LOGTOFILE` to control `--log-to-file` for tui and server respectively.
- Feat: Add new V2 Config Layout, old v1 config is automatically migrated to v2.
- Feat(tui): allow Sixel to be used for covers.
- Feat(tui): allow all cover providers to not be compiled in.
- Feat(tui): allow disabling the coverart display in config (previously the only options were to not compile it in or disable via cli).
- Fix: update the build scripts to check that the repository is actually the `termusic` repository before using the git version.
- Fix: allow backends to be compiled in for `termusic-playback` but not in `termusic-server`.
- Fix: on backend mpv, clear media-title on EndOfFile.
- Fix: consistent media-title(/radio-title) handling across all backends.
- Fix: use async-reqwest in all places (instead of `reqwest::blocking`, fixes debug builds in some areas).
- Fix: colors from the config & yaml theme are now parsed at time of load, instead of on-demand.
- Fix(tui): ensure the Quit-Popup always has top-most focus.
- Fix(tui): also close a Error-Popup with global-quit(default `q`) key.
- Fix(tui): use a common code-path for all `No/Yes`-Popups.
- Fix(tui): change Popup titles to have consistent spacing on both sides.
- Fix(server): on gstreamer backend, try to correctly apply the speed on track start.
- Fix(server): on rusty backend, reset the decoder after a seek when codec is `mp3` (fixes audible noise while seeking for this codec).
- Fix(server): on rusty backend, more accureately seek to requested position.
- Fix(server): update Media-Controls volume on volume change instead of on tick.
- Fix(server): update Media-Controls with *new* progress instead of last-tick progress.
- Fix(server): dont start Media-Controls if not requested (like disabled via config).
- Fix(server): dont start Discord IPC if not requested (like disabled via config).
- Fix(server): allow podcast feed import/export, and not just say so in the help.
- Refactor: a lot less cloning and conversions where not necessary.
- Refactor(server): on backend rusty, clean-up decoding & seeking.

## [v0.9.0]
- Released on: March 24, 2024.
- Big thanks to the contribution of hasezoey. A lot of improvements and refactors in this release. Especially now you can change backends without recompile.
- Change: updated MSRV to 1.74.
- Change: better Error messages if the server binary cannot be started.
- Change: small optimizations.
- Change: change almost all `eprintln` to be `log::error`.
- Change: change almost all `println` to be appropriate log levels.
- Feat: change logger to be `flexi_logger`, including logging to file.
- Feat: add cli arguments to the server binary.
- Feat: add a lot more metadata to media controls, like cover art, duration, seek, volume(RW), quit.
- Feat: support `mkv` & `webm` in backend `rusty` (no metadata, support depends on codec).
- Feat: in backend `rusty`, buffer files in 4Mb chunks.
- Feat: better version via `--version`.
- Feat: allow specifying which interface (ip) to run on.
- Feat(server): allow compiling multiple backends via features and select at binary start (via `--backend` or `TMS_BACKEND`).
- Feat(server): for backend `mpv`, switch to use `libmpv-sirno` and use mpv API 2.0.
- Feat(server): for backend `mpv` and `gstreamer`, speed change without changing pitch is great for podcasts.
- Feat(tui): add a "currently playing" symbol to active track in playlist.
- Feat(tui): add search function for Podcast Episodes.
- Feat(tui): allow confirming quit-confirm choices with `Y` or `N`.
- Feat(tui): allow confirming config save confirm choices with `Y` or `N`.
- Fix: try to find the server binary adjacent to the TUI binary.
- Fix: change many panics to be results instead.
- Fix: dont panic if "music_dir" value is empty when entering config editor, fixes #161.
- Fix: log *something* if a file is not going to be added to the playlist.
- Fix: in backend `rusty`, skip all tracks (and packets) that are not the selected track in backend in decode.
- Fix: in backend `rusty`, correctly select a audio track (instead of symphonia's default which might be something else).
- Fix: in backend `rusty`, when using radio, always use overwrite the last radio title instead of appending.
- Fix: in backend `rusty`, when using radio, parse until `';` instead of just `'`, now things like `Don't` actually work correctly.
- Fix: in backend `rusty`, when using radio, dont infinitely save the stream.
- Fix: in backend `rusty`, when using radio, now only use 1 stream to get audio *and* metadata (instead of 2).
- Fix: in backend `gst`, fix gapless track change not being tracked correctly, fixes #192.
- Fix(tui): add panic hook to reset screen before printing backtrace.
- Fix(tui): dont extra clear screen on quit.
- Fix(tui): reset screen if a Error(Result) happens and exit properly.
- Fix(tui): wait until tonic is connected instead of static sleeps.
- Fix(tui): only display `ueberzug` "Not found" errors once.
- Fix(tui): blanket disable `ueberzug` for windows.
- Fix(tui): in `Database -> Tracks` view, display track title instead of filename.
- Fix(server): log port used.
- Fix(server): log on quit.
- Fix(server): properly exit on player thread crash (instead of being pseudo-zombie).
- Fix(server): potentially fix media display in windows.
- Fix(server): in backend `rusty`, fix radio not starting if `gapless` is enabled and the track changes to be radio (from something else).
- Fix(server): in backend `rusty`, fix radio streams not being stopped once they have been skipped.
- Fix(build): install to `$CARGO_HOME/bin` instead of always into a static path.
- a **bunch** of internal refactors.

## [v0.8.0]
- Released on: March 23, 2024
- Yanked as it had been a broken release, see [v0.9.0](#v090) instead.

## [v0.7.11]
- Released on: July 11, 2023.
- For packagers: This version add a binary termusic-server and remove some features flags, please kindly check Makefile for changes and update packaging script accordingly. Thanks so much.
- New: split the function of app to termusic-server and termusic. termusic-server can be run separately with `RUST_LOG=trace termusic-server` to debug.
- New: remove feature flag mpris and use a configuration option use_mpris(default is true) to control the function.
- New: remove feature flag discord and use a configuration option use_discord(default is true) to control the function.
- Change: loop mode change to single/playlist/random. Remove the option to add tracks in the front of playlist.
- New: termusic-server and termusic communicate through rpc, and the default port is `50101`. Can be configured as other values.
- New: can load .m3u file with live audio stream.

## [v0.7.10]
- Released on: April 09, 2023.
- Fix: don't panic if XDG_MUSIC_DIR is not set.

## [v0.7.9]
- Released on: February 16, 2023.
- Fix: don't panic if XDG_MUSIC_DIR is not set.
- Fix: bump lofty to v0.11 and solve build error caused by lofty v0.10 not found.
- Fix: don't create music dir.

## [v0.7.8]
- Released on: January 14, 2023.
- New: Podcast player. Import / Export opml file. Add feed. Sync feed. Download episode. Mark as played. For details, please check out the help dialogue.
- New: Seek step can be adjusted. Default is auto, means for audio longer than 10 mins, seek step is 30 seconds. Otherwise it's 5 seconds.
- New: Handle position, size and hide album photo with several new hotkeys.

## [v0.7.7]
- Released on: December 26, 2022.
- New: Save playlist by Ctrl+s.
- New: Change the random select album function to selecting an album with no less than 5 tracks. This quantity can be configured in config editor.
- New: Change configuration file management to figment. User defined values will not be overwritten during upgrades.
- Fix: Open root when start app. Change command line parser from lexopt to clap, to get a colorful help.

## [v0.7.6]
- Released on: December 20, 2022.
- New: Remember playing position. It's useful for long tracks especially audio books. It can be configured from
       config editor or config file. There are 3 values for this config. Yes means always remember. No means never.
       Default value is auto. This means for tracks longer than 10 minutes, it'll remember playing position.

## [v0.7.5]
- Released on: October 26, 2022.
- Fix: Change album cover tmp file to ~/.cache/termusic/termusic_cover.jpg and fall back to $TMP/termusic/termusic_cover.jpg .

## [v0.7.4]
- Released on: October 12, 2022.
- Fix: Build error under MacOS and probably Windows as well.
- Fix: MSRV changed to rust v1.61.0 because a dependent package quick-xml upgraded and refuse to build below this version.

## [v0.7.3]
- Released on: August 18, 2022.
- Fix: Windows compile warnings.
- Fix: Clippy warning for rust v1.63.0.
- Fix: Compile error for lofty 0.8.
- Fix: tag editor delete error.

## [v0.7.2]
- Released on: August 06, 2022.
- New: Add album and genre in tag editor.
- Fix: Running sync database in background, to speed up start of program.
- Fix: Import cpal to suppress warning from alsa.

## [v0.7.1]
- Released on: July 28th, 2022.
- Fix: `invalid main_data offset` error from symphonia 0.5.1.
- Fix: invalid color for key config.
- Fix: losing focus when popup mounted.
- Fix: improve database sync speed.
- Fix: don't output alsa buffer underrun warning.

## [v0.7.0]
- Released on: July 24th, 2022.
- New: support configure function keys like F1 or f1 in config editor.
- New: add command line option `-c` to disable cover art, and `-d` to disable discord rpc.
- New: add command line option `-m` to set max_depth of folder. Default to 4.
- New: configure multiple root directory separated by `;` in config editor, and `o` hotkey to switch among them.
- New: `a` hotkey to add root, `A` to remove root.
- Fix: improve sync database to speed up loading.
- Fix: improve discord rpc to speed up loading.
- Fix: avoid none error when searching youtube, by fixing invidious error return when pressing next page.

## [v0.6.19]
- Released on: July 15th, 2022.
- New: replace color editor and key editor with new config editor.
- New: duplicate keys will not be saved.

## [v0.6.18]
- Released on: July 8th, 2022.
- New: Add lqueue and tqueue function similar to cmus.
- New: include theme files in binary because I saw they are not included in the aur package.
- New: Fetch invidious instance from website, so that they'll not expire and search youtube will always works.
- Fix: When playing mp3 encoded by iTunes under gapless mode, symphonia backend will panic.

## [v0.6.17]
- Released on: July 6th, 2022.
- New: Search for database. Triggered by `/` key when focusing database.
- New: Gapless playback for symphonia/mpv/gstreamer backend. Toggle by `Ctrl+g` and enabled by default.
- Fix: Youtube download mirrors are all broken. Replace them with new mirrors.
- Fix: After download from youtube, the prompt message will not disappear if error happens.

## [v0.6.16]
- Released on: May 21, 2022.
- New: support loading of m3u,m3u8,xspf,pls,asx playlists. Only local url supported.
- New: sqlite3 integration. Filter database by different criteria. Triggered by `2` key.

## [v0.6.15]
- Released on: May 9th, 2022.
- Fix: ignore hidden folder and files in music library.
- Fix: n key to stop playing when playlist is empty.
- Add: ctrl+j and ctrl+k to move playlist item down and up.
- Fix: ogg file duration is 0 with symphonia backend.
- Fix: seeking during pause with symphonia backend.

## [v0.6.14]
- Released on: April 29th, 2022.
- New: adjust playback speed by key 'ctrl + f' and 'ctrl + b'.
- New: discord rpc support. Can display the info of current playing song in your discord profile. Under feature gate `discord`. application id: 968407067889131520.
- Fix: cannot play when volume is 0. issue #63.

## [v0.6.13]
- Released on: April 19th, 2022.
- Max depth level of library changed from 3 to 4.
- Library behavior: left key will go to upper dir if a file is selected.

## [v0.6.12]
- Released on: March 31st, 2022.
- Add album photo function. It'll show the jpg or png file under the same folder of the playing track, if the track doesn't have embedded photo.
- Fix pause bug.
- Fix error embedding lrc after downloading from youtube.
- Filter unsupported file extension when adding to playlist(based on backend).

## [v0.6.11]
- Released on: March 8th, 2022.
- Fix ueberzug vertical position.
- Fix gstreamer compilation error with gstreamer version 0.18.

## [v0.6.10]
- Released on: Feb 10th, 2022.
- Make yt-dlp as default download program for youtube thus remove feature yt-dlp.
- Fix issue #39, repeating one song occasionally hangs.

## [v0.6.9]
- Released on: Jan 28th, 2022.
- Fix: panic when progress is bigger than 1.0.

## [v0.6.8]
- Released on: Jan 28th, 2022.
- Fix: progress display is wrong for symphonia backend(default). It should be 100 times bigger.

## [v0.6.7]
- Released on: Jan 24th, 2022.
- New: rust decoding backend! Previously supported backend changed to feature gate `gst` and `mpv`.
- Fix: issue #37. Add a new configuration option: playlist_display_symbol. Default is true.
- Remove dependency: humantime. Format the display of duration by self.
- Fix: issue #38. Small dialogues are cut off when window is too small.

## [v0.6.6]
- Released on: Jan 17th, 2022.
- New: add all key configuration for global, library and playlist(huge work).
- Minor Fix: Don't close search dialogue after add to playlist.
- New: new player backend mpv. If you prefer mpv, you can build with feature gate mpv. My testing result: gstreamer doesn't work for ape file, mpv works for everything but flac may seem buggy.

## [v0.6.5]
- Released on: Jan 3rd, 2022 .
- New: key configuration. To configure a value, please note the modifier bits value: `Shift=1`,`Ctrl=2`,`Alt=4`. You can combine them for example 6 is `Ctrl+Alt`. and 7 is `Ctrl+Alt+Shift`. Please note, whenever shift is configured, the args for char letter should be capital at the same time, for example `Q`.
- New: option to disable confirmation message box for quitting.
- New: aiff metadata supported by `lofty-rs`.
- New: shift_tab works in tag editor and color editor to switch focus.
- Fix: configuration for album photo position and size. Please note, default align for photo is BottomRight, means the x and y specifies bottom right corner of the photo. Supported align: BottomRight,BottomLeft,TopRight,TopLeft. Also, width should be between 1-100 because it's a relative number compared to terminal size. We don't specify height and it's calculated from width and the photo ratio is kept. Meanwhile, when x,y lead to display outside of terminal, app will correct it and try to draw on the terminal.
- Fix: wrong mime-type for embedded album photo.

## [v0.6.4]
- Released on: Dec 24, 2021.
- New feature: using [yt-dlp](https://github.com/yt-dlp/yt-dlp/) for downloading because youtube-dl is slower caused by throttle problem. For details please check [this reddit thread](https://www.reddit.com/r/youtubedl/comments/qfbyal/read_slow_youtube_downloads/). To use it, it's under feature gate yt-dlp. `make full` will enable all features including this one.
- New: opus format support. Metadata is supported by `lofty-rs`.
- New: configuration for album photo size and position.
- Fix: youtube search next page doesn't work.
- Fix: color editor playlist highlight symbol doesn't work.
- Fix: focus issue after exit tag editor.
- Fix: focus issue after download.
- Fix: command line open music dir not working.

## [v0.6.3]
- Released on: Dec 19, 2021.
- New: color theme support. Shift+C to open color editor. You can change the whole theme, or edit the specific color. The themes are from alacritty-themes, and are located in `~/.config/termusic/themes/` folder. If you open color editor, and found no themes, please copy them manually.

## [v0.6.2]
- Released on: Dec 12, 2021.
- change icons on playlist title.
- New: search works in playlist also.

## [v0.6.1]
- Release on: Dec 3, 2021.
- fix: bug when using kitty, and there is a 1/5 chances that will lead to freeze when start the app.
- fix: when start the app, the first song in playlist will be skipped.

## [v0.6.0]
- Released on: Dec 1, 2021.
- Update to tui-realm 1.0. Please note, as it's basically a rewrite, small bugs are inevitable. Please report it in issues and I'll respond very fast.
- Hotkey to quit changed from `Q` to `q`, as now there will show a popup confirmation so it's unlikely to quit accidentally.
- Can add a song to the beginning of playlist or the end. Switch by `a`. Note: I add this to configuration file, and it'll reset your configuration file to default values. Please backup if you need. Basically it's not necessary as all options can be set from inside termusic.

## [v0.5.0]
- Released on: Oct 15, 2021.
- New: album photo for all kinds of terminals. Alacritty,kitty and st tested. Require install ueberzug.

## [v0.3.17]
- Released on: Oct 10, 2021.
- Added rust-toolchain.toml to avoid using nightly toolchain.
- iterm2 album photo support.
- Minor fix: playingbar title length limit.
- Refactor mpris to operate faster(100ms).

## [v0.3.16]
- Released on: Oct 1, 2021.
- Rename playlist to library, and queue to playlist.
- New: loop mode configuration. Default is queue mode(aka consume mode), can switch to loop mode and single loop mode by pressing "m" key when focusing Playlist. In queue mode, previous song cannot be played as it's already consumed from the playlist. In single loop mode, previous song will be ignored.
- Show volume in progress bar title.

## [v0.3.15]
- Released on: Sep 27, 2021.
- Revert mpris to optional as some users don't have dbus installed( NetBSD and MacOs).

## [v0.3.14]
- Released on: Sep 27 , 2021.
- Minor fix: popup message will display for 5 seconds. no message overlapping each other.
- New: search in playlist. Key binding: "/".
- New: wav file support.
- Fix: All lrc files was merged into mp3 after downloading. Should be distinguished by file name.
- Fix: play any folder with command line args.
- Fix: spamming mpris propertieschanged messages. Thus mpris is default now.

## [v0.3.13]
- Released on: Sep 23, 2021.
- New: mpris support(optional). use "make mpris" to compile and install it.
- Show a message when start playing a song.
- Remove the usage of msgbox component and use paragraph instead.
- press "N" for previous song.

## [v0.3.12]
- Released on: Sep 15, 2021.
- Minor fix: wrong hints for empty queue.
- Load queue faster.
- Remove dependency of openssl.
- Remove dependency of urlqstring.

## [v0.3.11]
- Released on: Sep 13, 2021.
- Load faster by loading queue after app start.
- Remove dependency of ogg-metadata.
- Display version info in both tui and cli.
- Could override music directory with command line arguments.

## [v0.3.10]
- Released on: Sep 11, 2021.
- New: ogg vorbis format support.

## [v0.3.9]
- Released on: Sep 7, 2021.
- New: flac format support.
- Refactor invidious.rs.

## [v0.3.8]
- Released on: Sep 4, 2021.
- Remove the usage of configr, also make the app minimal.
- Change hotkey for help to Ctrl+h.
- Rearrange components in tag editor.
- Embed duration into tag. Load faster.
- Remove dependency of mp3-duration.
- Minor fix: lyric lang_ext was set to wrong names.

## [v0.3.7]
- Released on: Sep 2, 2021.
- Fix table focus issue.
- Fix invidious search slow down the whole program.
- Change http client from reqwest to ureq, to make the app minimal, thus speed up compilation.

## [v0.3.6]
- Released on: Aug 31, 2021.
- Remove the dependency of unicode truncate, as tui-realm-stdlib implemented width for table.
- Fix playlist sorting with characters of mixed languages.
- Speed up load_queue and sort playlist.
- Minor fix: duration display in queue.

## [v0.3.5]
- Released on: Aug 26, 2021.
- Refactoring status line, to show download success or fail message.
- Parsing output of youtube-dl to select downloaded song in playlist.
- Embed all lyrics after youtube download. Switch lyric with "T" key while playing.
- Show popup messages on top right corner.
- Sort file name(including chinese) in tree.
- Can delete single lyric from tag editor.
- Currently only mp3 support several lyrics.

## [v0.3.4]
- Released on: Aug 24 2021.
- Refactoring lyric mod to songtag mod.
- Run songtag search in threads so it'll not block tageditor.
- Refactoring youtube_options and no more search error with youtube.

## [v0.3.3]
- Released on: August 21, 2021.
- Run songtag search in parallel to save some time in tageditor.

## Implemented features before v0.3.3
- [x] Music library below ~/Music, can be changed via editing $HOME/.config/termusic/config.toml
- [x] Pause/Skip
- [x] Seek forward/backward
- [x] USLT lyric
- [x] Album Photo display(only for kitty terminal)
- [x] Youtube-dl integration
- [x] lyric and tag download
- [x] yank and paste in playlist
- [x] Lyric offset adjustment
- [x] Local service to fetch lyrics
- [x] Download song in tag editor
- [x] Configuration v0.2.6
- [x] Local service for kugou v0.2.10
- [x] Youtube-dl progress indication(indicated by status line)
- [x] Youtube search by invidious V0.2.7(from the same dialogue of download)
- [x] Local service for migu v0.2.8
- [x] m4a format support v0.2.12
- [x] switch to Gstreamer playing backend in order to support m4a v0.2.12
- [x] m4a meta support v0.3.0
- [x] Invidious servers are random selected and verified, thus no configuration is needed.v0.3.2
