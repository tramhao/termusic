use std::borrow::Cow;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt::Display;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use std::{error::Error, path::Path};

use anyhow::{Context, Result, bail};
use clap::Parser;
use flexi_logger::LogSpecification;
use indoc::{formatdoc, indoc, printdoc};
use parking_lot::Mutex;
use sysinfo::{Pid, ProcessStatus, System};
use termusiclib::common::const_unknown::{UNKNOWN_ARTIST, UNKNOWN_TITLE};
use termusiclib::config::v2::server::config_extra::ServerConfigVersionedDefaulted;
use termusiclib::config::v2::server::{ComProtocol, ScanDepth};
use termusiclib::config::v2::tui::config_extra::TuiConfigVersionedDefaulted;
use termusiclib::config::{
    ServerOverlay, SharedServerSettings, SharedTuiSettings, TuiOverlay, new_shared_server_settings,
    new_shared_tui_settings,
};
use termusiclib::player::{PlayerProgress, RunningStatus};
use termusiclib::track::{DurationFmtShort, Track};
use termusiclib::{podcast, utils};
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};
use tokio::sync::RwLock;
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;

mod cli;
mod clients;
mod logger;
mod ui;

use cli::Action;
use tonic::transport::Channel;
use ui::UI;

use crate::clients::{
    LibraryConsumer, PlayerControlConsumer, QueueControlConsumer, ServerControlConsumer,
};
use crate::ui::model::Playback;

#[macro_use]
extern crate log;

pub const MAX_DEPTH: usize = 4;

/// Combined Shared Settings, because the TUI needs access to both configs
///
/// also this exists instead of a unnamed tuple
#[derive(Debug, Clone)]
pub struct CombinedSettings {
    pub server: SharedServerSettings,
    pub tui: SharedTuiSettings,
}

fn main() -> Result<()> {
    // not using the macro due to <https://github.com/tokio-rs/console/discussions/651> shutdown issue on windows
    let runtime =
        tokio::runtime::Runtime::new().expect("Expected the Tokio Runtime to start correctly");
    let res = runtime.block_on(actual_main());

    trace!("Shutting down the runtime with a timeout");
    let before = Instant::now();
    runtime.shutdown_timeout(Duration::from_secs(5));

    trace!("Tokio Exited after {:#?}", before.elapsed());

    // print error to the log and then throw it
    if let Err(err) = res {
        error!("Error: {err:?}");
        return Err(err);
    }

    Ok(())
}

pub static SERVER_PID: OnceLock<Pid> = OnceLock::new();

/// Handles CLI args, potentially starts termusic-server, then runs UI loop
// #[tokio::main]
async fn actual_main() -> Result<()> {
    let args = cli::Args::parse();
    let mut logger_handle = logger::setup(&args);
    let config = get_config(&args)?;

    ctrl_c_handler().expect("Error setting Ctrl-C handler");

    if let Some(action) = args.action {
        return execute_action(action, &config).await;
    }

    // launch the daemon if it isn't already
    let (pid, child) = {
        let active_pid = find_active_server_process();

        if let Some(pid) = active_pid {
            (pid.as_u32(), None)
        } else {
            let child = launch_server(&args)?;
            (child.id().unwrap(), Some(child))
        }
    };

    let server_output = child.map(collect_server_output);

    println!("Server process ID: {pid}");
    SERVER_PID
        .set(Pid::from_u32(pid))
        .unwrap_or_else(|_| error!("Could not set SERVER_PID."));

    info!("Waiting until connected");

    let (client, addr) = match wait_till_connected(&config, pid).await {
        Ok(v) => v,
        Err(err) => {
            if let Some(server_output) = server_output {
                server_output.cancel_token.cancel();
                let stdout = server_output.stdout.read().await;
                let stderr = server_output.stderr.read().await;

                let stdout = String::from_utf8_lossy(&stdout).trim().to_string();
                let stderr = String::from_utf8_lossy(&stderr).trim().to_string();

                return Err(err.context(formatdoc!{"
                    Server output during start:
                    ---STDOUT---
                    {stdout}
                    ---STDERR---
                    {stderr}
                    ---
                    The full log's location can be found in https://github.com/tramhao/termusic#logs.
                "}));
            }

            return Err(err.context(indoc! {"
                Could not connect with the server. Maybe it exited before being ready?
                More information might available in the server logs.
                The log's location can be found in https://github.com/tramhao/termusic#logs
            "}));
        }
    };
    info!("Connected on {addr}");

    if let Some(server_output) = server_output {
        server_output.cancel_token.cancel();
    }

    // this is a bad implementation, but there is no way to currently only shut off stderr / stdout
    // see https://github.com/emabee/flexi_logger/issues/142
    if !args.log_options.log_to_file {
        logger_handle.set_new_spec(LogSpecification::off());
    } else if let Err(err) =
        logger_handle.adapt_duplication_to_stderr(flexi_logger::Duplicate::None)
    {
        warn!("flexi_logger error: {err}");
    }

    logger_handle.flush();

    let mut ui = UI::new(config, client).await?;

    ui.run()?;

    ui.wait_until_done().await;

    info!("Bye");

    Ok(())
}

#[derive(Debug)]
struct ServerOutput {
    stdout: RwLock<Vec<u8>>,
    stderr: RwLock<Vec<u8>>,
    cancel_token: CancellationToken,
}

/// Spawn a task that collects the server's log output, until cancelled.
fn collect_server_output(mut child: Child) -> Arc<ServerOutput> {
    let output = Arc::new(ServerOutput {
        stdout: RwLock::new(Vec::new()),
        stderr: RwLock::new(Vec::new()),
        cancel_token: CancellationToken::new(),
    });
    let res = output.clone();

    let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        warn!("Somehow spawned server stdout or stderr are not available!");
        return output;
    };

    tokio::spawn(async move {
        let mut handle_stdout = output.stdout.write().await;
        let mut handle_stderr = output.stderr.write().await;
        let cancel_token = output.cancel_token.clone();

        loop {
            tokio::select! {
                _ = stdout.read_buf(&mut *handle_stdout) => {

                },
                _ = stderr.read_buf(&mut *handle_stderr) => {

                }
                () = cancel_token.cancelled() => {
                    break;
                }
            }
        }

        debug!("Server log collection task ended");
    });

    res
}

/// Launch the server, passing along some arguments like `--backend`.
///
/// Returns the launched [`Child`].
fn launch_server(args: &cli::Args) -> Result<Child> {
    let termusic_server_prog = get_server_binary_exe()?;

    let mut server_args = vec![];

    // dont clone over "log-to-file", because default is "true" now, and otherwise can be controlled via TMS_LOGTOFILE or TMS_LOGFILE
    // server_args.push("--log-to-file");
    // if args.log_options.log_to_file {
    //     server_args.push("true");
    // } else {
    //     server_args.push("false");
    // }

    if args.log_options.file_color_log {
        server_args.push("--log-filecolor");
    }

    if let Some(backend) = args.backend {
        server_args.push("--backend");
        server_args.push(backend.as_str());
    }

    // server can stay around after client exits (if supported by the system)
    #[allow(clippy::zombie_processes)]
    let proc = spawn_process(&termusic_server_prog, true, &server_args).context(format!(
        "Could not start binary \"{}\"",
        termusic_server_prog.display()
    ))?;

    Ok(proc)
}

/// Spawn a detached process
/// # Panics
/// panics when spawn server failed
fn spawn_process<A: IntoIterator<Item = S> + Clone, S: AsRef<OsStr>>(
    prog: &Path,
    piped: bool,
    args: A,
) -> std::io::Result<Child> {
    let mut cmd = Command::new(prog);
    cmd.stdin(Stdio::null());
    if piped {
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
    } else {
        cmd.stdout(Stdio::null());
        cmd.stderr(Stdio::null());
    }

    #[cfg(windows)]
    {
        // Set the flag for windows to have the child process stay around after the parent exits
        use windows::Win32::System::Threading::DETACHED_PROCESS;
        cmd.creation_flags(DETACHED_PROCESS.0);
    }

    cmd.args(args);
    cmd.spawn()
}

/// Try to find a active server process, returning its [`Pid`].
/// Otherwise if not found, returns [`None`].
fn find_active_server_process() -> Option<Pid> {
    let mut system = System::new();
    system.refresh_all();
    for (id, proc) in system.processes() {
        let Some(exe) = proc.exe().map(|v| v.display().to_string()) else {
            continue;
        };
        if exe.contains("termusic-server") {
            return Some(*id);
        }
    }

    None
}

/// Try to find the server binary adjacent to the current executable path.
/// Otherwise return command to let system PATH figure it out.
fn get_server_binary_exe() -> Result<PathBuf> {
    let mut termusic_server_prog = std::path::PathBuf::from("termusic-server");

    let mut exe = std::env::current_exe()?;
    exe.pop();

    // try to find the server binary adjacent to the currently executing binary path
    let potential_server_exe = exe.join(&termusic_server_prog);
    if potential_server_exe.exists() {
        termusic_server_prog = potential_server_exe;
    } else if exe
        .components()
        .rev()
        .take(3)
        .any(|comp| comp.as_os_str() == "target")
    {
        // In this path we know that:
        // - The server binary is not adjacent to the tui binary
        // - The TUI binary lives in a path that contains "/target/" (it is very likely in the workspace)
        // - The "/target/" component is not more than 3 distance away (to catch "/target/debug/BIN", "/target/PLATFORM/debug/BIN")
        // So to prevent accidentally using the global server installation (if present), we just refuse to start with better context than random incompatability errors.
        // See #762 on why this can happen
        bail!(indoc! {"
            Found TUI binary to be part of the termusic workspace, but found no server binary.
            Did you forget to also compile the server binary? (dont use \"cargo run --bin=termusic\")
        "})
    }

    Ok(termusic_server_prog)
}

/// Timeout to give up connecting.
const WAIT_TIMEOUT: Duration = Duration::from_secs(30);
/// Timeout until writing "Taking longer than expected" message.
const WAIT_MESSAGE_TIME: Duration = Duration::from_secs(5);
/// Time to sleep between connect tries.
const WAIT_INTERVAL: Duration = Duration::from_millis(100);

/// Wait until the channel for the services is connected on the transport protocol defined by the config.
async fn wait_till_connected(
    config: &CombinedSettings,
    pid: u32,
) -> Result<(tonic::transport::Channel, String)> {
    let protocol = config.tui.read().settings.get_com().unwrap().protocol;
    let player = match protocol {
        ComProtocol::HTTP => wait_till_connected_tcp(config, pid).await?,
        ComProtocol::UDS => wait_till_connected_uds(config, pid).await?,
    };

    Ok(player)
}

/// Wait until tonic is connected, or:
/// - tonic errors anything other than `ConnectionRefused`
/// - given PID does not exist anymore
/// - timeout of [`WAIT_TIMEOUT`] reached
async fn wait_till_connected_tcp(
    config: &CombinedSettings,
    pid: u32,
) -> Result<(tonic::transport::Channel, String)> {
    let addr = {
        let config_read = config.tui.read();
        SocketAddr::from(config_read.settings.get_com().ok_or(anyhow::anyhow!(
            "Expected tui-com settings to be resolved at this point"
        ))?)
    };
    let addr = format!("http://{addr}");

    let mut sys = sysinfo::System::new();
    let sys_pid = Pid::from_u32(pid);
    let start_time = Instant::now();
    let _msg_handle = start_message_timeout();

    loop {
        if Instant::now() > start_time + WAIT_TIMEOUT {
            anyhow::bail!(
                "Could not connect within {} timeout.",
                WAIT_TIMEOUT.as_secs()
            );
        }

        sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[sys_pid]), true);

        let status = sys.process(sys_pid);

        // dont endlessly try to connect, if the server exited / crashed
        if status.is_none_or(|v| v.status() == ProcessStatus::Zombie) {
            anyhow::bail!("Process {pid} exited before being able to connect!");
        }

        match tonic::transport::Endpoint::new(addr.clone())
            .context("Convert Address to endpoint")?
            .connect()
            .await
        {
            Err(err) => {
                // downcast "tonic::transport::Error" to a "std::io::Error"(kind: Os)
                if let Some(os_err) = find_source::<std::io::Error>(&err)
                    && os_err.kind() == std::io::ErrorKind::ConnectionRefused
                {
                    debug!("Connection refused found!");
                    tokio::time::sleep(WAIT_INTERVAL).await;
                    continue;
                }

                // return the error and stop if it is anything other than "Connection Refused"
                anyhow::bail!(err);
            }
            Ok(client) => return Ok((client, addr)),
        }
    }
}

/// Wait until tonic is connected, or:
/// - tonic errors anything other than `ConnectionRefused`(server not accepting the connection yet) or `NotFound`(path does not exit yet)
/// - given PID does not exist anymore
/// - timeout of [`WAIT_TIMEOUT`] reached
async fn wait_till_connected_uds(
    config: &CombinedSettings,
    pid: u32,
) -> Result<(tonic::transport::Channel, String)> {
    let addr = {
        let config_read = config.tui.read();
        let addr = config_read
            .settings
            .get_com()
            .unwrap()
            .socket_path
            .to_string_lossy();
        format!("unix://{addr}")
    };

    let mut sys = sysinfo::System::new();
    let sys_pid = Pid::from_u32(pid);
    let start_time = Instant::now();
    let _msg_handle = start_message_timeout();

    loop {
        if Instant::now() > start_time + WAIT_TIMEOUT {
            anyhow::bail!(
                "Could not connect within {} timeout.",
                WAIT_TIMEOUT.as_secs()
            );
        }

        sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[sys_pid]), true);

        let status = sys.process(sys_pid);

        // dont endlessly try to connect, if the server exited / crashed
        if status.is_none_or(|v| v.status() == ProcessStatus::Zombie) {
            anyhow::bail!("Process {pid} exited before being able to connect!");
        }

        match tonic::transport::Endpoint::new(addr.clone())
            .context("Convert Address to endpoint")?
            .connect()
            .await
        {
            Err(err) => {
                // downcast "tonic::transport::Error" to a "std::io::Error"(kind: Os)
                if let Some(os_err) = find_source::<std::io::Error>(&err) {
                    if os_err.kind() == std::io::ErrorKind::ConnectionRefused {
                        debug!("Connection refused found!");
                        tokio::time::sleep(WAIT_INTERVAL).await;
                        continue;
                    }
                    if os_err.kind() == std::io::ErrorKind::NotFound {
                        debug!("Socket File not found!");
                        tokio::time::sleep(WAIT_INTERVAL).await;
                        continue;
                    }
                }

                // return the error and stop if it is anything other than "Connection Refused"
                return Err(anyhow::anyhow!(err).context(addr));
            }
            Ok(client) => return Ok((client, addr)),
        }
    }
}

/// Start a task to print a message if the connection time is longer than [`WAIT_MESSAGE_TIME`].
///
/// And cancel this task if the handle is dropped. This makes it easy to not print once the TUI is up and
/// we dont need to explicitly abort it in each return case.
fn start_message_timeout() -> AbortOnDropHandle {
    // This is a task so that if somehow connecting is blocking and not doing the loop, we can still print the message

    let handle = tokio::spawn(async {
        tokio::time::sleep(WAIT_MESSAGE_TIME).await;
        eprintln!("Connecting is taking more time than expected...");
    });

    AbortOnDropHandle(handle.abort_handle())
}

/// As the name implies, calls [`AbortHandle::abort`] on [`drop`].
#[derive(Debug)]
struct AbortOnDropHandle(AbortHandle);

impl Drop for AbortOnDropHandle {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Find a specific error in the [`Error::source`] chain
fn find_source<E: Error + 'static>(err: &dyn Error) -> Option<&E> {
    let mut err = err.source();
    while let Some(cause) = err {
        if let Some(typed) = cause.downcast_ref() {
            return Some(typed);
        }
        err = cause.source();
    }

    None
}

fn get_config(args: &cli::Args) -> Result<CombinedSettings> {
    let config_server = ServerConfigVersionedDefaulted::from_config_path()?.into_settings();

    let max_depth = args.max_depth.map(ScanDepth::Limited);

    let music_dir = if let Some(ref dir) = args.music_directory {
        Some(get_path(dir).context("resolving cli music-dir")?)
    } else {
        None
    };

    let overlay_server = ServerOverlay {
        settings: config_server,
        music_dir_overwrite: music_dir,
        disable_discord_status: args.disable_discord,
        metadata_scan_depth: max_depth,
    };

    let config_tui = TuiConfigVersionedDefaulted::from_config_path()?.into_settings();

    let coverart_hidden_overwrite = if args.hide_cover { Some(true) } else { None };

    let overlay_tui = TuiOverlay {
        settings: config_tui,
        coverart_hidden_overwrite,
        cover_features: !args.disable_cover,
    };

    Ok(CombinedSettings {
        server: new_shared_server_settings(overlay_server),
        tui: new_shared_tui_settings(overlay_tui),
    })
}

fn get_path(dir: &Path) -> Result<PathBuf> {
    let mut path = dir.to_path_buf();

    if path.exists() {
        if !path.has_root()
            && let Ok(p_base) = std::env::current_dir()
        {
            path = p_base.join(path);
        }

        if let Ok(p_canonical) = path.canonicalize() {
            path = p_canonical;
        }

        return Ok(path);
    }

    bail!("Error: non-existing directory '{}'", dir.display());
}

async fn execute_action(action: cli::Action, config: &CombinedSettings) -> Result<()> {
    match action {
        cli::Action::Podcast(podcast_action) => match podcast_action {
            cli::PodcastAction::Import { file } => {
                println!("need to import from file {}", file.display());

                let path = get_path(&file).context("import cli file-path")?;
                let config_dir_path =
                    utils::get_app_config_path().context("getting app-config-path")?;

                // to not hold a mutexguard across await points
                let config_c = config.server.read().settings.podcast.clone();

                podcast::import_from_opml(&config_dir_path, &config_c, &path)
                    .await
                    .context("import opml")?;
            }
            cli::PodcastAction::Export { file } => {
                println!("need to export to file {}", file.display());
                let path = utils::absolute_path(&file)?;
                let config_dir_path =
                    utils::get_app_config_path().context("getting app-config-path")?;
                podcast::export_to_opml(&config_dir_path, &path).context("export opml")?;
            }
            cli::PodcastAction::Refresh => {
                let config_dir_path =
                    utils::get_app_config_path().context("getting app-config-path")?;
                let config_c = config.server.read().settings.podcast.clone();
                podcast::refresh_all_feeds(&config_dir_path, &config_c)
                    .await
                    .context("refresh feeds")?;
            }
        },
        cli::Action::Playlist(playlist_action) => {
            execute_playlist_action(playlist_action, config).await?;
        }
        action => execute_media_control(action, config).await?,
    }

    Ok(())
}

/// Execute a playlist subcommand by sending the corresponding gRPC
/// command to the running server.
async fn execute_playlist_action(
    action: cli::PlaylistAction,
    config: &CombinedSettings,
) -> Result<()> {
    let pid = find_active_server_process()
        .context("No active server process found. Start the Server first.")?;

    let (raw_client, _addr) = wait_till_connected(config, pid.as_u32()).await?;
    let mut queue_client = QueueControlConsumer::new(raw_client);

    match action {
        cli::PlaylistAction::Shuffle => {
            queue_client.shuffle_playlist().await?;
            println!("Shuffled playlist");
        }
        cli::PlaylistAction::Sort { criterion, invert } => {
            let (criterion, direction) = criterion.into_criterion_and_direction();
            let direction = if invert {
                direction.invert()
            } else {
                direction
            };
            queue_client.sort_playlist(criterion, direction).await?;
            println!("Sorted playlist");
        }
        cli::PlaylistAction::CycleLoop => {
            let mode = queue_client.cycle_loop().await?;
            println!("Loop: {}", mode.display_text());
        }
    }

    Ok(())
}

/// Execute a media control [`Action`] by sending the corresponding gRPC
/// command to the running server.
async fn execute_media_control(action: Action, config: &CombinedSettings) -> Result<()> {
    let pid = find_active_server_process()
        .context("No active server process found. Start the Server first.")?;

    let (raw_client, _addr) = wait_till_connected(config, pid.as_u32()).await?;
    let mut player_client = PlayerControlConsumer::new(raw_client.clone());
    let mut server_client = ServerControlConsumer::new(raw_client.clone());

    match action {
        Action::Next => {
            player_client.skip_next().await?;
            println!("Next track");
        }
        Action::Previous => {
            player_client.skip_previous().await?;
            println!("Previous track");
        }
        Action::Play => {
            let status = player_client.get_progress().await?.status;
            if RunningStatus::from_u32(status) == RunningStatus::Running {
                println!("Already playing");
            } else {
                player_client.toggle_pause().await?;
                println!("Playing");
            }
        }
        Action::Pause => {
            let status = player_client.get_progress().await?.status;
            if RunningStatus::from_u32(status) == RunningStatus::Running {
                player_client.toggle_pause().await?;
                println!("Paused");
            } else {
                println!("Already paused");
            }
        }
        Action::TogglePause => {
            let status = player_client.toggle_pause().await?;
            println!("{status}");
        }
        Action::VolumeUp => {
            let volume = player_client.volume_up().await?;
            println!("Volume: {volume}");
        }
        Action::VolumeDown => {
            let volume = player_client.volume_down().await?;
            println!("Volume: {volume}");
        }
        Action::SpeedUp => {
            let speed = player_client.speed_up().await?;
            println!("Speed: {speed}x");
        }
        Action::SpeedDown => {
            let speed = player_client.speed_down().await?;
            println!("Speed: {speed}x");
        }
        Action::RestartTrack => {
            player_client.restart_track().await?;
            println!("Restarted track");
        }
        Action::SeekForward => {
            player_client.seek_forward().await?;
            println!("Seeked forward");
        }
        Action::SeekBackward => {
            player_client.seek_backward().await?;
            println!("Seeked backward");
        }
        Action::Quit => {
            server_client.quit_server().await?;
            println!("Quit server");
        }
        Action::Info => execute_info_action(player_client, raw_client).await?,

        Action::Playlist(_) | Action::Podcast(_) => unreachable!(),
    }

    Ok(())
}

/// Execute [`Action::Info`].
async fn execute_info_action(
    mut player_client: PlayerControlConsumer,
    raw_client: Channel,
) -> Result<()> {
    let mut queue_client = QueueControlConsumer::new(raw_client.clone());
    let mut library_client = LibraryConsumer::new(raw_client.clone());

    // Fetch the initial data
    let (progress_response, playlist) = {
        let progress = player_client.get_progress();
        let playlist = queue_client.get_playlist();

        let (progress, playlist) = tokio::join!(progress, playlist);

        (progress?, playlist?)
    };

    let pprogress: PlayerProgress = progress_response.progress.unwrap_or_default().into();
    let status = RunningStatus::from_u32(progress_response.status);

    // Fetch Track information, if available
    // TODO: Playback may play something outside of the playlist, this cannot resolve that currently
    let track_idx =
        usize::try_from(progress_response.current_track_index).expect("Convert u64 to usize");
    let playlist = Playback::playlist_state_to_vec(playlist)?;

    let track = if let Some(track) = playlist.get(track_idx) {
        let request = HashSet::from_iter([track.to_owned()]);
        let tracks = library_client.get_tracks(request).await?;
        tracks
            .tracks
            .into_iter()
            .next()
            .map(Track::try_from)
            .transpose()?
    } else {
        None
    };

    // Format the data
    let current_progress: &dyn Display = if let Some(position) = pprogress.position {
        // Currently the server replies with "0" instead of a None on stopped. So for formatting, as nothing is actually playing or loaded, we format it as empty.
        if status == RunningStatus::Stopped {
            &DurationFmtShort::fmt_empty()
        } else {
            &DurationFmtShort(position)
        }
    } else {
        &DurationFmtShort::fmt_empty()
    };
    let total_duration: &dyn Display = if let Some(total) = pprogress.total_duration {
        &DurationFmtShort(total)
    } else {
        &DurationFmtShort::fmt_empty()
    };

    let track_name: Cow<'_, str> = if let Some(track) = &track {
        track.title().map(Into::into).unwrap_or(track.id_str())
    } else {
        Cow::Borrowed(UNKNOWN_TITLE)
    };
    let artist: Cow<'_, str> = if let Some(track) = &track {
        track
            .artist()
            .map_or(Cow::Borrowed(UNKNOWN_ARTIST), Into::into)
    } else {
        Cow::Borrowed(UNKNOWN_ARTIST)
    };

    let playlist_len = playlist.len();

    printdoc! {"
        Status: {status}
        Track: {track_name} by {artist}
        Playlist: {track_idx} / {playlist_len}
        Progress: {current_progress} / {total_duration}
    "};

    Ok(())
}

/// This might seem useless, but the CTRL+C handler can be invoked when the TUI is not yet or not anymore listening to key events
/// This can happened for example when viuer is in a loop expecting a response or just before or after the TUI is fully started.
///
/// Setup is to press twice within 2 seconds to force a exit.
fn ctrl_c_handler() -> Result<()> {
    // needs to be defined outside, as otherwise a new mutex will get created each time the ctrlc handler is called
    let last_ctrlc = Mutex::new(None);

    ctrlc::set_handler(move || {
        warn!("CTRL+C handler invoked! TUI key-handling not started or overwritten?");

        let mut lock = last_ctrlc.lock();
        let Some(val) = lock.as_ref() else {
            *lock = Some(Instant::now());
            return;
        };

        if val.elapsed() > Duration::from_secs(2) {
            *lock = Some(Instant::now());
            return;
        }

        error!("Exiting because of CTRL+C!");

        std::process::exit(-1);
    })?;

    Ok(())
}
