//! Behaviour of the mixer: starting, looping, ramping, pausing and refusing
//! commands when its queue is full.

#![allow(
    clippy::expect_used,
    reason = "a test that cannot continue should fail with a message"
)]

use std::sync::Arc;

use voxel_audio::{
    BusSettings, CHANNELS, Clip, ClipInfo, Command, EventKind, Mixer, MixerConfig, Start,
    VoiceParameters, VoiceSource,
};

/// A mono clip of one repeated value.
fn constant_clip(value: f32, frames: i64) -> Arc<Clip> {
    let info = ClipInfo {
        sample_rate: 48000,
        channels: 1,
        frames,
        ..ClipInfo::default()
    };
    Arc::new(Clip::new(info, vec![value; frames as usize]))
}

/// The loudest sample of a block.
fn peak(block: &[f32]) -> f32 {
    block
        .iter()
        .fold(0.0_f32, |found, sample| found.max(sample.abs()))
}

/// Whether two floats differ by less than a tolerance.
fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

/// The parameters of an unpanned, unfiltered voice at a gain.
fn parameters(gain: f32) -> VoiceParameters {
    VoiceParameters {
        gain_left: gain,
        gain_right: gain,
        rate: 1.0,
        low_pass: 1.0,
        reverb_send: 0.0,
        spatial: false,
    }
}

/// A start command for voice zero on bus zero.
fn start(clip: &Arc<Clip>, generation: u32, looping: bool) -> Start {
    Start {
        voice: 0,
        generation,
        bus: 0,
        source: VoiceSource {
            clip: Some(Arc::clone(clip)),
            ring: None,
        },
        source_rate: 0,
        looping,
        start_frame: 0,
        offset: 0,
        parameters: parameters(1.0),
    }
}

/// A mixer config with a bus and voice count and no ramp.
fn config(voices: u32, buses: u32, commands: u32, ramp: f32) -> MixerConfig {
    MixerConfig {
        sample_rate: 48000,
        voice_budget: voices,
        bus_capacity: buses,
        command_capacity: commands,
        ramp_seconds: ramp,
    }
}

/// The settings that leave a bus alone.
fn open_bus() -> Command {
    Command::Bus {
        bus: 0,
        settings: BusSettings::default(),
    }
}

#[test]
fn plays_loops_updates_and_stops() {
    let clip = constant_clip(0.5, 480);
    let mixer = Mixer::new(&config(4, 4, 64, 0.0));
    assert_eq!(mixer.voice_capacity(), 4);
    assert_eq!(mixer.sample_rate(), 48000);
    assert_eq!(mixer.clock(), 0);
    assert!(mixer.submit(open_bus()));
    assert!(mixer.submit(Command::Start(start(&clip, 1, false))));

    let mut block = vec![0.0_f32; 240 * CHANNELS];
    assert_eq!(mixer.render(&mut block), 240);
    assert_eq!(mixer.clock(), 240);
    assert_eq!(mixer.rendered_frames(), 240);
    assert!(near(block[0], 0.5, 1e-3));
    assert!(near(block[1], 0.5, 1e-3));
    assert!(near(peak(&block), 0.5, 1e-3));
    assert_eq!(mixer.active_voices(), 1);
    assert!(mixer.take_event().is_none());

    assert_eq!(mixer.render(&mut block), 240);
    assert!(near(peak(&block), 0.5, 1e-3));
    assert!(mixer.take_event().is_none());

    block.fill(0.0);
    assert_eq!(mixer.render(&mut block), 240);
    assert!(near(peak(&block), 0.0, 1e-6));
    assert_eq!(mixer.active_voices(), 0);
    let event = mixer.take_event().expect("the voice finished");
    assert_eq!(event.kind, EventKind::Finished);
    assert_eq!(event.voice, 0);
    assert_eq!(event.generation, 1);
    assert!(
        event
            .source
            .clip
            .as_ref()
            .is_some_and(|held| Arc::ptr_eq(held, &clip))
    );
    assert!(mixer.take_event().is_none());

    assert!(mixer.submit(Command::Start(start(&clip, 2, true))));
    for _ in 0..8 {
        block.fill(0.0);
        assert_eq!(mixer.render(&mut block), 240);
        assert!(near(peak(&block), 0.5, 1e-3));
    }
    assert_eq!(mixer.active_voices(), 1);

    assert!(mixer.submit(Command::Update {
        voice: 0,
        generation: 2,
        bus: 0,
        looping: true,
        parameters: parameters(0.0),
    }));
    block.fill(0.0);
    mixer.render(&mut block);
    assert!(near(peak(&block), 0.0, 1e-6));

    assert!(mixer.submit(Command::Stop {
        voice: 0,
        generation: 2,
    }));
    mixer.render(&mut block);
    let event = mixer.take_event().expect("the voice was released");
    assert_eq!(event.kind, EventKind::Released);
}

#[test]
fn ramps_gain_up_from_silence() {
    let clip = constant_clip(0.5, 480);
    let mixer = Mixer::new(&config(2, 2, 32, 0.01));
    assert!(mixer.submit(open_bus()));
    assert!(mixer.submit(Command::Start(start(&clip, 3, true))));
    let mut ramp = vec![0.0_f32; 16 * CHANNELS];
    mixer.render(&mut ramp);
    assert!(ramp[0] < ramp[ramp.len() - 2]);
    assert!(ramp[0] < 0.5);
}

#[test]
fn refuses_commands_when_full() {
    let mixer = Mixer::new(&config(1, 1, 4, 0.0));
    let refused = (0..16).any(|_| !mixer.submit(Command::Master(1.0)));
    assert!(refused);
}

#[test]
fn pauses_and_resumes() {
    let clip = constant_clip(0.5, 480);
    let mixer = Mixer::new(&config(1, 1, 16, 0.0));
    assert!(mixer.submit(open_bus()));
    assert!(mixer.submit(Command::Start(start(&clip, 4, true))));
    assert!(mixer.submit(Command::Pause {
        voice: 0,
        generation: 4,
    }));
    let mut quiet = vec![0.0_f32; 32 * CHANNELS];
    mixer.render(&mut quiet);
    assert!(near(peak(&quiet), 0.0, 1e-6));
    assert!(mixer.submit(Command::Resume {
        voice: 0,
        generation: 4,
    }));
    mixer.render(&mut quiet);
    assert!(peak(&quiet) > 0.1);
}

#[test]
fn advances_without_output() {
    let mixer = Mixer::new(&config(1, 1, 16, 0.0));
    mixer.advance(1000);
    assert_eq!(mixer.clock(), 1000);
    assert_eq!(mixer.rendered_frames(), 1000);
}
