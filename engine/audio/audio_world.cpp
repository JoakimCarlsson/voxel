#include "audio/audio_device.hpp"
#include "audio/audio_stream.hpp"
#include "audio/mixer.hpp"
#include "audio/spatial.hpp"
#include "core/slot_map.hpp"

#include <algorithm>
#include <cmath>
#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>
#include <voxel/audio_world.hpp>

namespace voxel {
namespace {

constexpr std::uint32_t bus_capacity = 32;
constexpr float minimum_audible_gain = 0.0005F;

/**
 * One registered clip with its stream state and outstanding voice count.
 */
struct ClipSlot {
    std::shared_ptr<AudioClip> clip;
    AudioClipInfo info{};
    std::filesystem::path path;
    bool streaming{};
    std::int32_t outstanding{};
    bool doomed{};
};

/**
 * A resource asset, the clips behind its entries and its variation selector.
 */
struct ResourceSlot {
    AudioResourceAsset asset;
    std::vector<AudioClipHandle> clips;
    AudioSelector selector;
    bool single{};
};

/**
 * Live state of one playback, bound to a mixer voice while audible.
 */
struct PlaybackSlot {
    AudioSourceHandle source{};
    AudioClipHandle clip{};
    AudioBusId bus{};
    std::uint32_t voice{};
    std::uint32_t generation{};
    bool one_shot{};
    bool looping{};
    bool paused{};
    bool finished{};
    bool virtualized{};
    bool has_voice{};
    bool spatial{true};
    bool doppler{};
    float doppler_scale{1.0F};
    float gain{1.0F};
    float pitch{1.0F};
    float reverb_send{};
    std::int32_t priority{};
    AudioFrames start{};
    AudioAttenuation attenuation{};
    AudioCone cone{};
    Transform transform{};
    Vec3 velocity{};
    double position{};
    float audibility{};
    VoiceParameters parameters{};
    std::unique_ptr<AudioStream> stream;
    std::size_t ring{};
    bool has_ring{};
};

/**
 * Ownership record for one mixer voice.
 */
struct VoiceSlot {
    AudioPlaybackHandle owner{};
    bool used{};
};

/**
 * Time step and duration of a smoothing ramp.
 */
struct Ramp {
    float delta{};
    float seconds{};
};

/**
 * @brief Moves a value toward a target over a ramp.
 * @param current Present value.
 * @param target Value to approach.
 * @param ramp Elapsed step and total ramp seconds.
 * @return The target when the ramp is empty, else the next interpolated value.
 */
[[nodiscard]] float smoothed(float current, float target,
                             const Ramp& ramp) noexcept {
    if (ramp.seconds <= 0.0F || ramp.delta <= 0.0F) {
        return target;
    }
    const float step = std::clamp(ramp.delta / ramp.seconds, 0.0F, 1.0F);
    return current + ((target - current) * step);
}

} // namespace

std::string_view audio_backend_key(AudioBackendKind kind) noexcept {
    switch (kind) {
    case AudioBackendKind::Offline:
        return "offline";
    case AudioBackendKind::Device:
        return "device";
    case AudioBackendKind::Null:
        break;
    }
    return "null";
}

void AudioSource::set_gain(float gain) noexcept {
    gain_ = std::max(gain, 0.0F);
}

void AudioSource::set_pitch(float pitch) noexcept {
    pitch_ = std::clamp(pitch, 0.01F, 8.0F);
}

void AudioSource::set_attenuation(
    const AudioAttenuation& attenuation) noexcept {
    attenuation_ = attenuation;
    attenuation_.minimum_distance =
        std::max(attenuation_.minimum_distance, 0.001F);
    attenuation_.maximum_distance =
        std::max(attenuation_.maximum_distance, attenuation_.minimum_distance);
}

void AudioSource::set_cone(const AudioCone& cone) noexcept {
    cone_ = cone;
    cone_.inner_degrees = std::clamp(cone_.inner_degrees, 0.0F, 360.0F);
    cone_.outer_degrees =
        std::clamp(cone_.outer_degrees, cone_.inner_degrees, 360.0F);
    cone_.outer_gain = std::clamp(cone_.outer_gain, 0.0F, 1.0F);
}

void AudioSource::set_doppler_scale(float scale) noexcept {
    doppler_scale_ = std::clamp(scale, 0.0F, 10.0F);
}

void AudioSource::set_reverb_send(float send) noexcept {
    reverb_send_ = std::clamp(send, 0.0F, 1.0F);
}

void AudioSource::set_transform(const Transform& transform) noexcept {
    transform_ = transform;
}

void AudioSource::set_position(Vec3 position) noexcept {
    transform_.origin = position;
}

void AudioSource::teleport(const Transform& transform) noexcept {
    transform_ = transform;
    previous_transform_ = transform;
    velocity_ = Vec3{};
    has_previous_ = false;
}

void AudioSource::set_obstruction(float obstruction) noexcept {
    obstruction_ = std::clamp(obstruction, 0.0F, 1.0F);
}

void AudioListener::set_transform(const Transform& transform) noexcept {
    transform_ = transform;
}

void AudioListener::teleport(const Transform& transform) noexcept {
    transform_ = transform;
    previous_transform_ = transform;
    velocity_ = Vec3{};
    has_previous_ = false;
}

void AudioListener::set_gain(float gain) noexcept {
    gain_ = std::max(gain, 0.0F);
}

const AudioMixBus* AudioMix::find(AudioBusId bus) const noexcept {
    for (const AudioMixBus& entry : buses) {
        if (entry.bus == bus) {
            return &entry;
        }
    }
    return nullptr;
}

void AudioMix::set(AudioBusId bus, const AudioMixBus& settings) {
    for (AudioMixBus& entry : buses) {
        if (entry.bus == bus) {
            entry = settings;
            entry.bus = bus;
            return;
        }
    }
    AudioMixBus added = settings;
    added.bus = bus;
    buses.push_back(added);
}

AudioMix blend(const AudioMix& from, const AudioMix& to, float weight) {
    const float t = std::clamp(weight, 0.0F, 1.0F);
    AudioMix result;
    result.name = t >= 0.5F ? to.name : from.name;
    result.master_gain =
        from.master_gain + ((to.master_gain - from.master_gain) * t);
    for (const AudioMixBus& entry : from.buses) {
        const AudioMixBus* other = to.find(entry.bus);
        const AudioMixBus wanted =
            other != nullptr ? *other : AudioMixBus{entry.bus};
        AudioMixBus mixed;
        mixed.bus = entry.bus;
        mixed.gain = entry.gain + ((wanted.gain - entry.gain) * t);
        mixed.low_pass =
            entry.low_pass + ((wanted.low_pass - entry.low_pass) * t);
        mixed.reverb_send =
            entry.reverb_send + ((wanted.reverb_send - entry.reverb_send) * t);
        result.buses.push_back(mixed);
    }
    for (const AudioMixBus& entry : to.buses) {
        if (from.find(entry.bus) != nullptr) {
            continue;
        }
        const AudioMixBus rest{entry.bus};
        AudioMixBus mixed;
        mixed.bus = entry.bus;
        mixed.gain = rest.gain + ((entry.gain - rest.gain) * t);
        mixed.low_pass = rest.low_pass + ((entry.low_pass - rest.low_pass) * t);
        mixed.reverb_send =
            rest.reverb_send + ((entry.reverb_send - rest.reverb_send) * t);
        result.buses.push_back(mixed);
    }
    return result;
}

void AudioBus::set_gain(float gain) noexcept {
    settings_.gain = std::max(gain, 0.0F);
}

void AudioBus::set_low_pass(float cutoff) noexcept {
    settings_.low_pass = std::clamp(cutoff, 0.0F, 1.0F);
}

void AudioBus::set_reverb_send(float send) noexcept {
    settings_.reverb_send = std::clamp(send, 0.0F, 1.0F);
}

/**
 * Private state of an AudioWorld: stores, buses, voices, streams and the mixer.
 */
struct AudioWorld::Impl {
    AudioWorldConfig config{};
    AudioBackendKind backend{AudioBackendKind::Null};
    std::string diagnostic;

    SlotMap<ClipSlot, AudioClipTag> clips;
    SlotMap<ResourceSlot, AudioResourceTag> resources;
    SlotMap<AudioSource, AudioSourceTag> sources;
    SlotMap<AudioListener, AudioListenerTag> listeners;
    SlotMap<AudioZone, AudioZoneTag> zones;
    SlotMap<PlaybackSlot, AudioPlaybackTag> playbacks;

    std::vector<AudioBus> bus_storage;
    std::vector<AudioBusId> bus_ids;
    AudioBusId master{};
    AudioListenerHandle active{};

    std::vector<VoiceSlot> voices;
    std::vector<std::unique_ptr<StreamRing>> rings;
    std::vector<bool> ring_busy;
    std::vector<float> stream_scratch;
    std::uint32_t next_generation{1};

    AudioEnvironment default_environment{};
    AudioEnvironment environment{};
    AudioObstructionSettings obstruction{};
    std::vector<AudioObstructionQuery> queries;
    std::size_t query_cursor{};

    std::vector<std::pair<Guid, AudioClipHandle>> asset_clips;
    std::vector<std::pair<Guid, AudioResourceHandle>> asset_resources;
    std::vector<AudioPlaybackHandle> finished;
    std::vector<AudioPlaybackHandle> live;
    std::vector<AudioSourceHandle> source_handles;

    AudioStats stats{};
    float master_gain{1.0F};
    bool suspended{};
    bool buses_dirty{true};
    AudioReverb published_reverb{};
    AudioMix mix_from{};
    AudioMix mix_to{};
    AudioMix mix_now{};
    float mix_seconds{};
    float mix_elapsed{};
    bool mix_running{};

    std::unique_ptr<Mixer> mixer;
    std::unique_ptr<audio_driver::Device> device;

    /**
     * @brief Applies config defaults, opens the device if asked, and creates
     * the mixer, stream rings and builtin buses.
     * @param requested Configuration; zero or too-small fields are raised to
     * defaults.
     */
    explicit Impl(const AudioWorldConfig& requested) : config{requested} {
        if (config.sample_rate == 0) {
            config.sample_rate = audio_default_sample_rate;
        }
        if (config.voice_budget == 0) {
            config.voice_budget = audio_default_voice_budget;
        }
        if (config.command_capacity < 16) {
            config.command_capacity = 16;
        }
        backend = config.backend;
        if (backend == AudioBackendKind::Device) {
            open_device();
        }
        mixer = std::make_unique<Mixer>(
            MixerConfig{config.sample_rate, config.voice_budget, bus_capacity,
                        config.command_capacity, config.ramp_seconds});
        voices.resize(config.voice_budget);
        if (config.stream_buffer_frames < 1024) {
            config.stream_buffer_frames = 1024;
        }
        rings.reserve(config.stream_voices);
        for (std::uint32_t index = 0; index < config.stream_voices; ++index) {
            rings.push_back(std::make_unique<StreamRing>());
        }
        ring_busy.assign(config.stream_voices, false);
        stream_scratch.resize(
            static_cast<std::size_t>(config.stream_buffer_frames) * 2);
        for (const std::string_view name :
             {audio_buses::master, audio_buses::music, audio_buses::effects,
              audio_buses::ambient, audio_buses::ui}) {
            const AudioBusId id = add_bus(std::string{name});
            if (name == audio_buses::master) {
                master = id;
            }
        }
        environment = default_environment;
        if (device != nullptr) {
            start_device();
        }
    }

    /**
     * @brief Closes the audio device before the mixer is destroyed.
     */
    ~Impl() {
        device.reset();
    }

    /**
     * @brief Opens the configured output device, falling back to the default
     * device, then to the null backend with a diagnostic.
     */
    void open_device() {
        if (!audio_driver::device_available()) {
            diagnostic = "this build has no audio device backend";
            backend = AudioBackendKind::Null;
            return;
        }
        audio_driver::DeviceRequest request;
        request.sample_rate = config.sample_rate;
        request.name = config.device_name;
        request.callback = &Impl::render_trampoline;
        request.user = this;
        std::string problem;
        device = audio_driver::open_device(request, problem);
        if (device == nullptr && !config.device_name.empty()) {
            request.name.clear();
            device = audio_driver::open_device(request, problem);
        }
        if (device == nullptr) {
            diagnostic =
                problem.empty() ? "no audio device could be opened" : problem;
            backend = AudioBackendKind::Null;
            return;
        }
        config.sample_rate = device->sample_rate();
    }

    /**
     * @brief Marks the backend as Device once a device is open.
     */
    void start_device();

    /**
     * @brief Device callback that renders mixer output into the device buffer.
     * @param user The Impl that owns the mixer.
     * @param output Interleaved output samples.
     * @param frames Number of frames requested.
     */
    static void render_trampoline(void* user, float* output,
                                  std::uint32_t frames) {
        auto* self = static_cast<Impl*>(user);
        if (self == nullptr || self->mixer == nullptr) {
            return;
        }
        static_cast<void>(self->mixer->render(std::span<float>{
            output, static_cast<std::size_t>(frames) * audio_channel_count}));
    }

    /**
     * @brief Creates a bus, or returns the existing one with the same name.
     * @param name Bus name, hashed to its id.
     * @return The bus id.
     * @throws std::runtime_error When the bus capacity is exhausted.
     */
    [[nodiscard]] AudioBusId add_bus(std::string name) {
        const AudioBusId id = audio_bus_id(name);
        for (const AudioBus& existing : bus_storage) {
            if (existing.id() == id) {
                return id;
            }
        }
        if (bus_storage.size() >= bus_capacity) {
            throw std::runtime_error{"the audio world is out of mix buses"};
        }
        bus_storage.emplace_back(id, std::move(name));
        bus_ids.push_back(id);
        buses_dirty = true;
        return id;
    }

    /**
     * @brief Looks up a bus by name.
     * @param name Bus name.
     * @return The bus id, or an empty id when absent.
     */
    [[nodiscard]] AudioBusId find_bus(std::string_view name) const noexcept {
        const AudioBusId id = audio_bus_id(name);
        for (const AudioBus& entry : bus_storage) {
            if (entry.id() == id) {
                return id;
            }
        }
        return {};
    }

    /**
     * @brief Mixer index of a bus.
     * @param id Bus id.
     * @return The index, or 0 when the bus is unknown.
     */
    [[nodiscard]] std::uint32_t bus_index(AudioBusId id) const noexcept {
        for (std::size_t index = 0; index < bus_storage.size(); ++index) {
            if (bus_storage[index].id() == id) {
                return static_cast<std::uint32_t>(index);
            }
        }
        return 0;
    }

    /**
     * @brief Finds a bus object by id.
     * @param id Bus id.
     * @return The bus, or nullptr when absent.
     */
    [[nodiscard]] AudioBus* find_bus_storage(AudioBusId id) noexcept {
        for (AudioBus& bus : bus_storage) {
            if (bus.id() == id) {
                return &bus;
            }
        }
        return nullptr;
    }

    /**
     * @brief Decoded clip data behind a handle.
     * @param handle Clip handle.
     * @return The clip, or nullptr for an unknown or streaming clip.
     */
    [[nodiscard]] const AudioClip* clip_pointer(AudioClipHandle handle) const {
        const ClipSlot* slot = clips.find(handle);
        return slot == nullptr ? nullptr : slot->clip.get();
    }

    /**
     * @brief Clip slot behind a handle.
     * @param handle Clip handle.
     * @return The slot, or nullptr when unknown.
     */
    [[nodiscard]] const ClipSlot* clip_slot(AudioClipHandle handle) const {
        return clips.find(handle);
    }

    /**
     * @brief Reserves a free stream ring.
     * @return The ring index, or the ring count when none is free.
     */
    [[nodiscard]] std::size_t claim_ring() {
        for (std::size_t index = 0; index < ring_busy.size(); ++index) {
            if (!ring_busy[index]) {
                ring_busy[index] = true;
                return index;
            }
        }
        return ring_busy.size();
    }

    /**
     * @brief Marks the stream ring as free again.
     * @param ring Ring to release.
     */
    void return_ring(const StreamRing* ring) {
        for (std::size_t index = 0; index < rings.size(); ++index) {
            if (rings[index].get() == ring) {
                ring_busy[index] = false;
                return;
            }
        }
    }

    /**
     * @brief Fills the playback's stream ring from its decoder, looping or
     * marking it exhausted at the end.
     * @param playback Playback that owns the ring.
     */
    void pump(PlaybackSlot& playback) {
        if (!playback.has_ring || playback.stream == nullptr ||
            playback.ring >= rings.size()) {
            return;
        }
        StreamRing& ring = *rings[playback.ring];
        const std::uint32_t channels = ring.channels();
        while (true) {
            const std::size_t room = ring.writable_frames();
            if (room == 0) {
                break;
            }
            const std::size_t wanted =
                std::min(room, stream_scratch.size() / channels);
            if (wanted == 0) {
                break;
            }
            const std::span<float> block{stream_scratch.data(),
                                         wanted * channels};
            const std::size_t read = playback.stream->read(block);
            if (read > 0) {
                ring.write(block.first(read * channels));
            }
            if (read < wanted) {
                if (playback.looping) {
                    playback.stream->seek(0);
                    if (read == 0) {
                        break;
                    }
                    continue;
                }
                ring.set_exhausted(true);
                break;
            }
        }
    }

    /**
     * @brief Counts one more voice using the clip.
     * @param handle Clip handle.
     */
    void retain(AudioClipHandle handle) {
        if (ClipSlot* slot = clips.find(handle); slot != nullptr) {
            ++slot->outstanding;
        }
    }

    /**
     * @brief Drops one voice's use of the clip and erases the clip if it was
     * destroyed and is now unused.
     * @param handle Clip handle.
     */
    void release(AudioClipHandle handle) {
        ClipSlot* slot = clips.find(handle);
        if (slot == nullptr) {
            return;
        }
        if (slot->outstanding > 0) {
            --slot->outstanding;
        }
        if (slot->doomed && slot->outstanding == 0) {
            clips.erase(handle);
        }
    }

    /**
     * @brief Chooses the clip a resource plays.
     * @param handle Resource handle.
     * @param selection Receives the chosen entry and its variation.
     * @return The clip, or an empty handle when the resource has none or
     * nothing was selected.
     */
    [[nodiscard]] AudioClipHandle clip_of(AudioResourceHandle handle,
                                          AudioSelection& selection) {
        ResourceSlot* slot = resources.find(handle);
        if (slot == nullptr || slot->clips.empty()) {
            return {};
        }
        if (slot->single) {
            selection = AudioSelection{0, 1.0F, 1.0F};
            return slot->clips.front();
        }
        selection = slot->selector.select(slot->asset);
        if (!selection.valid() || selection.entry >= slot->clips.size()) {
            return {};
        }
        return slot->clips[selection.entry];
    }

    /**
     * @brief Submits a command to the mixer and counts it as dropped when the
     * queue is full.
     * @param command Command to submit.
     */
    void push(const MixerCommand& command) {
        if (!mixer->submit(command)) {
            ++stats.dropped_commands;
        }
    }

    /**
     * @brief Stops the playback's mixer voice and frees the voice slot.
     * @param playback Playback whose voice to stop.
     */
    void stop_voice(PlaybackSlot& playback) {
        if (!playback.has_voice) {
            return;
        }
        MixerCommand command;
        command.kind = MixerCommandKind::Stop;
        command.voice = playback.voice;
        command.generation = playback.generation;
        push(command);
        if (playback.voice < voices.size()) {
            voices[playback.voice].used = false;
            voices[playback.voice].owner = AudioPlaybackHandle{};
        }
        playback.has_voice = false;
    }

    /**
     * @brief Starts a mixer voice for a playback, opening a stream ring when
     * the clip streams.
     * @param playback Playback to start.
     * @param handle Handle of that playback, recorded as voice owner.
     * @param voice Free voice index to use.
     * @return False when the clip is missing or no stream could be opened.
     */
    bool start_voice(PlaybackSlot& playback, AudioPlaybackHandle handle,
                     std::uint32_t voice) {
        const ClipSlot* slot = clip_slot(playback.clip);
        if (slot == nullptr) {
            return false;
        }
        const AudioClip* clip = slot->clip.get();
        StreamRing* ring = nullptr;
        if (slot->streaming) {
            if (!open_stream_for(playback, *slot)) {
                return false;
            }
            ring = rings[playback.ring].get();
        } else if (clip == nullptr) {
            return false;
        }
        playback.voice = voice;
        playback.generation = next_generation++;
        playback.has_voice = true;
        playback.virtualized = false;
        voices[voice].used = true;
        voices[voice].owner = handle;

        MixerCommand command;
        command.kind = MixerCommandKind::Start;
        command.voice = voice;
        command.generation = playback.generation;
        command.bus = bus_index(playback.bus);
        command.clip = clip;
        command.ring = ring;
        command.source_rate =
            clip != nullptr ? clip->sample_rate() : slot->info.sample_rate;
        command.looping = playback.looping;
        command.start_frame = playback.start.value;
        command.offset = static_cast<std::int64_t>(playback.position);
        command.parameters = playback.parameters;
        if (clip != nullptr) {
            retain(playback.clip);
        }
        push(command);
        return true;
    }

    /**
     * @brief Opens a decoder and ring for a streaming playback and primes the
     * ring.
     * @param playback Playback to attach the stream to.
     * @param slot Streaming clip slot.
     * @return False when the playback already has a ring, none is free, or the
     * file cannot be opened.
     */
    [[nodiscard]] bool open_stream_for(PlaybackSlot& playback,
                                       const ClipSlot& slot) {
        if (playback.has_ring) {
            return false;
        }
        const std::size_t index = claim_ring();
        if (index >= rings.size()) {
            return false;
        }
        try {
            playback.stream = open_audio_stream(slot.path);
        } catch (const std::exception&) {
            ring_busy[index] = false;
            return false;
        }
        playback.stream->seek(static_cast<std::int64_t>(playback.position));
        playback.ring = index;
        playback.has_ring = true;
        rings[index]->configure(StreamShape{playback.stream->info().channels,
                                            config.stream_buffer_frames});
        pump(playback);
        return true;
    }

    /**
     * @brief Detaches and destroys the playback's stream.
     * @param playback Playback to detach.
     */
    void forget_stream(PlaybackSlot& playback) {
        playback.has_ring = false;
        playback.stream.reset();
    }

    /**
     * @brief Sends every bus's settings to the mixer, combined with the active
     * mix overlay and environment damping.
     */
    void publish_buses() {
        for (std::size_t index = 0; index < bus_storage.size(); ++index) {
            MixerCommand command;
            command.kind = MixerCommandKind::Bus;
            command.bus = static_cast<std::uint32_t>(index);
            command.bus_settings = bus_storage[index].settings();
            if (const AudioMixBus* overlay =
                    mix_now.find(bus_storage[index].id());
                overlay != nullptr) {
                command.bus_settings.gain *= std::max(overlay->gain, 0.0F);
                command.bus_settings.low_pass =
                    std::min(command.bus_settings.low_pass,
                             std::clamp(overlay->low_pass, 0.0F, 1.0F));
                command.bus_settings.reverb_send = std::clamp(
                    command.bus_settings.reverb_send + overlay->reverb_send,
                    0.0F, 1.0F);
            }
            if (bus_storage[index].id() != master) {
                command.bus_settings.low_pass =
                    std::min(command.bus_settings.low_pass,
                             1.0F - environment.high_frequency_damping);
            }
            push(command);
        }
        buses_dirty = false;
    }

    /**
     * @brief Advances the running mix blend and marks buses dirty.
     * @param delta Elapsed seconds.
     */
    void advance_mix(float delta) {
        if (!mix_running) {
            return;
        }
        mix_elapsed += delta;
        const float weight =
            mix_seconds <= 0.0F
                ? 1.0F
                : std::clamp(mix_elapsed / mix_seconds, 0.0F, 1.0F);
        mix_now = blend(mix_from, mix_to, weight);
        buses_dirty = true;
        if (weight >= 1.0F) {
            mix_now = mix_to;
            mix_running = false;
        }
    }

    /**
     * @brief Master gain of the current mix.
     * @return Non-negative gain.
     */
    [[nodiscard]] float mix_master() const noexcept {
        return std::max(mix_now.master_gain, 0.0F);
    }

    /**
     * @brief Sends the environment's reverb to the mixer when it changed.
     */
    void publish_reverb() {
        AudioReverb wanted = environment.reverb;
        if (wanted == published_reverb) {
            return;
        }
        published_reverb = wanted;
        MixerCommand command;
        command.kind = MixerCommandKind::Reverb;
        command.reverb = wanted;
        push(command);
    }

    /**
     * @brief Blends the zones around the listener into a target environment and
     * smooths the current one toward it.
     * @param delta Elapsed seconds.
     * @param listener_position Listener world position.
     */
    void evaluate_environment(float delta, Vec3 listener_position) {
        AudioEnvironment target = default_environment;
        std::vector<std::pair<std::int32_t, float>> ordered;
        float transition = 0.0F;
        std::int32_t exclusive_priority = 0;
        bool has_exclusive = false;
        for (const AudioZoneHandle handle : zones.handles()) {
            const AudioZone& zone = zones.at(handle);
            if (!zone.enabled() || !zone.settings().exclusive) {
                continue;
            }
            const float weight = zone.weight_at(listener_position);
            if (weight <= 0.0F) {
                continue;
            }
            if (!has_exclusive ||
                zone.settings().priority > exclusive_priority) {
                has_exclusive = true;
                exclusive_priority = zone.settings().priority;
            }
        }
        std::vector<AudioZoneHandle> handles{zones.handles().begin(),
                                             zones.handles().end()};
        std::ranges::sort(handles, [this](AudioZoneHandle a,
                                          AudioZoneHandle b) {
            const AudioZone& first = zones.at(a);
            const AudioZone& second = zones.at(b);
            if (first.settings().priority != second.settings().priority) {
                return first.settings().priority < second.settings().priority;
            }
            if (a.index != b.index) {
                return a.index < b.index;
            }
            return a.generation < b.generation;
        });
        for (const AudioZoneHandle handle : handles) {
            const AudioZone& zone = zones.at(handle);
            if (!zone.enabled()) {
                continue;
            }
            if (has_exclusive && !zone.settings().exclusive &&
                exclusive_priority > zone.settings().priority) {
                continue;
            }
            const float weight = zone.weight_at(listener_position);
            if (weight <= 0.0F) {
                continue;
            }
            target = blend(target, zone.settings().environment, weight);
            transition =
                std::max(transition, zone.settings().transition_seconds);
        }
        const float previous_damping = environment.high_frequency_damping;
        const Ramp ramp{delta, transition};
        environment.reverb.send =
            smoothed(environment.reverb.send, target.reverb.send, ramp);
        environment.reverb.decay_seconds =
            smoothed(environment.reverb.decay_seconds,
                     target.reverb.decay_seconds, ramp);
        environment.reverb.damping =
            smoothed(environment.reverb.damping, target.reverb.damping, ramp);
        environment.high_frequency_damping =
            smoothed(environment.high_frequency_damping,
                     target.high_frequency_damping, ramp);
        environment.ambient_gain =
            smoothed(environment.ambient_gain, target.ambient_gain, ramp);
        if (std::fabs(previous_damping - environment.high_frequency_damping) >
            1e-4F) {
            buses_dirty = true;
        }
    }

    /**
     * @brief Updates a source's velocity from its movement, or keeps a supplied
     * velocity for this frame.
     * @param source Source to update.
     * @param delta Elapsed seconds.
     */
    void refresh_velocity(AudioSource& source, float delta) {
        if (source.velocity_supplied_) {
            source.velocity_supplied_ = false;
            source.previous_transform_ = source.transform_;
            source.has_previous_ = true;
            return;
        }
        if (source.has_previous_ && delta > 0.0F) {
            source.velocity_ =
                (source.transform_.origin - source.previous_transform_.origin) /
                delta;
        } else {
            source.velocity_ = Vec3{};
        }
        source.previous_transform_ = source.transform_;
        source.has_previous_ = true;
    }

    /**
     * @brief Updates a listener's velocity from its movement, or keeps a
     * supplied velocity for this frame.
     * @param listener Listener to update.
     * @param delta Elapsed seconds.
     */
    void refresh_velocity(AudioListener& listener, float delta) {
        if (listener.velocity_supplied_) {
            listener.velocity_supplied_ = false;
            listener.previous_transform_ = listener.transform_;
            listener.has_previous_ = true;
            return;
        }
        if (listener.has_previous_ && delta > 0.0F) {
            listener.velocity_ = (listener.transform_.origin -
                                  listener.previous_transform_.origin) /
                                 delta;
        } else {
            listener.velocity_ = Vec3{};
        }
        listener.previous_transform_ = listener.transform_;
        listener.has_previous_ = true;
    }

    /**
     * @brief The active listener.
     * @return The listener, or nullptr when none is active.
     */
    [[nodiscard]] const AudioListener* current_listener() const noexcept {
        return listeners.find(active);
    }

    /**
     * @brief Handles mixer events: releases clips and rings and frees voices,
     * flagging finished playbacks.
     */
    void drain_events() {
        MixerEvent event;
        while (mixer->take_event(event)) {
            if (event.clip != nullptr) {
                for (const AudioClipHandle handle : clips.handles()) {
                    if (clip_pointer(handle) == event.clip) {
                        release(handle);
                        break;
                    }
                }
            }
            if (event.ring != nullptr) {
                return_ring(event.ring);
            }
            if (event.voice >= voices.size()) {
                continue;
            }
            const AudioPlaybackHandle owner = voices[event.voice].owner;
            PlaybackSlot* playback = playbacks.find(owner);
            if (playback == nullptr ||
                playback->generation != event.generation) {
                continue;
            }
            voices[event.voice].used = false;
            voices[event.voice].owner = AudioPlaybackHandle{};
            playback->has_voice = false;
            if (event.ring != nullptr) {
                forget_stream(*playback);
            }
            if (event.kind == MixerEventKind::Finished) {
                playback->finished = true;
            }
        }
    }

    /**
     * @brief Destroys finished playbacks, records them in finished, and
     * rebuilds the ordered live list.
     */
    void reap() {
        finished.clear();
        std::vector<AudioPlaybackHandle> doomed;
        for (const AudioPlaybackHandle handle : playbacks.handles()) {
            const PlaybackSlot& playback = playbacks.at(handle);
            if (playback.finished) {
                doomed.push_back(handle);
            }
        }
        for (const AudioPlaybackHandle handle : doomed) {
            PlaybackSlot& playback = playbacks.at(handle);
            stop_voice(playback);
            playback.stream.reset();
            playback.has_ring = false;
            release(playback.clip);
            finished.push_back(handle);
            playbacks.erase(handle);
        }
        live.assign(playbacks.handles().begin(), playbacks.handles().end());
        std::ranges::sort(live,
                          [](AudioPlaybackHandle a, AudioPlaybackHandle b) {
                              if (a.index != b.index) {
                                  return a.index < b.index;
                              }
                              return a.generation < b.generation;
                          });
    }

    /**
     * @brief Picks the audible obstruction-enabled sources to test this frame,
     * rotating through them within the query budget.
     * @param listener_position Listener world position.
     */
    void schedule_queries(Vec3 listener_position) {
        queries.clear();
        if (!obstruction.enabled) {
            return;
        }
        std::vector<std::pair<float, AudioSourceHandle>> candidates;
        for (const AudioSourceHandle handle : sources.handles()) {
            const AudioSource& source = sources.at(handle);
            if (!source.enabled_ || !source.spatial_ ||
                !source.occlusion_enabled_) {
                continue;
            }
            float audibility = 0.0F;
            for (const AudioPlaybackHandle playback_handle : live) {
                const PlaybackSlot& playback = playbacks.at(playback_handle);
                if (playback.source == handle) {
                    audibility = std::max(audibility, playback.audibility);
                }
            }
            if (audibility <= minimum_audible_gain) {
                continue;
            }
            const float distance =
                length(source.transform_.origin - listener_position);
            if (distance > obstruction.maximum_distance) {
                continue;
            }
            const float score =
                audibility + static_cast<float>(source.priority_) * 0.01F;
            candidates.emplace_back(score, handle);
        }
        std::ranges::sort(candidates, [](const auto& a, const auto& b) {
            if (a.first != b.first) {
                return a.first > b.first;
            }
            if (a.second.index != b.second.index) {
                return a.second.index < b.second.index;
            }
            return a.second.generation < b.second.generation;
        });
        if (candidates.empty()) {
            query_cursor = 0;
            return;
        }
        const std::size_t budget = std::min<std::size_t>(
            obstruction.queries_per_frame, candidates.size());
        for (std::size_t offset = 0; offset < budget; ++offset) {
            const std::size_t index =
                (query_cursor + offset) % candidates.size();
            const AudioSourceHandle handle = candidates[index].second;
            queries.push_back(
                AudioObstructionQuery{handle, listener_position,
                                      sources.at(handle).transform_.origin});
        }
        query_cursor = (query_cursor + budget) % candidates.size();
        stats.obstruction_queries = queries.size();
    }
};

void AudioWorld::Impl::start_device() {
    if (device == nullptr) {
        return;
    }
    backend = AudioBackendKind::Device;
}

AudioWorld::AudioWorld() : AudioWorld{AudioWorldConfig{}} {}

AudioWorld::AudioWorld(const AudioWorldConfig& config)
    : impl_{std::make_unique<Impl>(config)} {}

AudioWorld::~AudioWorld() = default;

AudioWorld::AudioWorld(AudioWorld&&) noexcept = default;

AudioWorld& AudioWorld::operator=(AudioWorld&&) noexcept = default;

const AudioWorldConfig& AudioWorld::config() const noexcept {
    return impl_->config;
}

AudioBackendKind AudioWorld::backend() const noexcept {
    return impl_->backend;
}

const std::string& AudioWorld::diagnostic() const noexcept {
    return impl_->diagnostic;
}

std::uint32_t AudioWorld::sample_rate() const noexcept {
    return impl_->config.sample_rate;
}

AudioFrames AudioWorld::clock() const noexcept {
    return AudioFrames{impl_->mixer->clock()};
}

const AudioStats& AudioWorld::stats() const noexcept {
    return impl_->stats;
}

AudioClipHandle AudioWorld::add_clip(AudioClip clip) {
    ClipSlot slot;
    slot.info = clip.info();
    slot.clip = std::make_shared<AudioClip>(std::move(clip));
    slot.info.frames = slot.clip->frames();
    return impl_->clips.emplace(std::move(slot));
}

AudioClipHandle AudioWorld::add_streaming_clip(std::filesystem::path path) {
    const std::unique_ptr<AudioStream> stream = open_audio_stream(path);
    ClipSlot slot;
    slot.info = stream->info();
    slot.info.policy = AudioStreamPolicy::Stream;
    slot.path = std::move(path);
    slot.streaming = true;
    return impl_->clips.emplace(std::move(slot));
}

bool AudioWorld::clip_streams(AudioClipHandle handle) const noexcept {
    const ClipSlot* slot = impl_->clips.find(handle);
    return slot != nullptr && slot->streaming;
}

bool AudioWorld::has_clip(AudioClipHandle handle) const noexcept {
    const ClipSlot* slot = impl_->clips.find(handle);
    return slot != nullptr && !slot->doomed;
}

const AudioClipInfo& AudioWorld::clip_info(AudioClipHandle handle) const {
    const ClipSlot* slot = impl_->clips.find(handle);
    if (slot == nullptr) {
        throw std::out_of_range{"no audio clip for this handle"};
    }
    return slot->info;
}

void AudioWorld::destroy_clip(AudioClipHandle handle) {
    ClipSlot* slot = impl_->clips.find(handle);
    if (slot == nullptr) {
        return;
    }
    for (const AudioPlaybackHandle playback : impl_->playbacks.handles()) {
        if (impl_->playbacks.at(playback).clip == handle) {
            stop(playback);
        }
    }
    slot->doomed = true;
    if (slot->outstanding == 0) {
        impl_->clips.erase(handle);
    }
}

std::span<const AudioClipHandle> AudioWorld::clips() const noexcept {
    return impl_->clips.handles();
}

AudioResourceHandle
AudioWorld::add_resource(AudioResourceAsset asset,
                         std::span<const AudioClipHandle> clips) {
    ResourceSlot slot;
    slot.asset = std::move(asset);
    slot.clips.assign(clips.begin(), clips.end());
    slot.clips.resize(slot.asset.entries.size());
    slot.selector = AudioSelector{0x243F6A8885A308D3ull};
    return impl_->resources.emplace(std::move(slot));
}

AudioResourceHandle AudioWorld::add_clip_resource(AudioClipHandle clip) {
    ResourceSlot slot;
    slot.single = true;
    slot.clips.push_back(clip);
    AudioResourceEntry entry;
    slot.asset.entries.push_back(entry);
    return impl_->resources.emplace(std::move(slot));
}

bool AudioWorld::has_resource(AudioResourceHandle handle) const noexcept {
    return impl_->resources.contains(handle);
}

void AudioWorld::destroy_resource(AudioResourceHandle handle) {
    if (impl_->resources.contains(handle)) {
        impl_->resources.erase(handle);
    }
}

std::span<const AudioResourceHandle> AudioWorld::resources() const noexcept {
    return impl_->resources.handles();
}

AudioClipHandle AudioWorld::resource_clip(AudioResourceHandle handle) const {
    const ResourceSlot* slot = impl_->resources.find(handle);
    if (slot == nullptr || slot->clips.empty()) {
        return {};
    }
    return slot->clips.front();
}

AudioClipHandle AudioWorld::find_asset_clip(Guid asset) const noexcept {
    for (const std::pair<Guid, AudioClipHandle>& entry : impl_->asset_clips) {
        if (entry.first == asset && impl_->clips.contains(entry.second)) {
            return entry.second;
        }
    }
    return {};
}

void AudioWorld::bind_asset_clip(Guid asset, AudioClipHandle handle) {
    for (std::pair<Guid, AudioClipHandle>& entry : impl_->asset_clips) {
        if (entry.first == asset) {
            entry.second = handle;
            return;
        }
    }
    impl_->asset_clips.emplace_back(asset, handle);
}

AudioResourceHandle AudioWorld::find_asset_resource(Guid asset) const noexcept {
    for (const std::pair<Guid, AudioResourceHandle>& entry :
         impl_->asset_resources) {
        if (entry.first == asset && impl_->resources.contains(entry.second)) {
            return entry.second;
        }
    }
    return {};
}

void AudioWorld::bind_asset_resource(Guid asset, AudioResourceHandle handle) {
    for (std::pair<Guid, AudioResourceHandle>& entry : impl_->asset_resources) {
        if (entry.first == asset) {
            entry.second = handle;
            return;
        }
    }
    impl_->asset_resources.emplace_back(asset, handle);
}

AudioBusId AudioWorld::create_bus(std::string name) {
    return impl_->add_bus(std::move(name));
}

AudioBusId AudioWorld::find_bus(std::string_view name) const noexcept {
    const AudioBusId id = audio_bus_id(name);
    for (const AudioBus& bus : impl_->bus_storage) {
        if (bus.id() == id) {
            return id;
        }
    }
    return {};
}

bool AudioWorld::has_bus(AudioBusId id) const noexcept {
    return std::ranges::any_of(impl_->bus_storage, [id](const AudioBus& bus) {
        return bus.id() == id;
    });
}

AudioBus& AudioWorld::bus(AudioBusId id) {
    AudioBus* found = impl_->find_bus_storage(id);
    if (found == nullptr) {
        throw std::out_of_range{"no audio bus with this identifier"};
    }
    impl_->buses_dirty = true;
    return *found;
}

const AudioBus& AudioWorld::bus(AudioBusId id) const {
    for (const AudioBus& entry : impl_->bus_storage) {
        if (entry.id() == id) {
            return entry;
        }
    }
    throw std::out_of_range{"no audio bus with this identifier"};
}

std::span<const AudioBusId> AudioWorld::buses() const noexcept {
    return impl_->bus_ids;
}

AudioBusId AudioWorld::master_bus() const noexcept {
    return impl_->master;
}

AudioSourceHandle AudioWorld::create_source() {
    AudioSource source;
    source.bus_ = impl_->find_bus(audio_buses::effects);
    if (!source.bus_.valid()) {
        source.bus_ = impl_->master;
    }
    return impl_->sources.emplace(source);
}

bool AudioWorld::has_source(AudioSourceHandle handle) const noexcept {
    return impl_->sources.contains(handle);
}

AudioSource& AudioWorld::source(AudioSourceHandle handle) {
    return impl_->sources.at(handle);
}

const AudioSource& AudioWorld::source(AudioSourceHandle handle) const {
    return impl_->sources.at(handle);
}

void AudioWorld::destroy_source(AudioSourceHandle handle) {
    if (!impl_->sources.contains(handle)) {
        return;
    }
    stop_source(handle);
    impl_->sources.erase(handle);
}

std::span<const AudioSourceHandle> AudioWorld::sources() const noexcept {
    return impl_->sources.handles();
}

AudioListenerHandle AudioWorld::create_listener() {
    const AudioListenerHandle handle = impl_->listeners.emplace();
    if (!impl_->active.valid()) {
        impl_->active = handle;
    }
    return handle;
}

bool AudioWorld::has_listener(AudioListenerHandle handle) const noexcept {
    return impl_->listeners.contains(handle);
}

AudioListener& AudioWorld::listener(AudioListenerHandle handle) {
    return impl_->listeners.at(handle);
}

const AudioListener& AudioWorld::listener(AudioListenerHandle handle) const {
    return impl_->listeners.at(handle);
}

void AudioWorld::destroy_listener(AudioListenerHandle handle) {
    if (!impl_->listeners.contains(handle)) {
        return;
    }
    impl_->listeners.erase(handle);
    if (impl_->active == handle) {
        impl_->active = impl_->listeners.handles().empty()
                            ? AudioListenerHandle{}
                            : impl_->listeners.handles().front();
    }
}

std::span<const AudioListenerHandle> AudioWorld::listeners() const noexcept {
    return impl_->listeners.handles();
}

void AudioWorld::set_active_listener(AudioListenerHandle handle) {
    if (handle.valid() && !impl_->listeners.contains(handle)) {
        throw std::out_of_range{"no audio listener for this handle"};
    }
    impl_->active = handle;
}

AudioListenerHandle AudioWorld::active_listener() const noexcept {
    return impl_->active;
}

const AudioListener* AudioWorld::find_active_listener() const noexcept {
    return impl_->current_listener();
}

AudioZoneHandle AudioWorld::create_zone() {
    return impl_->zones.emplace();
}

bool AudioWorld::has_zone(AudioZoneHandle handle) const noexcept {
    return impl_->zones.contains(handle);
}

AudioZone& AudioWorld::zone(AudioZoneHandle handle) {
    return impl_->zones.at(handle);
}

const AudioZone& AudioWorld::zone(AudioZoneHandle handle) const {
    return impl_->zones.at(handle);
}

void AudioWorld::destroy_zone(AudioZoneHandle handle) {
    if (impl_->zones.contains(handle)) {
        impl_->zones.erase(handle);
    }
}

std::span<const AudioZoneHandle> AudioWorld::zones() const noexcept {
    return impl_->zones.handles();
}

void AudioWorld::set_default_environment(const AudioEnvironment& environment) {
    impl_->default_environment = environment;
}

const AudioEnvironment& AudioWorld::default_environment() const noexcept {
    return impl_->default_environment;
}

const AudioEnvironment& AudioWorld::environment() const noexcept {
    return impl_->environment;
}

void AudioWorld::reset_environment() {
    impl_->environment = impl_->default_environment;
    impl_->buses_dirty = true;
}

AudioObstructionSettings& AudioWorld::obstruction_settings() noexcept {
    return impl_->obstruction;
}

const AudioObstructionSettings&
AudioWorld::obstruction_settings() const noexcept {
    return impl_->obstruction;
}

std::span<const AudioObstructionQuery>
AudioWorld::obstruction_queries() const noexcept {
    return impl_->queries;
}

void AudioWorld::set_obstruction(AudioSourceHandle handle, float obstruction) {
    if (AudioSource* found = impl_->sources.find(handle); found != nullptr) {
        found->set_obstruction(obstruction);
    }
}

AudioPlaybackHandle AudioWorld::play(AudioSourceHandle handle) {
    return play_scheduled(handle, AudioFrames{});
}

AudioPlaybackHandle AudioWorld::play_scheduled(AudioSourceHandle handle,
                                               AudioFrames start) {
    AudioSource* source = impl_->sources.find(handle);
    if (source == nullptr || !source->enabled_) {
        return {};
    }
    AudioSelection selection{};
    const AudioClipHandle clip = impl_->clip_of(source->resource_, selection);
    if (!clip.valid() || impl_->clip_slot(clip) == nullptr) {
        return {};
    }
    PlaybackSlot playback;
    playback.source = handle;
    playback.clip = clip;
    playback.bus = source->bus_.valid() ? source->bus_ : impl_->master;
    playback.looping = source->looping_;
    playback.spatial = source->spatial_;
    playback.doppler = source->doppler_;
    playback.doppler_scale = source->doppler_scale_;
    playback.gain = source->gain_ * selection.gain;
    playback.pitch = source->pitch_ * selection.pitch;
    playback.priority = source->priority_;
    playback.reverb_send = source->reverb_send_;
    playback.attenuation = source->attenuation_;
    playback.cone = source->cone_;
    playback.transform = source->transform_;
    playback.start = start;
    impl_->retain(clip);
    return impl_->playbacks.emplace(std::move(playback));
}

AudioPlaybackHandle AudioWorld::play_one_shot(const AudioOneShot& shot) {
    AudioSelection selection{};
    const AudioClipHandle clip = impl_->clip_of(shot.resource, selection);
    if (!clip.valid() || impl_->clip_slot(clip) == nullptr) {
        return {};
    }
    PlaybackSlot playback;
    playback.clip = clip;
    playback.bus = shot.bus.valid() ? shot.bus : impl_->master;
    playback.one_shot = true;
    playback.spatial = shot.spatial;
    playback.gain = std::max(shot.gain, 0.0F) * selection.gain;
    playback.pitch = std::clamp(shot.pitch, 0.01F, 8.0F) * selection.pitch;
    playback.priority = shot.priority;
    playback.reverb_send = std::clamp(shot.reverb_send, 0.0F, 1.0F);
    playback.attenuation = shot.attenuation;
    playback.transform.origin = shot.position;
    playback.velocity = shot.velocity;
    impl_->retain(clip);
    return impl_->playbacks.emplace(std::move(playback));
}

void AudioWorld::pause(AudioPlaybackHandle handle) {
    PlaybackSlot* playback = impl_->playbacks.find(handle);
    if (playback == nullptr || playback->paused) {
        return;
    }
    playback->paused = true;
    if (playback->has_voice) {
        MixerCommand command;
        command.kind = MixerCommandKind::Pause;
        command.voice = playback->voice;
        command.generation = playback->generation;
        impl_->push(command);
    }
}

void AudioWorld::resume(AudioPlaybackHandle handle) {
    PlaybackSlot* playback = impl_->playbacks.find(handle);
    if (playback == nullptr || !playback->paused) {
        return;
    }
    playback->paused = false;
    if (playback->has_voice) {
        MixerCommand command;
        command.kind = MixerCommandKind::Resume;
        command.voice = playback->voice;
        command.generation = playback->generation;
        impl_->push(command);
    }
}

void AudioWorld::stop(AudioPlaybackHandle handle) {
    PlaybackSlot* playback = impl_->playbacks.find(handle);
    if (playback == nullptr) {
        return;
    }
    playback->finished = true;
}

void AudioWorld::stop_source(AudioSourceHandle handle) {
    for (const AudioPlaybackHandle playback : impl_->playbacks.handles()) {
        if (impl_->playbacks.at(playback).source == handle) {
            stop(playback);
        }
    }
}

void AudioWorld::stop_all() {
    for (const AudioPlaybackHandle playback : impl_->playbacks.handles()) {
        stop(playback);
    }
}

AudioPlaybackStatus
AudioWorld::status(AudioPlaybackHandle handle) const noexcept {
    const PlaybackSlot* playback = impl_->playbacks.find(handle);
    AudioPlaybackStatus result;
    if (playback == nullptr) {
        result.state =
            std::ranges::find(impl_->finished, handle) != impl_->finished.end()
                ? AudioPlaybackState::Finished
                : AudioPlaybackState::Invalid;
        return result;
    }
    if (playback->finished) {
        result.state = AudioPlaybackState::Finished;
    } else if (playback->paused) {
        result.state = AudioPlaybackState::Paused;
    } else {
        result.state = AudioPlaybackState::Playing;
    }
    result.virtualized = playback->virtualized;
    result.position =
        AudioFrames{static_cast<std::int64_t>(playback->position)};
    return result;
}

std::span<const AudioPlaybackHandle> AudioWorld::playbacks() const noexcept {
    return impl_->playbacks.handles();
}

std::span<const AudioPlaybackHandle> AudioWorld::finished() const noexcept {
    return impl_->finished;
}

void AudioWorld::set_mix(const AudioMix& mix, float seconds) {
    impl_->mix_from = impl_->mix_now;
    impl_->mix_to = mix;
    impl_->mix_seconds = std::max(seconds, 0.0F);
    impl_->mix_elapsed = 0.0F;
    impl_->mix_running = true;
    if (impl_->mix_seconds <= 0.0F) {
        impl_->mix_now = impl_->mix_to;
        impl_->mix_running = false;
        impl_->buses_dirty = true;
    }
}

void AudioWorld::clear_mix(float seconds) {
    AudioMix rest;
    for (const AudioMixBus& entry : impl_->mix_now.buses) {
        rest.set(entry.bus, AudioMixBus{entry.bus});
    }
    set_mix(rest, seconds);
}

const AudioMix& AudioWorld::mix() const noexcept {
    return impl_->mix_now;
}

const AudioMix& AudioWorld::target_mix() const noexcept {
    return impl_->mix_to;
}

bool AudioWorld::mixing() const noexcept {
    return impl_->mix_running;
}

void AudioWorld::set_master_gain(float gain) {
    impl_->master_gain = std::max(gain, 0.0F);
}

float AudioWorld::master_gain() const noexcept {
    return impl_->master_gain;
}

void AudioWorld::set_suspended(bool suspended) {
    impl_->suspended = suspended;
}

bool AudioWorld::suspended() const noexcept {
    return impl_->suspended;
}

void AudioWorld::update(float delta_seconds) {
    Impl& state = *impl_;
    const float delta = std::max(delta_seconds, 0.0F);

    state.drain_events();
    state.reap();

    for (const AudioSourceHandle handle : state.sources.handles()) {
        AudioSource& source = state.sources.at(handle);
        state.refresh_velocity(source, delta);
        const float target = source.obstruction_;
        const float seconds = target > source.smoothed_obstruction_
                                  ? state.obstruction.attack_seconds
                                  : state.obstruction.release_seconds;
        source.smoothed_obstruction_ = smoothed(source.smoothed_obstruction_,
                                                target, Ramp{delta, seconds});
    }

    AudioListener* listener = state.listeners.find(state.active);
    Vec3 listener_position{};
    if (listener != nullptr) {
        state.refresh_velocity(*listener, delta);
        listener_position = listener->transform_.origin;
    }
    for (const AudioListenerHandle handle : state.listeners.handles()) {
        if (handle != state.active) {
            state.refresh_velocity(state.listeners.at(handle), delta);
        }
    }

    state.advance_mix(delta);
    state.evaluate_environment(delta, listener_position);

    const float listener_gain =
        listener != nullptr && listener->enabled_ ? listener->gain_ : 0.0F;
    const auto rate = static_cast<double>(state.config.sample_rate);

    for (const AudioPlaybackHandle handle : state.live) {
        PlaybackSlot& playback = state.playbacks.at(handle);
        const AudioSource* source = state.sources.find(playback.source);
        if (playback.source.valid() && source == nullptr) {
            playback.finished = true;
            continue;
        }
        if (source != nullptr) {
            playback.transform = source->transform_;
            playback.velocity = source->velocity_;
            playback.bus = source->bus_.valid() ? source->bus_ : state.master;
            playback.looping = source->looping_;
            playback.spatial = source->spatial_;
            playback.doppler = source->doppler_;
            playback.doppler_scale = source->doppler_scale_;
            playback.priority = source->priority_;
            playback.attenuation = source->attenuation_;
            playback.cone = source->cone_;
        }
        const ClipSlot* slot = state.clip_slot(playback.clip);
        if (slot == nullptr) {
            playback.finished = true;
            continue;
        }

        VoiceParameters parameters;
        parameters.spatial = playback.spatial;
        float gain = playback.gain * listener_gain;
        float rate_scale = playback.pitch;
        if (playback.spatial && listener != nullptr) {
            SpatialInput input;
            input.listener_position = listener->transform_.origin;
            input.listener_forward = listener->forward();
            input.listener_up = listener->up();
            input.listener_right = listener->right();
            input.listener_velocity = listener->velocity_;
            input.source_position = playback.transform.origin;
            input.source_forward = -playback.transform.basis.z;
            input.source_velocity = playback.velocity;
            input.attenuation = playback.attenuation;
            input.cone = playback.cone;
            input.doppler = playback.doppler;
            input.doppler_scale = playback.doppler_scale;
            const SpatialResult spatial = spatialize(input);
            parameters.gain_left = spatial.gain_left * gain;
            parameters.gain_right = spatial.gain_right * gain;
            rate_scale *= spatial.rate;
            gain *= spatial.gain;
        } else {
            parameters.gain_left = gain;
            parameters.gain_right = gain;
        }

        const float obstruction =
            source != nullptr && source->occlusion_enabled_
                ? source->smoothed_obstruction_
                : 0.0F;
        if (obstruction > 0.0F) {
            const float direct =
                1.0F - (obstruction * (1.0F - state.obstruction.direct_gain));
            parameters.gain_left *= direct;
            parameters.gain_right *= direct;
            gain *= direct;
        }
        if (!state.bus_storage.empty() &&
            playback.bus == state.find_bus(audio_buses::ambient)) {
            const float ambient =
                std::max(state.environment.ambient_gain, 0.0F);
            parameters.gain_left *= ambient;
            parameters.gain_right *= ambient;
            gain *= ambient;
        }

        parameters.rate = std::clamp(rate_scale, 0.01F, 8.0F);
        parameters.low_pass = std::clamp(
            1.0F - (obstruction * (1.0F - state.obstruction.low_pass)), 0.02F,
            1.0F);
        parameters.reverb_send = std::clamp(
            playback.reverb_send + state.environment.reverb.send, 0.0F, 1.0F);
        playback.parameters = parameters;
        playback.audibility = std::max(0.0F, gain);
    }

    std::vector<AudioPlaybackHandle> wanted;
    for (const AudioPlaybackHandle handle : state.live) {
        const PlaybackSlot& playback = state.playbacks.at(handle);
        if (!playback.finished) {
            wanted.push_back(handle);
        }
    }
    std::ranges::sort(wanted,
                      [&state](AudioPlaybackHandle a, AudioPlaybackHandle b) {
                          const PlaybackSlot& first = state.playbacks.at(a);
                          const PlaybackSlot& second = state.playbacks.at(b);
                          if (first.priority != second.priority) {
                              return first.priority > second.priority;
                          }
                          if (first.audibility != second.audibility) {
                              return first.audibility > second.audibility;
                          }
                          if (a.index != b.index) {
                              return a.index < b.index;
                          }
                          return a.generation < b.generation;
                      });

    const std::size_t budget = state.voices.size();
    std::size_t promoted = 0;
    for (const AudioPlaybackHandle handle : wanted) {
        PlaybackSlot& playback = state.playbacks.at(handle);
        if (promoted < budget) {
            ++promoted;
            continue;
        }
        if (playback.has_voice) {
            state.stop_voice(playback);
            ++state.stats.stolen_voices;
        }
        playback.virtualized = true;
    }
    promoted = 0;
    for (const AudioPlaybackHandle handle : wanted) {
        if (promoted >= budget) {
            break;
        }
        ++promoted;
        PlaybackSlot& playback = state.playbacks.at(handle);
        if (playback.has_voice) {
            MixerCommand command;
            command.kind = MixerCommandKind::Update;
            command.voice = playback.voice;
            command.generation = playback.generation;
            command.bus = state.bus_index(playback.bus);
            command.looping = playback.looping;
            command.parameters = playback.parameters;
            state.push(command);
            continue;
        }
        std::uint32_t free_voice = static_cast<std::uint32_t>(budget);
        for (std::uint32_t index = 0; index < budget; ++index) {
            if (!state.voices[index].used) {
                free_voice = index;
                break;
            }
        }
        if (free_voice >= budget) {
            playback.virtualized = true;
            continue;
        }
        if (!state.start_voice(playback, handle, free_voice)) {
            playback.virtualized = true;
            continue;
        }
        if (playback.paused) {
            MixerCommand command;
            command.kind = MixerCommandKind::Pause;
            command.voice = playback.voice;
            command.generation = playback.generation;
            state.push(command);
        }
    }

    for (const AudioPlaybackHandle handle : state.live) {
        PlaybackSlot& playback = state.playbacks.at(handle);
        if (playback.finished) {
            continue;
        }
        if (playback.has_ring && !playback.paused && !state.suspended) {
            state.pump(playback);
        }
        if (playback.paused || state.suspended) {
            continue;
        }
        const ClipSlot* slot = state.clip_slot(playback.clip);
        if (slot == nullptr) {
            continue;
        }
        const double advance =
            static_cast<double>(delta) * rate *
            static_cast<double>(playback.parameters.rate) *
            (static_cast<double>(slot->info.sample_rate) / rate);
        playback.position += advance;
        const auto frames = static_cast<double>(slot->info.frames.value);
        if (frames > 0.0 && playback.position >= frames) {
            if (playback.looping) {
                playback.position = std::fmod(playback.position, frames);
            } else if (playback.virtualized) {
                playback.finished = true;
            } else {
                playback.position = frames;
            }
        }
    }

    {
        MixerCommand command;
        command.kind = MixerCommandKind::Master;
        command.master_gain =
            state.suspended ? 0.0F : state.master_gain * state.mix_master();
        state.push(command);
    }
    {
        MixerCommand command;
        command.kind = MixerCommandKind::Suspend;
        command.flag = state.suspended;
        state.push(command);
    }
    if (state.buses_dirty) {
        state.publish_buses();
    }
    state.publish_reverb();

    state.schedule_queries(listener_position);

    state.stats.sources = state.sources.size();
    state.stats.voices = state.playbacks.size();
    state.stats.virtual_voices = 0;
    state.stats.audible_voices = 0;
    for (const AudioPlaybackHandle handle : state.playbacks.handles()) {
        const PlaybackSlot& playback = state.playbacks.at(handle);
        if (playback.virtualized) {
            ++state.stats.virtual_voices;
        } else if (playback.audibility > minimum_audible_gain) {
            ++state.stats.audible_voices;
        }
    }

    if (state.backend == AudioBackendKind::Null && delta > 0.0F) {
        state.mixer->advance(
            static_cast<std::size_t>(static_cast<double>(delta) * rate));
    }
    state.stats.rendered_frames = state.mixer->rendered_frames();
    state.drain_events();
}

std::size_t AudioWorld::render(std::span<float> interleaved_stereo) {
    const std::size_t frames = impl_->mixer->render(interleaved_stereo);
    impl_->stats.rendered_frames = impl_->mixer->rendered_frames();
    return frames;
}

} // namespace voxel
