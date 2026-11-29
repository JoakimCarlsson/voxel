//! Creating an audio world with the backend its configuration asks for.
//!
//! A world that wants a device gets one opened first, because the device
//! decides the sample rate, and the device thread renders the world's mixer.
//! When the device cannot be opened the world is silent and says why.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use voxel_audio::{
    AudioWorld, Backend, Error, Format, SharedMixer, Stream, StreamOpener, WavStream, WorldConfig,
    unsupported,
};

use crate::decoder::open_stream;
use crate::device::{Output, Render, open};

/// How an audio world is made.
#[derive(Clone, Debug, Default)]
pub struct AudioConfig {
    /// The world: backend, rate, voices, streams and ramps.
    pub world: WorldConfig,
    /// The output device to open for [`Backend::Device`]; empty for the
    /// default device.
    pub device_name: String,
}

/// Opens WAV files itself and every other format with the Symphonia decoders.
pub struct DecoderOpener;

impl StreamOpener for DecoderOpener {
    /// Opens the file with the decoder of its format.
    fn open(&mut self, path: &Path) -> Result<Box<dyn Stream>, Error> {
        match Format::of(path) {
            Format::Wav => Ok(Box::new(WavStream::open(path)?)),
            Format::Unknown => Err(unsupported(path)),
            other => open_stream(path, other),
        }
    }
}

/// The render closure of a device: it plays the mixer once there is one.
fn device_render(mixer: Arc<OnceLock<SharedMixer>>) -> Render {
    Box::new(move |output: &mut [f32]| match mixer.get() {
        Some(mixer) => {
            mixer.render(output);
        }
        None => output.fill(0.0),
    })
}

/// Opens the configured device, then the default one when the named device
/// fails.
fn open_device(config: &AudioConfig, mixer: &Arc<OnceLock<SharedMixer>>) -> Result<Output, Error> {
    let rate = config.world.sample_rate;
    match open(&config.device_name, rate, device_render(Arc::clone(mixer))) {
        Err(_) if !config.device_name.is_empty() => {
            open("", rate, device_render(Arc::clone(mixer)))
        }
        other => other,
    }
}

/// Creates a world that opens streamed files with the decoders, and, for
/// [`Backend::Device`], the output that plays it. See [`create_world_with`].
pub fn create_world(config: &AudioConfig) -> (Option<Output>, AudioWorld) {
    create_world_with(config, Box::new(DecoderOpener))
}

/// Creates a world that opens streamed files with `opener`, and, for
/// [`Backend::Device`], the output that plays it.
///
/// The output is `None` for the null and offline backends, and when no device
/// could be opened, in which case the world is a null one whose
/// [`AudioWorld::diagnostic`] says why. Drop the output before the world.
pub fn create_world_with(
    config: &AudioConfig,
    opener: Box<dyn StreamOpener>,
) -> (Option<Output>, AudioWorld) {
    let mut world_config = config.world;
    let mut output = None;
    let mut diagnostic = String::new();
    let mixer = Arc::new(OnceLock::new());
    if world_config.backend == Backend::Device {
        match open_device(config, &mixer) {
            Ok(opened) => {
                world_config.sample_rate = opened.sample_rate();
                output = Some(opened);
            }
            Err(error) => {
                world_config.backend = Backend::Null;
                diagnostic = error.message().to_owned();
                if diagnostic.is_empty() {
                    "no audio device could be opened".clone_into(&mut diagnostic);
                }
            }
        }
    }
    let mut world = AudioWorld::new(world_config, opener);
    world.set_diagnostic(diagnostic);
    let _ = mixer.set(world.world().mixer());
    (output, world)
}
