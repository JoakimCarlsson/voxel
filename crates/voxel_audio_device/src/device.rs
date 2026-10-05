//! The operating-system output device, opened through cpal.
//!
//! The device's stream lives on a thread of its own, because cpal streams are
//! not `Send` on every platform, and the thread ends when the [`Output`] is
//! dropped. The render closure runs inside the stream's callback: it fills stereo
//! float frames into a scratch buffer that is converted to the device's
//! sample format and spread over its channels.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use voxel_audio::Error;

/// Frames the callback's scratch buffer holds before it ever has to grow.
const SCRATCH_FRAMES: usize = 8192;

/// The sample formats the device callback converts to, best first.
const FORMATS: [SampleFormat; 4] = [
    SampleFormat::F32,
    SampleFormat::I16,
    SampleFormat::I32,
    SampleFormat::U16,
];

/// Fills interleaved stereo float frames; runs on the audio thread.
pub type Render = Box<dyn FnMut(&mut [f32]) + Send>;

/// An open output device that plays until it is dropped.
pub struct Output {
    /// The rate the device runs at.
    sample_rate: u32,
    /// The device's name.
    name: String,
    /// Dropped to tell the stream thread to stop.
    shutdown: Option<Sender<()>>,
    /// The thread that owns the stream.
    thread: Option<JoinHandle<()>>,
}

impl Output {
    /// Returns the rate the device runs at.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Returns the device name.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Drop for Output {
    /// Stops the stream and waits for its thread.
    fn drop(&mut self) {
        drop(self.shutdown.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Finds an output device by name or identifier, or the default device when
/// `name` is empty.
fn find_device(host: &cpal::Host, name: &str) -> Result<cpal::Device, Error> {
    if name.is_empty() {
        return host
            .default_output_device()
            .ok_or_else(|| Error::new("there is no default output device".to_owned()));
    }
    host.output_devices()
        .map_err(|error| Error::new(error.to_string()))?
        .find(|device| {
            device.to_string() == name
                || device
                    .id()
                    .is_ok_and(|identifier| identifier.to_string() == name)
        })
        .ok_or_else(|| Error::new(format!("there is no output device named {name}")))
}

/// Ranks a supported configuration range for a requested rate: lower is
/// better. Returns `None` when it cannot serve the rate or is not usable.
fn rank(range: &cpal::SupportedStreamConfigRange, rate: u32) -> Option<(bool, usize)> {
    if range.channels() < 2 || !range.contains_rate(rate) {
        return None;
    }
    let format = FORMATS
        .iter()
        .position(|candidate| *candidate == range.sample_format())?;
    Some((range.channels() != 2, format))
}

/// Chooses a stereo configuration at the requested rate when the device
/// offers one, else the device's default configuration.
fn choose_config(device: &cpal::Device, rate: u32) -> Result<cpal::SupportedStreamConfig, Error> {
    let ranges = device
        .supported_output_configs()
        .map_err(|error| Error::new(error.to_string()))?;
    let best = ranges
        .filter_map(|range| rank(&range, rate).map(|key| (key, range)))
        .min_by_key(|(key, _)| *key)
        .and_then(|(_, range)| range.try_with_sample_rate(rate));
    match best {
        Some(config) => Ok(config),
        None => device
            .default_output_config()
            .map_err(|error| Error::new(error.to_string())),
    }
}

/// Ignores stream errors, which are recoverable conditions such as an
/// underrun; the stream keeps running.
fn ignore_stream_error(_error: cpal::Error) {}

/// Builds an output stream whose callback runs the render closure and converts the
/// result to the device's sample type and channel count.
fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut render: Render,
) -> Result<Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels);
    let mut stereo = vec![0.0_f32; SCRATCH_FRAMES * 2];
    device.build_output_stream(
        config,
        move |data: &mut [T], _info: &cpal::OutputCallbackInfo| {
            let frames = data.len() / channels;
            if stereo.len() < frames * 2 {
                stereo.resize(frames * 2, 0.0);
            }
            render(&mut stereo[..frames * 2]);
            for (frame, out) in data.chunks_exact_mut(channels).enumerate() {
                for (channel, sample) in out.iter_mut().enumerate() {
                    *sample = if channel < 2 {
                        T::from_sample(stereo[frame * 2 + channel])
                    } else {
                        T::EQUILIBRIUM
                    };
                }
            }
        },
        ignore_stream_error,
        None,
    )
}

/// Builds the stream for a configuration's sample format.
fn build_for_format(
    device: &cpal::Device,
    supported: &cpal::SupportedStreamConfig,
    render: Render,
) -> Result<Stream, Error> {
    let config = supported.config();
    let built = match supported.sample_format() {
        SampleFormat::F32 => build_stream::<f32>(device, config, render),
        SampleFormat::I16 => build_stream::<i16>(device, config, render),
        SampleFormat::I32 => build_stream::<i32>(device, config, render),
        SampleFormat::U16 => build_stream::<u16>(device, config, render),
        other => {
            return Err(Error::new(format!(
                "the device's sample format {other} is not supported"
            )));
        }
    };
    built.map_err(|error| Error::new(error.to_string()))
}

/// Runs on the stream thread: builds and starts the stream, reports the
/// outcome, and keeps the stream alive until the shutdown sender is dropped.
fn run_stream(
    device: &cpal::Device,
    supported: &cpal::SupportedStreamConfig,
    render: Render,
    ready: &Sender<Result<(), Error>>,
    shutdown: &Receiver<()>,
) {
    let started = build_for_format(device, supported, render).and_then(|stream| {
        stream
            .play()
            .map(|()| stream)
            .map_err(|error| Error::new(error.to_string()))
    });
    match started {
        Ok(stream) => {
            let _ = ready.send(Ok(()));
            let _ = shutdown.recv();
            drop(stream);
        }
        Err(error) => {
            let _ = ready.send(Err(error));
        }
    }
}

/// Opens the named output device, or the default one, as a stereo stream at
/// the requested rate when the device offers it and otherwise at its own
/// default rate, and plays `render` on it.
pub fn open(name: &str, sample_rate: u32, render: Render) -> Result<Output, Error> {
    let host = cpal::default_host();
    let device = find_device(&host, name)?;
    let supported = choose_config(&device, sample_rate)?;
    let sample_rate = supported.sample_rate();
    let name = device.to_string();
    let (ready_sender, ready) = mpsc::channel();
    let (shutdown, shutdown_receiver) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("voxel audio".to_owned())
        .spawn(move || {
            run_stream(
                &device,
                &supported,
                render,
                &ready_sender,
                &shutdown_receiver,
            );
        })
        .map_err(|error| Error::new(error.to_string()))?;
    let output = Output {
        sample_rate,
        name,
        shutdown: Some(shutdown),
        thread: Some(thread),
    };
    match ready.recv() {
        Ok(Ok(())) => Ok(output),
        Ok(Err(error)) => Err(error),
        Err(_) => Err(Error::new("the audio thread stopped")),
    }
}
