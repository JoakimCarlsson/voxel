//! The command line of the editor binary: the project to open, the scene, and
//! the options that render a frame offscreen into a PNG without a window.

use std::path::PathBuf;

/// The size of a capture when `--size` is absent.
pub const DEFAULT_CAPTURE_SIZE: (u32, u32) = (1600, 900);
/// The frames a capture runs when `--frames` is absent.
pub const DEFAULT_CAPTURE_FRAMES: u32 = 4;

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    /// The project directory to open; empty opens the last project.
    pub project: PathBuf,
    /// The scene to open, relative to the asset root or absolute.
    pub scene: PathBuf,
    /// Where to write a screenshot of an offscreen run; none opens a window.
    pub capture: Option<PathBuf>,
    /// How many frames an offscreen run draws before the screenshot.
    pub frames: u32,
    /// The size of the offscreen target in pixels.
    pub size: (u32, u32),
    /// The display scale factor of an offscreen run.
    pub scale: f32,
    /// The name of a node to select once the scene is open.
    pub select: String,
    /// The tool to start with: `select`, `move` or `rotate`.
    pub tool: String,
    /// Whether the Game tab is shown instead of the Scene tab.
    pub game_tab: bool,
    /// A particle effect to open in the Particle Effect panel.
    pub effect: String,
    /// An animation clip to open in the Animation panel.
    pub clip: String,
    /// A dialog to open before the capture: `settings`, `project` or `quit`.
    pub show: String,
    /// What was not understood, for the caller to report.
    pub unknown: Vec<String>,
}

/// Parses `WIDTHxHEIGHT`.
pub fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.split_once(['x', 'X'])?;
    let width: u32 = width.trim().parse().ok()?;
    let height: u32 = height.trim().parse().ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

impl Options {
    /// Reads the arguments after the program name. The first argument that does
    /// not start with a dash and follows no option is the project.
    pub fn parse<I>(arguments: I) -> Self
    where
        I: IntoIterator<Item = String>,
    {
        let mut options = Self {
            frames: DEFAULT_CAPTURE_FRAMES,
            size: DEFAULT_CAPTURE_SIZE,
            scale: 1.0,
            ..Self::default()
        };
        let mut arguments = arguments.into_iter();
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--project" => options.project = arguments.next().unwrap_or_default().into(),
                "--scene" => options.scene = arguments.next().unwrap_or_default().into(),
                "--capture" => options.capture = arguments.next().map(PathBuf::from),
                "--frames" => {
                    options.frames = arguments
                        .next()
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(DEFAULT_CAPTURE_FRAMES);
                }
                "--size" => {
                    options.size = arguments
                        .next()
                        .and_then(|value| parse_size(&value))
                        .unwrap_or(DEFAULT_CAPTURE_SIZE);
                }
                "--scale" => {
                    options.scale = arguments
                        .next()
                        .and_then(|value| value.parse().ok())
                        .filter(|value: &f32| *value > 0.0)
                        .unwrap_or(1.0);
                }
                "--select" => options.select = arguments.next().unwrap_or_default(),
                "--tool" => options.tool = arguments.next().unwrap_or_default(),
                "--game-tab" => options.game_tab = true,
                "--effect" => options.effect = arguments.next().unwrap_or_default(),
                "--clip" => options.clip = arguments.next().unwrap_or_default(),
                "--show" => options.show = arguments.next().unwrap_or_default(),
                other if !other.starts_with('-') && options.project.as_os_str().is_empty() => {
                    options.project = PathBuf::from(other);
                }
                other => options.unknown.push(other.to_owned()),
            }
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Collects arguments as owned strings.
    fn arguments(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    /// The first bare argument is the project and options follow.
    #[test]
    fn project_and_capture_options() {
        let options = Options::parse(arguments(&[
            "world",
            "--scene",
            "scenes/main.scene",
            "--capture",
            "out.png",
            "--frames",
            "6",
            "--size",
            "800x600",
        ]));
        assert_eq!(options.project, PathBuf::from("world"));
        assert_eq!(options.scene, PathBuf::from("scenes/main.scene"));
        assert_eq!(options.capture, Some(PathBuf::from("out.png")));
        assert_eq!(options.frames, 6);
        assert_eq!(options.size, (800, 600));
        assert!(options.unknown.is_empty());
    }

    /// Defaults apply and bad values fall back.
    #[test]
    fn defaults_and_fallbacks() {
        let options = Options::parse(arguments(&["--size", "wide", "--frames", "x", "--odd"]));
        assert_eq!(options.size, DEFAULT_CAPTURE_SIZE);
        assert_eq!(options.frames, DEFAULT_CAPTURE_FRAMES);
        assert!(options.capture.is_none());
        assert_eq!(options.unknown, ["--odd"]);
    }

    /// Sizes need two positive numbers.
    #[test]
    fn sizes_parse() {
        assert_eq!(parse_size("1280x720"), Some((1280, 720)));
        assert_eq!(parse_size("0x5"), None);
        assert_eq!(parse_size("5"), None);
    }
}
