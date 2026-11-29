//! Builds the project's game as a sequence of external processes, reporting
//! progress parsed from their output.

use std::path::{Path, PathBuf};

use voxel_document::ProjectSettings;
use voxel_project::{BuildStep, build_steps};
use voxel_window::{Process, ProcessConfig};

use super::take_all_output;
use crate::app::console_log::{ConsoleLog, LogLevel};

/// Builds a project's game one process at a time.
#[derive(Default)]
pub struct ProjectBuilder {
    /// The process of the current step.
    process: Option<Process>,
    /// The steps of the running build.
    steps: Vec<BuildStep>,
    /// The index of the current step.
    step: usize,
    /// Whether a build is running.
    running: bool,
    /// Whether a build finished successfully since the last check.
    succeeded: bool,
    /// The description of the running step.
    status: String,
    /// Finished build actions of the running step.
    done: i32,
    /// Build actions of the running step, 0 when unknown.
    total: i32,
}

/// Finds the last `Building [===>   ] done/total` progress line of Cargo in a
/// chunk of output.
fn last_cargo_progress(chunk: &str) -> Option<(i32, i32)> {
    let mut found = None;
    for (open, _) in chunk.match_indices('[') {
        let rest = chunk.get(open + 1..)?;
        let Some(close) = rest.find(']') else {
            continue;
        };
        if !rest.get(..close).is_some_and(|bar| {
            bar.chars()
                .all(|mark| matches!(mark, '=' | '>' | ' ' | '-'))
        }) {
            continue;
        }
        let counts: String = rest
            .get(close + 1..)
            .unwrap_or_default()
            .trim_start()
            .chars()
            .take_while(|mark| mark.is_ascii_digit() || *mark == '/')
            .collect();
        let Some((done, total)) = counts.split_once('/') else {
            continue;
        };
        let (Ok(done), Ok(total)) = (done.parse::<i32>(), total.parse::<i32>()) else {
            continue;
        };
        if total > 0 && (0..=total).contains(&done) {
            found = Some((done, total));
        }
    }
    found
}

/// The process to run for a build step.
fn step_config(step: &BuildStep) -> ProcessConfig {
    ProcessConfig {
        executable: PathBuf::from(&step.executable),
        arguments: step.arguments.clone(),
        working_directory: step.working_directory.clone(),
    }
}

impl ProjectBuilder {
    /// Creates an idle builder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts the project's build steps; false when a build is running, the
    /// project has no `Cargo.toml` or the first step failed to start.
    pub fn start(
        &mut self,
        root: &Path,
        settings: &ProjectSettings,
        console: &mut ConsoleLog,
    ) -> bool {
        self.start_steps(root, &settings.name, build_steps(root, settings), console)
    }

    /// Starts the given steps as a build of the project named `name`; false
    /// when a build is running, the project has no `Cargo.toml` or the first
    /// step failed to start.
    pub fn start_steps(
        &mut self,
        root: &Path,
        name: &str,
        steps: Vec<BuildStep>,
        console: &mut ConsoleLog,
    ) -> bool {
        if self.running {
            console.warning("A build is already running");
            return false;
        }
        if root.as_os_str().is_empty() {
            console.error("No project is open");
            return false;
        }
        if !root.join("Cargo.toml").exists() {
            console.error("This project has no Cargo.toml to build");
            return false;
        }
        self.begin(steps, name, console)
    }

    /// Runs the given steps as a build named `name`.
    pub fn begin(&mut self, steps: Vec<BuildStep>, name: &str, console: &mut ConsoleLog) -> bool {
        self.steps = steps;
        self.step = 0;
        self.succeeded = false;
        self.done = 0;
        self.total = 0;
        self.status.clear();
        if self.steps.is_empty() {
            return false;
        }
        console.info(format!("Building {name}"));
        self.running = true;
        if !self.start_step(console) {
            self.finish(console, false);
            return false;
        }
        true
    }

    /// Starts the process of the current step; false when it failed to start.
    fn start_step(&mut self, console: &mut ConsoleLog) -> bool {
        let Some(step) = self.steps.get(self.step) else {
            return false;
        };
        self.status.clone_from(&step.description);
        self.done = 0;
        self.total = 0;
        console.info(format!("{} {}", step.description, step.executable));
        match Process::spawn(&step_config(step)) {
            Ok(process) => {
                self.process = Some(process);
                true
            }
            Err(problem) => {
                console.error(format!("{}: {problem}", step.failure_message));
                self.process = None;
                false
            }
        }
    }

    /// Updates the progress counters from the last Cargo progress line in the
    /// output.
    fn track_progress(&mut self, chunk: &str) {
        if let Some((done, total)) = last_cargo_progress(chunk) {
            self.done = done;
            self.total = total;
        }
    }

    /// Ends the build and resets its state.
    fn finish(&mut self, console: &mut ConsoleLog, ok: bool) {
        self.process = None;
        self.steps.clear();
        self.step = 0;
        self.running = false;
        self.succeeded = ok;
        self.status.clear();
        self.done = 0;
        self.total = 0;
        if ok {
            console.success("Project built");
        }
    }

    /// Drains the current step's output into the console and moves to the next
    /// step or finishes when it exits.
    pub fn poll(&mut self, console: &mut ConsoleLog) {
        if !self.running {
            return;
        }
        let Some(process) = &mut self.process else {
            return;
        };
        let chunk = take_all_output(process);
        let exit = process.exit_code();
        let tail = if exit.is_some() {
            process.drain();
            take_all_output(process)
        } else {
            Vec::new()
        };
        for bytes in [chunk, tail] {
            self.track_progress(&String::from_utf8_lossy(&bytes));
            console.append_stream_bytes(LogLevel::Game, &bytes);
        }
        let Some(code) = exit else {
            return;
        };
        if code != 0 {
            let message = self
                .steps
                .get(self.step)
                .map_or_else(String::new, |step| step.failure_message.clone());
            console.error(message);
            self.finish(console, false);
            return;
        }
        self.step += 1;
        if self.step >= self.steps.len() {
            self.finish(console, true);
        } else if !self.start_step(console) {
            self.finish(console, false);
        }
    }

    /// Kills the running build, if any.
    pub fn cancel(&mut self, console: &mut ConsoleLog) {
        if !self.running {
            return;
        }
        if let Some(process) = &mut self.process {
            process.kill(true);
        }
        console.warning("Build cancelled");
        self.finish(console, false);
    }

    /// Whether a build is running.
    pub const fn running(&self) -> bool {
        self.running
    }

    /// The description of the running step.
    pub fn status(&self) -> &str {
        &self.status
    }

    /// The progress of the running step in 0 through 1, or -1 when unknown.
    pub fn fraction(&self) -> f32 {
        if self.total <= 0 {
            -1.0
        } else {
            self.done as f32 / self.total as f32
        }
    }

    /// The number of finished build actions of the running step.
    pub const fn done(&self) -> i32 {
        self.done
    }

    /// The number of build actions of the running step, or 0 when unknown.
    pub const fn total(&self) -> i32 {
        self.total
    }

    /// Whether a build finished successfully since the last call; clears the
    /// flag.
    pub const fn take_succeeded(&mut self) -> bool {
        let value = self.succeeded;
        self.succeeded = false;
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::ScratchDirectory;

    /// The last valid progress line of a chunk wins; malformed ones are skipped.
    #[test]
    fn parses_cargo_progress() {
        assert_eq!(
            last_cargo_progress("   Building [==>      ] 3/10: a\r   Building [===>     ] 4/10: b"),
            Some((4, 10))
        );
        assert_eq!(
            last_cargo_progress("Building [x] nope Building [=>  ] 11/10: too far [=>] 0/0"),
            None
        );
        assert_eq!(last_cargo_progress("plain text"), None);
        assert_eq!(last_cargo_progress("Building [=> ] 2"), None);
    }

    /// A step that runs the shell with a script.
    #[cfg(unix)]
    fn shell_step(script: &str, directory: &Path) -> BuildStep {
        BuildStep {
            executable: "/bin/sh".to_owned(),
            arguments: vec!["-c".to_owned(), script.to_owned()],
            working_directory: directory.to_path_buf(),
            description: "Running".to_owned(),
            failure_message: "The step failed".to_owned(),
        }
    }

    /// Polls until the build stops or time runs out.
    #[cfg(unix)]
    fn run_to_end(builder: &mut ProjectBuilder, console: &mut ConsoleLog) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while builder.running() && std::time::Instant::now() < deadline {
            builder.poll(console);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Steps run in order and a finished build reports success once.
    #[cfg(unix)]
    #[test]
    fn runs_steps_in_order() {
        let directory = ScratchDirectory::new("builder-ok");
        let mut builder = ProjectBuilder::new();
        let mut console = ConsoleLog::default();
        let steps = vec![
            shell_step("echo '[1/2] first'", directory.path()),
            shell_step("echo '[2/2] second'", directory.path()),
        ];
        assert!(builder.begin(steps, "Demo", &mut console));
        assert!(builder.running());
        run_to_end(&mut builder, &mut console);
        assert!(!builder.running());
        assert!(builder.take_succeeded());
        assert!(!builder.take_succeeded());
        assert_eq!(console.error_count(), 0);
        let texts: Vec<&str> = console
            .lines()
            .iter()
            .map(|line| line.text.as_str())
            .collect();
        assert!(texts.contains(&"Project built"));
        assert!(texts.iter().any(|text| text.contains("[2/2] second")));
    }

    /// A failing step stops the build with its failure message.
    #[cfg(unix)]
    #[test]
    fn a_failing_step_stops_the_build() {
        let directory = ScratchDirectory::new("builder-fail");
        let mut builder = ProjectBuilder::new();
        let mut console = ConsoleLog::default();
        let steps = vec![
            shell_step("exit 1", directory.path()),
            shell_step("echo never", directory.path()),
        ];
        assert!(builder.begin(steps, "Demo", &mut console));
        run_to_end(&mut builder, &mut console);
        assert!(!builder.take_succeeded());
        assert_eq!(console.error_count(), 1);
        assert!(console.lines().iter().all(|line| line.text != "never"));
    }

    /// Cancelling ends the build with a warning.
    #[cfg(unix)]
    #[test]
    fn cancelling_ends_the_build() {
        let directory = ScratchDirectory::new("builder-cancel");
        let mut builder = ProjectBuilder::new();
        let mut console = ConsoleLog::default();
        assert!(builder.begin(
            vec![shell_step("sleep 30", directory.path())],
            "Demo",
            &mut console
        ));
        builder.cancel(&mut console);
        assert!(!builder.running());
        assert!(!builder.take_succeeded());
        assert!(
            console
                .lines()
                .iter()
                .any(|line| line.text == "Build cancelled")
        );
    }

    /// Starting needs an open project with a `Cargo.toml`.
    #[test]
    fn start_requires_a_buildable_project() {
        let directory = ScratchDirectory::new("builder-start");
        let mut builder = ProjectBuilder::new();
        let mut console = ConsoleLog::default();
        let settings = ProjectSettings::default();
        assert!(!builder.start(Path::new(""), &settings, &mut console));
        assert!(!builder.start(directory.path(), &settings, &mut console));
        assert_eq!(console.error_count(), 2);
        assert!(!builder.running());
        assert!((builder.fraction() + 1.0).abs() < f32::EPSILON);
    }
}
