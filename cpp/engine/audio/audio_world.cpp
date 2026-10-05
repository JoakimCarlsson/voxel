#include "audio/audio_bridge.hpp"
#include "audio/audio_decode.hpp"
#include "audio/audio_device.hpp"
#include "audio/audio_stream.hpp"
#include "core/slot_map.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <memory>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>
#include <voxel/audio_world.hpp>

namespace voxel {
namespace {

constexpr std::uint32_t bus_capacity = 32;

/**
 * Number of clip descriptions kept alive so that references returned by
 * AudioWorld::clip_info stay valid across a few calls.
 */
constexpr std::size_t clip_info_cache_size = 8;

/**
 * @brief Converts a handle to the bridge layout.
 * @param handle Handle to convert.
 * @return The bridge handle.
 */
template <class Tag>
[[nodiscard]] VoxelAudioHandle to_bridge(Handle<Tag> handle) noexcept {
    return VoxelAudioHandle{handle.index, handle.generation};
}

/**
 * @brief Converts a bridge handle back to a typed handle.
 * @param handle Bridge handle.
 * @return The typed handle.
 */
template <class Handle_>
[[nodiscard]] Handle_ from_bridge(VoxelAudioHandle handle) noexcept {
    return Handle_{handle.index, handle.generation};
}

/**
 * @brief Converts a vector to the bridge layout.
 * @param value Vector to convert.
 * @param target Receives the three components.
 */
void copy_vector(Vec3 value, float (&target)[3]) noexcept {
    target[0] = value.x;
    target[1] = value.y;
    target[2] = value.z;
}

/**
 * @brief Reads a vector from the bridge layout.
 * @param source Three components.
 * @return The vector.
 */
[[nodiscard]] Vec3 read_vector(const float (&source)[3]) noexcept {
    return Vec3{source[0], source[1], source[2]};
}

/**
 * @brief Converts a transform to the bridge layout.
 * @param transform Transform to convert.
 * @return The bridge transform.
 */
[[nodiscard]] VoxelAudioTransform
to_bridge(const Transform& transform) noexcept {
    VoxelAudioTransform result{};
    copy_vector(transform.basis.x, result.basis[0]);
    copy_vector(transform.basis.y, result.basis[1]);
    copy_vector(transform.basis.z, result.basis[2]);
    copy_vector(transform.origin, result.origin);
    return result;
}

/**
 * @brief Converts an environment to the bridge layout.
 * @param environment Environment to convert.
 * @return The bridge environment.
 */
[[nodiscard]] VoxelAudioEnvironment
to_bridge(const AudioEnvironment& environment) noexcept {
    return VoxelAudioEnvironment{
        environment.reverb.send, environment.reverb.decay_seconds,
        environment.reverb.damping, environment.high_frequency_damping,
        environment.ambient_gain};
}

/**
 * @brief Converts an environment from the bridge layout.
 * @param environment Bridge environment.
 * @return The environment.
 */
[[nodiscard]] AudioEnvironment
from_bridge(const VoxelAudioEnvironment& environment) noexcept {
    AudioEnvironment result;
    result.reverb.send = environment.reverb_send;
    result.reverb.decay_seconds = environment.reverb_decay_seconds;
    result.reverb.damping = environment.reverb_damping;
    result.high_frequency_damping = environment.high_frequency_damping;
    result.ambient_gain = environment.ambient_gain;
    return result;
}

/**
 * @brief Converts an attenuation and cone to the bridge layout.
 * @param attenuation Distance model.
 * @param cone Directional cone.
 * @return The bridge shaping.
 */
[[nodiscard]] VoxelAudioShaping to_bridge(const AudioAttenuation& attenuation,
                                          const AudioCone& cone) noexcept {
    VoxelAudioShaping shaping{};
    switch (attenuation.rolloff) {
    case AudioRolloff::Linear:
        shaping.rolloff = 1;
        break;
    case AudioRolloff::None:
        shaping.rolloff = 2;
        break;
    case AudioRolloff::InverseDistance:
        shaping.rolloff = 0;
        break;
    }
    shaping.minimum_distance = attenuation.minimum_distance;
    shaping.maximum_distance = attenuation.maximum_distance;
    shaping.cone_inner_degrees = cone.inner_degrees;
    shaping.cone_outer_degrees = cone.outer_degrees;
    shaping.cone_outer_gain = cone.outer_gain;
    return shaping;
}

/**
 * @brief Converts a clip description to the bridge layout.
 * @param info Description to convert.
 * @return The bridge description.
 */
[[nodiscard]] VoxelAudioClipInfo to_bridge(const AudioClipInfo& info) noexcept {
    VoxelAudioClipInfo result{};
    result.format = static_cast<std::uint32_t>(info.format);
    result.sample_rate = info.sample_rate;
    result.channels = info.channels;
    result.frames = info.frames.value;
    result.policy = static_cast<std::uint32_t>(info.policy);
    return result;
}

/**
 * @brief Converts a clip description from the bridge layout.
 * @param info Bridge description.
 * @return The description.
 */
[[nodiscard]] AudioClipInfo
from_bridge(const VoxelAudioClipInfo& info) noexcept {
    AudioClipInfo result;
    result.format = static_cast<AudioFormat>(info.format);
    result.sample_rate = info.sample_rate;
    result.channels = info.channels;
    result.frames = AudioFrames{info.frames};
    result.policy = static_cast<AudioStreamPolicy>(info.policy);
    return result;
}

/**
 * @brief Packs flags into a bit mask.
 * @param flags Flags in bit order.
 * @return The mask.
 */
[[nodiscard]] std::uint32_t pack(std::initializer_list<bool> flags) noexcept {
    std::uint32_t mask = 0;
    std::uint32_t bit = 0;
    for (const bool flag : flags) {
        mask |= (flag ? 1U : 0U) << bit;
        ++bit;
    }
    return mask;
}

/**
 * @brief Converts a mix to the bridge layout.
 * @param mix Mix to convert.
 * @param storage Receives the overlays the result points to.
 * @return The bridge mix, valid while storage and mix live.
 */
[[nodiscard]] VoxelAudioMix to_bridge(const AudioMix& mix,
                                      std::vector<VoxelAudioMixBus>& storage) {
    storage.clear();
    for (const AudioMixBus& entry : mix.buses) {
        storage.push_back(VoxelAudioMixBus{entry.bus.value, entry.gain,
                                           entry.low_pass, entry.reverb_send});
    }
    VoxelAudioMix result{};
    result.name = reinterpret_cast<const std::uint8_t*>(mix.name.data());
    result.name_length = mix.name.size();
    result.master_gain = mix.master_gain;
    result.buses = storage.data();
    result.bus_count = storage.size();
    return result;
}

/**
 * @brief Reads a mix out of Rust, growing the buffers when they were too small.
 * @param fill Function that fills a VoxelAudioMixOut; it must give the same
 * answer when called twice in a row.
 * @return The mix.
 */
template <class Fill> [[nodiscard]] AudioMix read_mix(const Fill& fill) {
    std::string name(32, '\0');
    std::vector<VoxelAudioMixBus> buses(8);
    VoxelAudioMixOut out{};
    for (int attempt = 0; attempt < 2; ++attempt) {
        out.name = reinterpret_cast<std::uint8_t*>(name.data());
        out.name_capacity = name.size();
        out.buses = buses.data();
        out.bus_capacity = buses.size();
        fill(&out);
        if (out.name_length <= name.size() && out.bus_count <= buses.size()) {
            break;
        }
        name.assign(out.name_length, '\0');
        buses.assign(out.bus_count, VoxelAudioMixBus{});
    }
    AudioMix mix;
    mix.name = name.substr(0, out.name_length);
    mix.master_gain = out.master_gain;
    for (std::size_t index = 0; index < out.bus_count; ++index) {
        AudioMixBus entry;
        entry.bus = AudioBusId{buses[index].bus};
        entry.gain = buses[index].gain;
        entry.low_pass = buses[index].low_pass;
        entry.reverb_send = buses[index].reverb_send;
        mix.buses.push_back(entry);
    }
    return mix;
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
    std::vector<VoxelAudioMixBus> from_storage;
    std::vector<VoxelAudioMixBus> to_storage;
    const VoxelAudioMix source = to_bridge(from, from_storage);
    const VoxelAudioMix target = to_bridge(to, to_storage);
    return read_mix([&](VoxelAudioMixOut* out) {
        voxel_audio_mix_blend(&source, &target, weight, out);
    });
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
 * Private state of an AudioWorld: the authored sources, listeners, zones and
 * buses, the output device, and the token of the Rust world that does the
 * rest.
 */
struct AudioWorld::Impl {
    AudioWorldConfig config{};
    AudioBackendKind backend{AudioBackendKind::Null};
    std::string diagnostic;

    SlotMap<AudioSource, AudioSourceTag> sources;
    SlotMap<AudioListener, AudioListenerTag> listeners;
    SlotMap<AudioZone, AudioZoneTag> zones;

    std::vector<AudioBus> bus_storage;
    std::vector<AudioBusId> bus_ids;
    AudioBusId master{};
    AudioListenerHandle active{};
    bool buses_dirty{true};

    AudioEnvironment default_environment{};
    AudioObstructionSettings obstruction{};

    std::vector<std::pair<Guid, AudioClipHandle>> asset_clips;
    std::vector<std::pair<Guid, AudioResourceHandle>> asset_resources;

    std::atomic<std::uint64_t> world{0};
    std::unique_ptr<audio_driver::Device> device;

    std::unordered_map<std::uint64_t, std::unique_ptr<AudioStream>> streams;
    std::uint64_t next_stream{1};

    std::array<AudioClipInfo, clip_info_cache_size> clip_info_cache{};
    std::size_t clip_info_next{};
    AudioStats stats_cache{};
    AudioEnvironment environment_cache{};
    AudioMix mix_now_cache;
    AudioMix mix_target_cache;
    std::vector<AudioClipHandle> clip_list;
    std::vector<AudioResourceHandle> resource_list;
    std::vector<AudioPlaybackHandle> playback_list;
    std::vector<AudioPlaybackHandle> finished_list;
    std::vector<AudioObstructionQuery> query_list;

    /**
     * @brief Opens the device if asked, creates the Rust world and the builtin
     * buses.
     * @param requested Configuration; zero or too-small fields are raised to
     * defaults by the Rust world.
     */
    explicit Impl(const AudioWorldConfig& requested) : config{requested} {
        backend = config.backend;
        if (backend == AudioBackendKind::Device) {
            open_device();
        }
        VoxelAudioWorldConfig wanted{};
        wanted.backend = static_cast<std::uint32_t>(backend);
        wanted.sample_rate = config.sample_rate;
        wanted.voice_budget = config.voice_budget;
        wanted.command_capacity = config.command_capacity;
        wanted.stream_voices = config.stream_voices;
        wanted.stream_buffer_frames = config.stream_buffer_frames;
        wanted.ramp_seconds = config.ramp_seconds;
        const VoxelAudioStreamCallbacks callbacks{
            this, &Impl::open_stream, &Impl::read_stream, &Impl::seek_stream,
            &Impl::close_stream};
        VoxelAudioWorldConfig normalized{};
        const std::uint64_t created =
            voxel_audio_world_create(&wanted, &callbacks, &normalized);
        if (created == 0) {
            throw std::runtime_error{"the audio world could not be created"};
        }
        config.sample_rate = normalized.sample_rate;
        config.voice_budget = normalized.voice_budget;
        config.command_capacity = normalized.command_capacity;
        config.stream_voices = normalized.stream_voices;
        config.stream_buffer_frames = normalized.stream_buffer_frames;
        world.store(created, std::memory_order_release);
        for (const std::string_view name :
             {audio_buses::master, audio_buses::music, audio_buses::effects,
              audio_buses::ambient, audio_buses::ui}) {
            const AudioBusId id = add_bus(std::string{name});
            if (name == audio_buses::master) {
                master = id;
            }
        }
    }

    /**
     * @brief Closes the audio device, then destroys the Rust world it rendered
     * from.
     */
    ~Impl() {
        device.reset();
        voxel_audio_world_destroy(world.load(std::memory_order_acquire));
    }

    Impl(const Impl&) = delete;
    Impl& operator=(const Impl&) = delete;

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
     * @brief Device callback that renders the mixer into the device buffer.
     * @param user The Impl that owns the world.
     * @param output Interleaved output samples.
     * @param frames Number of frames requested.
     */
    static void render_trampoline(void* user, float* output,
                                  std::uint32_t frames) {
        auto* self = static_cast<Impl*>(user);
        if (self == nullptr) {
            return;
        }
        const std::uint64_t token = self->world.load(std::memory_order_acquire);
        if (token == 0) {
            return;
        }
        static_cast<void>(
            voxel_audio_world_render_device(token, output, frames));
    }

    /**
     * @brief Opens a file for the Rust world to stream, for formats Rust does
     * not decode itself.
     * @param user The Impl that owns the streams.
     * @param path File path bytes.
     * @param length Number of path bytes.
     * @param info Receives the stream description.
     * @return A nonzero stream token, or zero when the file cannot be opened.
     */
    static std::uint64_t open_stream(void* user, const std::uint8_t* path,
                                     std::size_t length,
                                     VoxelAudioClipInfo* info) noexcept {
        auto* self = static_cast<Impl*>(user);
        try {
            const std::filesystem::path file{std::u8string_view{
                reinterpret_cast<const char8_t*>(path), length}};
            std::unique_ptr<AudioStream> opened =
                audio_driver::open_stream(file, audio_format_of(file));
            if (opened == nullptr) {
                return 0;
            }
            *info = to_bridge(opened->info());
            const std::uint64_t token = self->next_stream++;
            self->streams.emplace(token, std::move(opened));
            return token;
        } catch (...) {
            return 0;
        }
    }

    /**
     * @brief Decodes frames of a stream opened by open_stream.
     * @param user The Impl that owns the streams.
     * @param token Stream token.
     * @param out Receives interleaved frames.
     * @param frames Frames wanted.
     * @return The frames decoded.
     */
    static std::size_t read_stream(void* user, std::uint64_t token, float* out,
                                   std::size_t frames) noexcept {
        auto* self = static_cast<Impl*>(user);
        try {
            const auto found = self->streams.find(token);
            if (found == self->streams.end()) {
                return 0;
            }
            const std::size_t channels = found->second->info().channels;
            return found->second->read(
                std::span<float>{out, frames * channels});
        } catch (...) {
            return 0;
        }
    }

    /**
     * @brief Moves the read position of a stream opened by open_stream.
     * @param user The Impl that owns the streams.
     * @param request Stream token and target frame.
     */
    static void seek_stream(void* user,
                            const VoxelAudioStreamSeek* request) noexcept {
        auto* self = static_cast<Impl*>(user);
        try {
            const auto found = self->streams.find(request->token);
            if (found != self->streams.end()) {
                found->second->seek(request->frame);
            }
        } catch (...) {
            return;
        }
    }

    /**
     * @brief Closes a stream opened by open_stream.
     * @param user The Impl that owns the streams.
     * @param token Stream token.
     */
    static void close_stream(void* user, std::uint64_t token) noexcept {
        auto* self = static_cast<Impl*>(user);
        try {
            self->streams.erase(token);
        } catch (...) {
            return;
        }
    }

    /**
     * @brief The Rust world's token.
     * @return The nonzero token.
     */
    [[nodiscard]] std::uint64_t token() const noexcept {
        return world.load(std::memory_order_acquire);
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
     * @brief Lists handles of a kind out of Rust.
     * @param kind 0 clips, 1 resources, 2 playbacks, 3 finished playbacks.
     * @param target Receives the handles.
     */
    template <class HandleType>
    void list(std::uint32_t kind, std::vector<HandleType>& target) const {
        std::vector<VoxelAudioHandle> raw(16);
        std::size_t count =
            voxel_audio_world_list(token(), kind, raw.data(), raw.size());
        if (count > raw.size()) {
            raw.resize(count);
            count =
                voxel_audio_world_list(token(), kind, raw.data(), raw.size());
        }
        target.clear();
        for (std::size_t index = 0; index < count && index < raw.size();
             ++index) {
            target.push_back(from_bridge<HandleType>(raw[index]));
        }
    }

    /**
     * @brief Builds the snapshot of everything an update reads and runs it.
     * @param delta Seconds since the last update.
     */
    void update(float delta) {
        std::vector<VoxelAudioSourceInput> source_input;
        for (const AudioSourceHandle handle : sources.handles()) {
            const AudioSource& source = sources.at(handle);
            VoxelAudioSourceInput entry{};
            entry.handle = to_bridge(handle);
            entry.shaping = to_bridge(source.attenuation_, source.cone_);
            entry.transform = to_bridge(source.transform_);
            copy_vector(source.previous_transform_.origin,
                        entry.previous_origin);
            copy_vector(source.velocity_, entry.velocity);
            entry.bus = source.bus_.value;
            entry.priority = source.priority_;
            entry.doppler_scale = source.doppler_scale_;
            entry.obstruction = source.obstruction_;
            entry.smoothed_obstruction = source.smoothed_obstruction_;
            entry.flags =
                pack({source.enabled_, source.looping_, source.spatial_,
                      source.doppler_, source.occlusion_enabled_,
                      source.velocity_supplied_, source.has_previous_});
            source_input.push_back(entry);
        }
        std::vector<VoxelAudioListenerInput> listener_input;
        for (const AudioListenerHandle handle : listeners.handles()) {
            const AudioListener& listener = listeners.at(handle);
            VoxelAudioListenerInput entry{};
            entry.handle = to_bridge(handle);
            entry.transform = to_bridge(listener.transform_);
            copy_vector(listener.previous_transform_.origin,
                        entry.previous_origin);
            copy_vector(listener.velocity_, entry.velocity);
            entry.gain = listener.gain_;
            entry.flags = pack({listener.enabled_, listener.velocity_supplied_,
                                listener.has_previous_});
            listener_input.push_back(entry);
        }
        std::vector<VoxelAudioZoneInput> zone_input;
        for (const AudioZoneHandle handle : zones.handles()) {
            const AudioZone& zone = zones.at(handle);
            const AudioZoneSettings& settings = zone.settings();
            VoxelAudioZoneInput entry{};
            entry.handle = to_bridge(handle);
            entry.transform = to_bridge(zone.transform());
            copy_vector(settings.half_extents, entry.half_extents);
            entry.environment = to_bridge(settings.environment);
            entry.transition_distance = settings.transition_distance;
            entry.transition_seconds = settings.transition_seconds;
            entry.priority = settings.priority;
            entry.flags = pack({zone.enabled(), settings.exclusive});
            zone_input.push_back(entry);
        }
        std::vector<VoxelAudioBusInput> bus_input;
        for (const AudioBus& bus : bus_storage) {
            const AudioBusSettings& settings = bus.settings();
            bus_input.push_back(VoxelAudioBusInput{
                bus.id().value, settings.gain, settings.low_pass,
                settings.reverb_send, settings.muted ? 1U : 0U});
        }

        VoxelAudioUpdateInput input{};
        input.delta = delta;
        input.buses_dirty = buses_dirty ? 1U : 0U;
        input.sources = source_input.data();
        input.source_count = source_input.size();
        input.listeners = listener_input.data();
        input.listener_count = listener_input.size();
        input.zones = zone_input.data();
        input.zone_count = zone_input.size();
        input.buses = bus_input.data();
        input.bus_count = bus_input.size();
        input.active_listener = to_bridge(active);
        input.default_environment = to_bridge(default_environment);
        input.obstruction = VoxelAudioObstructionSettings{
            obstruction.enabled ? 1U : 0U, obstruction.queries_per_frame,
            obstruction.maximum_distance,  obstruction.attack_seconds,
            obstruction.release_seconds,   obstruction.direct_gain,
            obstruction.low_pass};

        std::vector<VoxelAudioSourceOutput> source_output(source_input.size());
        std::vector<VoxelAudioListenerOutput> listener_output(
            listener_input.size());
        voxel_audio_world_update(token(), &input, source_output.data(),
                                 listener_output.data());
        buses_dirty = false;

        std::size_t index = 0;
        for (const AudioSourceHandle handle : sources.handles()) {
            AudioSource& source = sources.at(handle);
            source.velocity_ = read_vector(source_output[index].velocity);
            source.smoothed_obstruction_ =
                source_output[index].smoothed_obstruction;
            source.previous_transform_ = source.transform_;
            source.has_previous_ = true;
            source.velocity_supplied_ = false;
            ++index;
        }
        index = 0;
        for (const AudioListenerHandle handle : listeners.handles()) {
            AudioListener& listener = listeners.at(handle);
            listener.velocity_ = read_vector(listener_output[index].velocity);
            listener.previous_transform_ = listener.transform_;
            listener.has_previous_ = true;
            listener.velocity_supplied_ = false;
            ++index;
        }
    }
};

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
    return AudioFrames{voxel_audio_world_clock(impl_->token())};
}

const AudioStats& AudioWorld::stats() const noexcept {
    VoxelAudioStats raw{};
    voxel_audio_world_stats(impl_->token(), &raw);
    AudioStats& cache = impl_->stats_cache;
    cache.sources = raw.sources;
    cache.voices = raw.voices;
    cache.audible_voices = raw.audible_voices;
    cache.virtual_voices = raw.virtual_voices;
    cache.stolen_voices = raw.stolen_voices;
    cache.dropped_commands = raw.dropped_commands;
    cache.obstruction_queries = raw.obstruction_queries;
    cache.rendered_frames = raw.rendered_frames;
    return cache;
}

AudioClipHandle AudioWorld::add_clip(const AudioClip& clip) {
    const VoxelAudioClipInfo info = to_bridge(clip.info());
    const std::span<const float> samples = clip.samples();
    return from_bridge<AudioClipHandle>(voxel_audio_world_add_clip(
        impl_->token(), &info, samples.data(), samples.size()));
}

AudioClipHandle
AudioWorld::add_streaming_clip(const std::filesystem::path& path) {
    const std::u8string text = path.u8string();
    std::string message(256, '\0');
    VoxelAudioBuffer buffer{reinterpret_cast<std::uint8_t*>(message.data()),
                            message.size(), 0};
    VoxelAudioHandle handle{};
    VoxelAudioClipInfo info{};
    const std::int32_t status = voxel_audio_world_add_streaming_clip(
        impl_->token(), reinterpret_cast<const std::uint8_t*>(text.data()),
        text.size(), &handle, &info, &buffer);
    if (status != 0) {
        message.resize(std::min(buffer.length, message.size()));
        throw std::runtime_error{message};
    }
    return from_bridge<AudioClipHandle>(handle);
}

bool AudioWorld::clip_streams(AudioClipHandle handle) const noexcept {
    return voxel_audio_world_clip_streams(impl_->token(), to_bridge(handle)) !=
           0;
}

bool AudioWorld::has_clip(AudioClipHandle handle) const noexcept {
    return voxel_audio_world_has_clip(impl_->token(), to_bridge(handle)) != 0;
}

const AudioClipInfo& AudioWorld::clip_info(AudioClipHandle handle) const {
    VoxelAudioClipInfo raw{};
    if (voxel_audio_world_clip_info(impl_->token(), to_bridge(handle), &raw) ==
        0) {
        throw std::out_of_range{"no audio clip for this handle"};
    }
    AudioClipInfo& slot = impl_->clip_info_cache[impl_->clip_info_next];
    impl_->clip_info_next = (impl_->clip_info_next + 1) % clip_info_cache_size;
    slot = from_bridge(raw);
    return slot;
}

void AudioWorld::destroy_clip(AudioClipHandle handle) {
    voxel_audio_world_destroy_clip(impl_->token(), to_bridge(handle));
}

std::span<const AudioClipHandle> AudioWorld::clips() const noexcept {
    impl_->list(0, impl_->clip_list);
    return impl_->clip_list;
}

AudioResourceHandle
AudioWorld::add_resource(const AudioResourceAsset& asset,
                         std::span<const AudioClipHandle> clips) {
    std::vector<VoxelAudioEntry> entries;
    entries.reserve(asset.entries.size());
    for (const AudioResourceEntry& entry : asset.entries) {
        entries.push_back(VoxelAudioEntry{entry.weight, entry.gain});
    }
    VoxelAudioResourceShape shape{};
    shape.mode = static_cast<std::uint32_t>(asset.mode);
    shape.avoid_recent = asset.avoid_recent;
    shape.gain_minimum = asset.gain.minimum;
    shape.gain_maximum = asset.gain.maximum;
    shape.pitch_minimum = asset.pitch.minimum;
    shape.pitch_maximum = asset.pitch.maximum;
    shape.entries = entries.data();
    shape.entry_count = entries.size();
    std::vector<VoxelAudioHandle> raw;
    for (const AudioClipHandle clip : clips) {
        raw.push_back(to_bridge(clip));
    }
    return from_bridge<AudioResourceHandle>(voxel_audio_world_add_resource(
        impl_->token(), &shape, raw.data(), raw.size()));
}

AudioResourceHandle AudioWorld::add_clip_resource(AudioClipHandle clip) {
    return from_bridge<AudioResourceHandle>(
        voxel_audio_world_add_clip_resource(impl_->token(), to_bridge(clip)));
}

bool AudioWorld::has_resource(AudioResourceHandle handle) const noexcept {
    return voxel_audio_world_has_resource(impl_->token(), to_bridge(handle)) !=
           0;
}

void AudioWorld::destroy_resource(AudioResourceHandle handle) {
    voxel_audio_world_destroy_resource(impl_->token(), to_bridge(handle));
}

std::span<const AudioResourceHandle> AudioWorld::resources() const noexcept {
    impl_->list(1, impl_->resource_list);
    return impl_->resource_list;
}

AudioClipHandle AudioWorld::resource_clip(AudioResourceHandle handle) const {
    return from_bridge<AudioClipHandle>(
        voxel_audio_world_resource_clip(impl_->token(), to_bridge(handle)));
}

AudioClipHandle AudioWorld::find_asset_clip(Guid asset) const noexcept {
    for (const std::pair<Guid, AudioClipHandle>& entry : impl_->asset_clips) {
        if (entry.first == asset &&
            voxel_audio_world_clip_exists(impl_->token(),
                                          to_bridge(entry.second)) != 0) {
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
        if (entry.first == asset && has_resource(entry.second)) {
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
    return impl_->find_bus(name);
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
    return impl_->listeners.find(impl_->active);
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
    VoxelAudioEnvironment raw{};
    voxel_audio_world_environment(impl_->token(), &raw);
    impl_->environment_cache = from_bridge(raw);
    return impl_->environment_cache;
}

void AudioWorld::reset_environment() {
    const VoxelAudioEnvironment raw = to_bridge(impl_->default_environment);
    voxel_audio_world_reset_environment(impl_->token(), &raw);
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
    std::vector<VoxelAudioQuery> raw(16);
    std::size_t count =
        voxel_audio_world_queries(impl_->token(), raw.data(), raw.size());
    if (count > raw.size()) {
        raw.resize(count);
        count =
            voxel_audio_world_queries(impl_->token(), raw.data(), raw.size());
    }
    impl_->query_list.clear();
    for (std::size_t index = 0; index < count && index < raw.size(); ++index) {
        impl_->query_list.push_back(AudioObstructionQuery{
            from_bridge<AudioSourceHandle>(raw[index].source),
            read_vector(raw[index].listener),
            read_vector(raw[index].position)});
    }
    return impl_->query_list;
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
    const AudioSource* source = impl_->sources.find(handle);
    if (source == nullptr || !source->enabled_) {
        return {};
    }
    VoxelAudioSourcePlay play{};
    play.source = to_bridge(handle);
    play.resource = to_bridge(source->resource_);
    play.shaping = to_bridge(source->attenuation_, source->cone_);
    play.transform = to_bridge(source->transform_);
    play.bus = source->bus_.value;
    play.priority = source->priority_;
    play.doppler_scale = source->doppler_scale_;
    play.gain = source->gain_;
    play.pitch = source->pitch_;
    play.reverb_send = source->reverb_send_;
    play.flags = pack({source->looping_, source->spatial_, source->doppler_});
    return from_bridge<AudioPlaybackHandle>(
        voxel_audio_world_play_source(impl_->token(), &play, start.value));
}

AudioPlaybackHandle AudioWorld::play_one_shot(const AudioOneShot& shot) {
    VoxelAudioOneShot play{};
    play.resource = to_bridge(shot.resource);
    copy_vector(shot.position, play.position);
    copy_vector(shot.velocity, play.velocity);
    play.shaping = to_bridge(shot.attenuation, AudioCone{});
    play.bus = shot.bus.value;
    play.priority = shot.priority;
    play.gain = shot.gain;
    play.pitch = shot.pitch;
    play.reverb_send = shot.reverb_send;
    play.spatial = shot.spatial ? 1U : 0U;
    return from_bridge<AudioPlaybackHandle>(
        voxel_audio_world_play_one_shot(impl_->token(), &play));
}

void AudioWorld::pause(AudioPlaybackHandle handle) {
    voxel_audio_world_pause(impl_->token(), to_bridge(handle));
}

void AudioWorld::resume(AudioPlaybackHandle handle) {
    voxel_audio_world_resume(impl_->token(), to_bridge(handle));
}

void AudioWorld::stop(AudioPlaybackHandle handle) {
    voxel_audio_world_stop(impl_->token(), to_bridge(handle));
}

void AudioWorld::stop_source(AudioSourceHandle handle) {
    voxel_audio_world_stop_source(impl_->token(), to_bridge(handle));
}

void AudioWorld::stop_all() {
    voxel_audio_world_stop_all(impl_->token());
}

AudioPlaybackStatus
AudioWorld::status(AudioPlaybackHandle handle) const noexcept {
    VoxelAudioStatus raw{};
    voxel_audio_world_status(impl_->token(), to_bridge(handle), &raw);
    AudioPlaybackStatus result;
    result.state = static_cast<AudioPlaybackState>(raw.state);
    result.virtualized = raw.virtualized != 0;
    result.position = AudioFrames{raw.position};
    return result;
}

std::span<const AudioPlaybackHandle> AudioWorld::playbacks() const noexcept {
    impl_->list(2, impl_->playback_list);
    return impl_->playback_list;
}

std::span<const AudioPlaybackHandle> AudioWorld::finished() const noexcept {
    impl_->list(3, impl_->finished_list);
    return impl_->finished_list;
}

void AudioWorld::set_mix(const AudioMix& mix, float seconds) {
    std::vector<VoxelAudioMixBus> storage;
    const VoxelAudioMix raw = to_bridge(mix, storage);
    voxel_audio_world_set_mix(impl_->token(), &raw, seconds);
}

void AudioWorld::clear_mix(float seconds) {
    voxel_audio_world_clear_mix(impl_->token(), seconds);
}

const AudioMix& AudioWorld::mix() const noexcept {
    impl_->mix_now_cache = read_mix([this](VoxelAudioMixOut* out) {
        voxel_audio_world_mix(impl_->token(), 0, out);
    });
    return impl_->mix_now_cache;
}

const AudioMix& AudioWorld::target_mix() const noexcept {
    impl_->mix_target_cache = read_mix([this](VoxelAudioMixOut* out) {
        voxel_audio_world_mix(impl_->token(), 1, out);
    });
    return impl_->mix_target_cache;
}

bool AudioWorld::mixing() const noexcept {
    return voxel_audio_world_mixing(impl_->token()) != 0;
}

void AudioWorld::set_master_gain(float gain) {
    voxel_audio_world_set_master_gain(impl_->token(), gain);
}

float AudioWorld::master_gain() const noexcept {
    return voxel_audio_world_master_gain(impl_->token());
}

void AudioWorld::set_suspended(bool suspended) {
    voxel_audio_world_set_suspended(impl_->token(), suspended ? 1U : 0U);
}

bool AudioWorld::suspended() const noexcept {
    return voxel_audio_world_suspended(impl_->token()) != 0;
}

void AudioWorld::update(float delta_seconds) {
    impl_->update(delta_seconds);
}

std::size_t AudioWorld::render(std::span<float> interleaved_stereo) {
    return voxel_audio_world_render(impl_->token(), interleaved_stereo.data(),
                                    interleaved_stereo.size() /
                                        audio_channel_count);
}

} // namespace voxel
