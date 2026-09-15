#pragma once

#include <cstdint>
#include <filesystem>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>
#include <voxel/audio.hpp>
#include <voxel/audio_clip.hpp>
#include <voxel/audio_resource.hpp>
#include <voxel/audio_zone.hpp>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>

namespace voxel {

enum class AudioBackendKind : std::uint8_t { Null, Offline, Device };

[[nodiscard]] std::string_view
audio_backend_key(AudioBackendKind kind) noexcept;

struct AudioWorldConfig {
    AudioBackendKind backend{AudioBackendKind::Null};
    std::uint32_t sample_rate{audio_default_sample_rate};
    std::uint32_t voice_budget{audio_default_voice_budget};
    std::uint32_t command_capacity{1024};
    std::uint32_t stream_voices{4};
    std::uint32_t stream_buffer_frames{16384};
    std::string device_name;
    float ramp_seconds{0.02F};
};

class AudioSource final {
  public:
    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    void set_resource(AudioResourceHandle resource) noexcept {
        resource_ = resource;
    }
    [[nodiscard]] AudioResourceHandle resource() const noexcept {
        return resource_;
    }

    void set_bus(AudioBusId bus) noexcept {
        bus_ = bus;
    }
    [[nodiscard]] AudioBusId bus() const noexcept {
        return bus_;
    }

    void set_gain(float gain) noexcept;
    [[nodiscard]] float gain() const noexcept {
        return gain_;
    }

    void set_pitch(float pitch) noexcept;
    [[nodiscard]] float pitch() const noexcept {
        return pitch_;
    }

    void set_looping(bool looping) noexcept {
        looping_ = looping;
    }
    [[nodiscard]] bool looping() const noexcept {
        return looping_;
    }

    void set_spatial(bool spatial) noexcept {
        spatial_ = spatial;
    }
    [[nodiscard]] bool spatial() const noexcept {
        return spatial_;
    }

    void set_attenuation(const AudioAttenuation& attenuation) noexcept;
    [[nodiscard]] const AudioAttenuation& attenuation() const noexcept {
        return attenuation_;
    }

    void set_cone(const AudioCone& cone) noexcept;
    [[nodiscard]] const AudioCone& cone() const noexcept {
        return cone_;
    }

    void set_doppler(bool enabled) noexcept {
        doppler_ = enabled;
    }
    [[nodiscard]] bool doppler() const noexcept {
        return doppler_;
    }

    void set_doppler_scale(float scale) noexcept;
    [[nodiscard]] float doppler_scale() const noexcept {
        return doppler_scale_;
    }

    void set_priority(std::int32_t priority) noexcept {
        priority_ = priority;
    }
    [[nodiscard]] std::int32_t priority() const noexcept {
        return priority_;
    }

    void set_reverb_send(float send) noexcept;
    [[nodiscard]] float reverb_send() const noexcept {
        return reverb_send_;
    }

    void set_transform(const Transform& transform) noexcept;
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    void set_position(Vec3 position) noexcept;
    [[nodiscard]] Vec3 position() const noexcept {
        return transform_.origin;
    }

    void set_velocity(Vec3 velocity) noexcept {
        velocity_ = velocity;
        velocity_supplied_ = true;
    }
    [[nodiscard]] Vec3 velocity() const noexcept {
        return velocity_;
    }
    void teleport(const Transform& transform) noexcept;

    void set_obstruction(float obstruction) noexcept;
    [[nodiscard]] float obstruction() const noexcept {
        return obstruction_;
    }

    void set_occlusion_enabled(bool enabled) noexcept {
        occlusion_enabled_ = enabled;
    }
    [[nodiscard]] bool occlusion_enabled() const noexcept {
        return occlusion_enabled_;
    }

  private:
    friend class AudioWorld;

    bool enabled_{true};
    bool looping_{};
    bool spatial_{true};
    bool doppler_{};
    bool velocity_supplied_{};
    bool occlusion_enabled_{true};
    AudioResourceHandle resource_{};
    AudioBusId bus_{};
    float gain_{1.0F};
    float pitch_{1.0F};
    float doppler_scale_{1.0F};
    float reverb_send_{};
    float obstruction_{};
    float smoothed_obstruction_{};
    std::int32_t priority_{};
    AudioAttenuation attenuation_{};
    AudioCone cone_{};
    Transform transform_{};
    Transform previous_transform_{};
    Vec3 velocity_{};
    bool has_previous_{};
};

class AudioListener final {
  public:
    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    void set_transform(const Transform& transform) noexcept;
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    void teleport(const Transform& transform) noexcept;

    void set_velocity(Vec3 velocity) noexcept {
        velocity_ = velocity;
        velocity_supplied_ = true;
    }
    [[nodiscard]] Vec3 velocity() const noexcept {
        return velocity_;
    }

    void set_gain(float gain) noexcept;
    [[nodiscard]] float gain() const noexcept {
        return gain_;
    }

    [[nodiscard]] Vec3 forward() const noexcept {
        return -transform_.basis.z;
    }
    [[nodiscard]] Vec3 up() const noexcept {
        return transform_.basis.y;
    }
    [[nodiscard]] Vec3 right() const noexcept {
        return transform_.basis.x;
    }

  private:
    friend class AudioWorld;

    bool enabled_{true};
    bool velocity_supplied_{};
    bool has_previous_{};
    float gain_{1.0F};
    Transform transform_{};
    Transform previous_transform_{};
    Vec3 velocity_{};
};

class AudioBus final {
  public:
    AudioBus(AudioBusId id, std::string name)
        : id_{id}, name_{std::move(name)} {}

    [[nodiscard]] const std::string& name() const noexcept {
        return name_;
    }
    [[nodiscard]] AudioBusId id() const noexcept {
        return id_;
    }

    void set_gain(float gain) noexcept;
    [[nodiscard]] float gain() const noexcept {
        return settings_.gain;
    }
    void set_muted(bool muted) noexcept {
        settings_.muted = muted;
    }
    [[nodiscard]] bool muted() const noexcept {
        return settings_.muted;
    }
    void set_low_pass(float cutoff) noexcept;
    [[nodiscard]] float low_pass() const noexcept {
        return settings_.low_pass;
    }
    void set_reverb_send(float send) noexcept;
    [[nodiscard]] float reverb_send() const noexcept {
        return settings_.reverb_send;
    }
    [[nodiscard]] const AudioBusSettings& settings() const noexcept {
        return settings_;
    }

  private:
    friend class AudioWorld;

    AudioBusId id_{};
    std::string name_;
    AudioBusSettings settings_{};
};

struct AudioMix {
    std::string name;
    float master_gain{1.0F};
    std::vector<AudioMixBus> buses;

    [[nodiscard]] const AudioMixBus* find(AudioBusId bus) const noexcept;
    void set(AudioBusId bus, const AudioMixBus& settings);

    [[nodiscard]] bool operator==(const AudioMix&) const noexcept = default;
};

[[nodiscard]] AudioMix blend(const AudioMix& from, const AudioMix& to,
                             float weight);

class AudioWorld final {
  public:
    AudioWorld();
    explicit AudioWorld(const AudioWorldConfig& config);
    ~AudioWorld();

    AudioWorld(AudioWorld&&) noexcept;
    AudioWorld& operator=(AudioWorld&&) noexcept;
    AudioWorld(const AudioWorld&) = delete;
    AudioWorld& operator=(const AudioWorld&) = delete;

    [[nodiscard]] const AudioWorldConfig& config() const noexcept;
    [[nodiscard]] AudioBackendKind backend() const noexcept;
    [[nodiscard]] const std::string& diagnostic() const noexcept;
    [[nodiscard]] std::uint32_t sample_rate() const noexcept;
    [[nodiscard]] AudioFrames clock() const noexcept;
    [[nodiscard]] const AudioStats& stats() const noexcept;

    [[nodiscard]] AudioClipHandle add_clip(AudioClip clip);
    [[nodiscard]] AudioClipHandle
    add_streaming_clip(std::filesystem::path path);
    [[nodiscard]] bool clip_streams(AudioClipHandle handle) const noexcept;
    [[nodiscard]] bool has_clip(AudioClipHandle handle) const noexcept;
    [[nodiscard]] const AudioClipInfo& clip_info(AudioClipHandle handle) const;
    void destroy_clip(AudioClipHandle handle);
    [[nodiscard]] std::span<const AudioClipHandle> clips() const noexcept;

    [[nodiscard]] AudioResourceHandle
    add_resource(AudioResourceAsset asset,
                 std::span<const AudioClipHandle> clips);
    [[nodiscard]] AudioResourceHandle add_clip_resource(AudioClipHandle clip);
    [[nodiscard]] bool has_resource(AudioResourceHandle handle) const noexcept;
    void destroy_resource(AudioResourceHandle handle);
    [[nodiscard]] std::span<const AudioResourceHandle>
    resources() const noexcept;
    [[nodiscard]] AudioClipHandle
    resource_clip(AudioResourceHandle handle) const;
    [[nodiscard]] AudioClipHandle find_asset_clip(Guid asset) const noexcept;
    void bind_asset_clip(Guid asset, AudioClipHandle handle);
    [[nodiscard]] AudioResourceHandle
    find_asset_resource(Guid asset) const noexcept;
    void bind_asset_resource(Guid asset, AudioResourceHandle handle);

    [[nodiscard]] AudioBusId create_bus(std::string name);
    [[nodiscard]] AudioBusId find_bus(std::string_view name) const noexcept;
    [[nodiscard]] bool has_bus(AudioBusId id) const noexcept;
    [[nodiscard]] AudioBus& bus(AudioBusId id);
    [[nodiscard]] const AudioBus& bus(AudioBusId id) const;
    [[nodiscard]] std::span<const AudioBusId> buses() const noexcept;
    [[nodiscard]] AudioBusId master_bus() const noexcept;

    [[nodiscard]] AudioSourceHandle create_source();
    [[nodiscard]] bool has_source(AudioSourceHandle handle) const noexcept;
    [[nodiscard]] AudioSource& source(AudioSourceHandle handle);
    [[nodiscard]] const AudioSource& source(AudioSourceHandle handle) const;
    void destroy_source(AudioSourceHandle handle);
    [[nodiscard]] std::span<const AudioSourceHandle> sources() const noexcept;

    [[nodiscard]] AudioListenerHandle create_listener();
    [[nodiscard]] bool has_listener(AudioListenerHandle handle) const noexcept;
    [[nodiscard]] AudioListener& listener(AudioListenerHandle handle);
    [[nodiscard]] const AudioListener&
    listener(AudioListenerHandle handle) const;
    void destroy_listener(AudioListenerHandle handle);
    [[nodiscard]] std::span<const AudioListenerHandle>
    listeners() const noexcept;
    void set_active_listener(AudioListenerHandle handle);
    [[nodiscard]] AudioListenerHandle active_listener() const noexcept;
    [[nodiscard]] const AudioListener* find_active_listener() const noexcept;

    [[nodiscard]] AudioZoneHandle create_zone();
    [[nodiscard]] bool has_zone(AudioZoneHandle handle) const noexcept;
    [[nodiscard]] AudioZone& zone(AudioZoneHandle handle);
    [[nodiscard]] const AudioZone& zone(AudioZoneHandle handle) const;
    void destroy_zone(AudioZoneHandle handle);
    [[nodiscard]] std::span<const AudioZoneHandle> zones() const noexcept;
    void set_default_environment(const AudioEnvironment& environment);
    [[nodiscard]] const AudioEnvironment& default_environment() const noexcept;
    [[nodiscard]] const AudioEnvironment& environment() const noexcept;
    void reset_environment();

    [[nodiscard]] AudioObstructionSettings& obstruction_settings() noexcept;
    [[nodiscard]] const AudioObstructionSettings&
    obstruction_settings() const noexcept;
    [[nodiscard]] std::span<const AudioObstructionQuery>
    obstruction_queries() const noexcept;
    void set_obstruction(AudioSourceHandle handle, float obstruction);

    [[nodiscard]] AudioPlaybackHandle play(AudioSourceHandle handle);
    [[nodiscard]] AudioPlaybackHandle play_scheduled(AudioSourceHandle handle,
                                                     AudioFrames start);
    [[nodiscard]] AudioPlaybackHandle play_one_shot(const AudioOneShot& shot);
    void pause(AudioPlaybackHandle handle);
    void resume(AudioPlaybackHandle handle);
    void stop(AudioPlaybackHandle handle);
    void stop_source(AudioSourceHandle handle);
    void stop_all();
    [[nodiscard]] AudioPlaybackStatus
    status(AudioPlaybackHandle handle) const noexcept;
    [[nodiscard]] std::span<const AudioPlaybackHandle>
    playbacks() const noexcept;
    [[nodiscard]] std::span<const AudioPlaybackHandle>
    finished() const noexcept;

    void set_mix(const AudioMix& mix, float seconds = 0.0F);
    void clear_mix(float seconds = 0.0F);
    [[nodiscard]] const AudioMix& mix() const noexcept;
    [[nodiscard]] const AudioMix& target_mix() const noexcept;
    [[nodiscard]] bool mixing() const noexcept;

    void set_master_gain(float gain);
    [[nodiscard]] float master_gain() const noexcept;
    void set_suspended(bool suspended);
    [[nodiscard]] bool suspended() const noexcept;

    void update(float delta_seconds);
    std::size_t render(std::span<float> interleaved_stereo);

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
