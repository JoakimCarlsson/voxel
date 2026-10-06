//! Runs the project's game as a separate process, drains its output into the
//! console, optionally embeds its window and feeds its profile capture.

use std::path::PathBuf;

use voxel_document::{EnvironmentSettings, write_environment, write_json};
use voxel_window::{Process, ProcessConfig};

use super::profile_feed::ProfileFeed;
use super::take_all_output;
use crate::app::console_log::{ConsoleLog, LogLevel};

/// What to run when launching the game: program, working directory, arguments,
/// optional profile capture and optional window to embed into.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaunchRequest {
    /// The game program.
    pub executable: PathBuf,
    /// The directory it starts in.
    pub working_directory: PathBuf,
    /// The arguments before the ones the launcher adds.
    pub arguments: Vec<String>,
    /// The file the game writes its profile capture to; empty for none.
    pub profile: PathBuf,
    /// The native handle of the window to embed into, when the editor's window
    /// supports embedding.
    pub embed_handle: Option<u64>,
    /// The scene document whose environment may be streamed to the game.
    pub scene: PathBuf,
}

/// Runs the game, drains its output into the console and reports its exit.
#[derive(Default)]
pub struct GameLauncher {
    /// The game process, kept after it exits until its output is drained.
    process: Option<Process>,
    /// The feed of the game's profile capture.
    profile: ProfileFeed,
    /// The id of the game process while its window is embedded.
    process_id: u64,
    /// Whether the game process is running.
    running: bool,
    /// Whether the game's window is embedded in the editor window.
    embedded: bool,
    /// A process whose embedded window the editor must release.
    released: Option<u64>,
    /// The scene launched in this process.
    scene: PathBuf,
    /// The last environment sent to this process.
    sent_environment: Option<EnvironmentSettings>,
}

/// Splits a command line on spaces and tabs, treating double quotes as grouping
/// and dropping them.
pub fn split_arguments(line: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in line.chars() {
        if character == '"' {
            quoted = !quoted;
        } else if !quoted && (character == ' ' || character == '\t') {
            if !current.is_empty() {
                arguments.push(std::mem::take(&mut current));
            }
        } else {
            current.push(character);
        }
    }
    if !current.is_empty() {
        arguments.push(current);
    }
    arguments
}

impl GameLauncher {
    /// Creates a launcher with no game running.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts the game, appending `--wid` when embedding and `--profile` when
    /// profiling; false when a game is already running, the executable is
    /// missing or the process failed to start.
    pub fn launch(&mut self, request: &LaunchRequest, console: &mut ConsoleLog) -> bool {
        if self.running {
            console.warning("The game is already running");
            return false;
        }
        if request.executable.as_os_str().is_empty() {
            console.error("No game executable is configured for this project");
            return false;
        }
        if !request.executable.exists() {
            console.error(format!(
                "Game executable not found: {}",
                request.executable.display()
            ));
            return false;
        }
        let mut config = ProcessConfig {
            executable: request.executable.clone(),
            arguments: request.arguments.clone(),
            working_directory: request.working_directory.clone(),
        };
        if let Some(handle) = request.embed_handle.filter(|&handle| handle != 0) {
            config.arguments.push("--wid".to_owned());
            config.arguments.push(handle.to_string());
            self.embedded = true;
        }
        if !request.profile.as_os_str().is_empty() {
            config.arguments.push("--profile".to_owned());
            config
                .arguments
                .push(request.profile.to_string_lossy().into_owned());
            self.profile.follow(&request.profile);
        }
        config.arguments.push("--live-environment".to_owned());
        match Process::spawn(&config) {
            Ok(process) => {
                self.process_id = u64::from(process.id());
                self.process = Some(process);
                self.running = true;
                self.scene = request.scene.clone();
                self.sent_environment = None;
                console.success(format!(
                    "Launched {}",
                    request
                        .executable
                        .file_name()
                        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
                ));
                true
            }
            Err(problem) => {
                console.error(format!("Could not start the game: {problem}"));
                self.embedded = false;
                false
            }
        }
    }

    /// Sends changed scene environment settings to the running game.
    pub fn sync_environment(
        &mut self,
        scene: &std::path::Path,
        settings: &EnvironmentSettings,
        console: &mut ConsoleLog,
    ) {
        if !self.running || self.scene != scene || self.sent_environment.as_ref() == Some(settings)
        {
            return;
        }
        let Some(process) = &mut self.process else {
            return;
        };
        let mut message = write_json(&write_environment(settings)).replace('\n', "");
        message.push('\n');
        match process.write_input(message.as_bytes()) {
            Ok(()) => self.sent_environment = Some(settings.clone()),
            Err(problem) => console.warning(format!("Could not update game graphics: {problem}")),
        }
    }

    /// Asks the running game to terminate; the exit is reported by
    /// [`Self::poll`].
    pub fn stop(&mut self, console: &mut ConsoleLog) {
        if !self.running {
            return;
        }
        if let Some(process) = &mut self.process {
            process.kill(true);
        }
        console.info("Stopping the game");
    }

    /// Drains the game's output into the console, reads new profile data and
    /// reports the exit once the process ended.
    pub fn poll(&mut self, console: &mut ConsoleLog) {
        let Some(process) = &mut self.process else {
            return;
        };
        console.append_stream_bytes(LogLevel::Game, &take_all_output(process));
        self.profile.poll();
        if !self.running {
            return;
        }
        let Some(code) = process.exit_code() else {
            return;
        };
        self.running = false;
        if self.embedded && self.process_id != 0 {
            self.released = Some(self.process_id);
        }
        self.process_id = 0;
        self.embedded = false;
        if let Some(process) = &self.process {
            console.append_stream_bytes(LogLevel::Game, &take_all_output(process));
        }
        self.profile.poll();
        self.profile.stop_following();
        if code == 0 {
            console.success("The game exited cleanly");
        } else {
            console.error(format!("The game exited with code {code}"));
        }
    }

    /// Takes the id of a finished game whose embedded window the editor must
    /// release with the window.
    pub const fn take_released(&mut self) -> Option<u64> {
        self.released.take()
    }

    /// Whether the game process is running.
    pub const fn running(&self) -> bool {
        self.running
    }

    /// The id of the game process while it runs, otherwise 0.
    pub const fn process_id(&self) -> u64 {
        self.process_id
    }

    /// Whether the game's window is embedded in the editor window.
    pub const fn embedded(&self) -> bool {
        self.embedded
    }

    /// The feed of the game's profile capture.
    pub const fn profile(&self) -> &ProfileFeed {
        &self.profile
    }

    /// The feed of the game's profile capture, mutable.
    pub const fn profile_mut(&mut self) -> &mut ProfileFeed {
        &mut self.profile
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Command lines split on blanks and keep quoted groups together.
    #[test]
    fn splits_arguments() {
        assert!(split_arguments("").is_empty());
        assert!(split_arguments("   ").is_empty());
        assert_eq!(split_arguments("--a --b 3"), ["--a", "--b", "3"]);
        assert_eq!(
            split_arguments("--scene \"my scenes/level.prefab\" --windowed"),
            ["--scene", "my scenes/level.prefab", "--windowed"]
        );
        assert_eq!(split_arguments("a\tb"), ["a", "b"]);
    }

    /// Launching nothing or something missing fails with an error line.
    #[test]
    fn refuses_to_launch_without_an_executable() {
        let mut launcher = GameLauncher::new();
        let mut console = ConsoleLog::default();
        assert!(!launcher.running());
        assert!(!launcher.launch(&LaunchRequest::default(), &mut console));
        assert_eq!(console.error_count(), 1);

        let missing = LaunchRequest {
            executable: PathBuf::from("definitely/not/here.exe"),
            ..LaunchRequest::default()
        };
        assert!(!launcher.launch(&missing, &mut console));
        assert_eq!(console.error_count(), 2);
        assert!(!launcher.running());
        launcher.stop(&mut console);
        launcher.poll(&mut console);
    }

    /// A launched program's output reaches the console and its exit is reported.
    #[cfg(unix)]
    #[test]
    fn runs_a_program_and_reports_its_exit() {
        let mut launcher = GameLauncher::new();
        let mut console = ConsoleLog::default();
        let request = LaunchRequest {
            executable: PathBuf::from("/bin/sh"),
            arguments: vec!["-c".to_owned(), "echo hello; exit 3".to_owned()],
            ..LaunchRequest::default()
        };
        assert!(launcher.launch(&request, &mut console));
        assert!(launcher.running());
        assert!(!launcher.launch(&request, &mut console));

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut heard = false;
        while std::time::Instant::now() < deadline && !(heard && !launcher.running()) {
            launcher.poll(&mut console);
            heard = console
                .lines()
                .iter()
                .any(|line| line.level == LogLevel::Game && line.text == "hello");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(heard);
        assert!(!launcher.running());
        assert_eq!(console.error_count(), 1);
        assert!(
            console
                .lines()
                .iter()
                .any(|line| line.text == "The game exited with code 3")
        );
        assert!(launcher.take_released().is_none());
    }

    /// An embedded game's window is handed back for release once it exits.
    #[cfg(unix)]
    #[test]
    fn an_exited_embedded_game_is_released() {
        let mut launcher = GameLauncher::new();
        let mut console = ConsoleLog::default();
        let request = LaunchRequest {
            executable: PathBuf::from("/bin/sh"),
            arguments: vec!["-c".to_owned(), "exit 0".to_owned()],
            embed_handle: Some(7),
            ..LaunchRequest::default()
        };
        assert!(launcher.launch(&request, &mut console));
        assert!(launcher.embedded());
        let process = launcher.process_id();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while launcher.running() && std::time::Instant::now() < deadline {
            launcher.poll(&mut console);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!launcher.embedded());
        assert_eq!(launcher.take_released(), Some(process));
        assert_eq!(launcher.take_released(), None);
    }

    /// Stopping a running program ends it.
    #[cfg(unix)]
    #[test]
    fn stops_a_running_program() {
        let mut launcher = GameLauncher::new();
        let mut console = ConsoleLog::default();
        let request = LaunchRequest {
            executable: PathBuf::from("/bin/sh"),
            arguments: vec!["-c".to_owned(), "sleep 30".to_owned()],
            ..LaunchRequest::default()
        };
        assert!(launcher.launch(&request, &mut console));
        launcher.stop(&mut console);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while launcher.running() && std::time::Instant::now() < deadline {
            launcher.poll(&mut console);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!launcher.running());
    }
}
