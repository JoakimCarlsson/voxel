//! The run options a command line selects.

/// The window size when `--width` and `--height` are absent.
const DEFAULT_WIDTH: u64 = 1280;
/// The window height when `--height` is absent.
const DEFAULT_HEIGHT: u64 = 720;

/// Startup options of the engine loop. Paths are the raw bytes of the
/// argument, empty when absent.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RunOptions {
    /// `--project`: the asset root.
    pub project_root: Vec<u8>,
    /// `--scene`: the scene opened at startup.
    pub startup_scene: Vec<u8>,
    /// `--screenshot`: where the capture is written.
    pub screenshot: Vec<u8>,
    /// `--after`: frames rendered before the capture.
    pub screenshot_frame: u64,
    /// `--frames`: frames to run, 0 for no limit.
    pub max_frames: u64,
    /// `--profile`: where the profile capture is written.
    pub profile: Vec<u8>,
    /// `--profile-warmup`: leading frames flagged as warmup.
    pub profile_warmup: u64,
    /// `--headless`: render without a window.
    pub headless: bool,
    /// Whether the swapchain waits for vertical sync; `--no-vsync` clears it.
    pub vsync: bool,
    /// `--fixed-frame-time`: advance by a fixed delta instead of the clock.
    pub fixed_frame_time: bool,
    /// `--wid`: the window to embed into, 0 for none.
    pub embed_handle: u64,
    /// `--width`: window width.
    pub width: i32,
    /// `--height`: window height.
    pub height: i32,
}

/// The value following a flag; `None` when the flag is absent or last. The
/// first argument is the program name and is never a flag.
fn argument<'a>(arguments: &'a [Vec<u8>], name: &str) -> Option<&'a [u8]> {
    arguments
        .windows(2)
        .skip(1)
        .find(|pair| pair[0] == name.as_bytes())
        .map(|pair| pair[1].as_slice())
}

/// Whether any argument after the program name equals the flag.
fn has_argument(arguments: &[Vec<u8>], name: &str) -> bool {
    arguments
        .iter()
        .skip(1)
        .any(|argument| argument == name.as_bytes())
}

/// Reads an unsigned decimal the way `strtoull` does: leading whitespace, an
/// optional sign (a minus wraps), the digits, and nothing else. No digits is 0
/// and an overflow saturates.
fn parse_number(text: &[u8]) -> u64 {
    let mut rest = text.trim_ascii_start();
    let negative = match rest.first() {
        Some(b'-') => {
            rest = &rest[1..];
            true
        }
        Some(b'+') => {
            rest = &rest[1..];
            false
        }
        _ => false,
    };
    let mut value: u64 = 0;
    let mut saturated = false;
    for digit in rest.iter().take_while(|byte| byte.is_ascii_digit()) {
        let step = u64::from(digit - b'0');
        match value
            .checked_mul(10)
            .and_then(|scaled| scaled.checked_add(step))
        {
            Some(next) => value = next,
            None => saturated = true,
        }
    }
    if saturated {
        u64::MAX
    } else if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

/// Reads an unsigned decimal following a flag; `fallback` when the flag has no
/// value.
fn number(arguments: &[Vec<u8>], name: &str, fallback: u64) -> u64 {
    match argument(arguments, name) {
        Some(text) if !text.is_empty() => parse_number(text),
        _ => fallback,
    }
}

/// Parses command line arguments, the program name first, into run options.
pub fn parse_run_options(arguments: &[Vec<u8>]) -> RunOptions {
    let path = |name: &str| argument(arguments, name).unwrap_or_default().to_vec();
    RunOptions {
        project_root: path("--project"),
        startup_scene: path("--scene"),
        screenshot: path("--screenshot"),
        screenshot_frame: number(arguments, "--after", 0),
        max_frames: number(arguments, "--frames", 0),
        profile: path("--profile"),
        profile_warmup: number(arguments, "--profile-warmup", 0),
        headless: has_argument(arguments, "--headless"),
        vsync: !has_argument(arguments, "--no-vsync"),
        fixed_frame_time: has_argument(arguments, "--fixed-frame-time"),
        embed_handle: number(arguments, "--wid", 0),
        width: number(arguments, "--width", DEFAULT_WIDTH) as i32,
        height: number(arguments, "--height", DEFAULT_HEIGHT) as i32,
    }
}
