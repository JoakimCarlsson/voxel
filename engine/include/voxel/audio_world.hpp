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

/** @brief Where mixed audio goes. */
enum class AudioBackendKind : std::uint8_t { Null, Offline, Device };

/**
 * @brief Returns the serialized key for a backend kind.
 * @param kind Backend kind.
 * @return Stable text key.
 */
[[nodiscard]] std::string_view
audio_backend_key(AudioBackendKind kind) noexcept;

/** @brief Configuration of an audio world. */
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

/** @brief A sound emitter in the world. */
class AudioSource final {
  public:
    /**
     * @brief Enables or disables the source.
     * @param enabled True to enable.
     */
    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    /**
     * @brief Tells whether the source is enabled.
     * @return True when enabled.
     */
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    /**
     * @brief Sets the resource played.
     * @param resource Resource handle.
     */
    void set_resource(AudioResourceHandle resource) noexcept {
        resource_ = resource;
    }
    /**
     * @brief Returns the resource played.
     * @return Resource handle.
     */
    [[nodiscard]] AudioResourceHandle resource() const noexcept {
        return resource_;
    }

    /**
     * @brief Sets the bus the source plays on.
     * @param bus Bus identifier.
     */
    void set_bus(AudioBusId bus) noexcept {
        bus_ = bus;
    }
    /**
     * @brief Returns the bus the source plays on.
     * @return Bus identifier.
     */
    [[nodiscard]] AudioBusId bus() const noexcept {
        return bus_;
    }

    /**
     * @brief Sets the source gain, clamped to a valid range.
     * @param gain Linear gain.
     */
    void set_gain(float gain) noexcept;
    /**
     * @brief Returns the source gain.
     * @return Linear gain.
     */
    [[nodiscard]] float gain() const noexcept {
        return gain_;
    }

    /**
     * @brief Sets the pitch multiplier, clamped to a valid range.
     * @param pitch Pitch multiplier.
     */
    void set_pitch(float pitch) noexcept;
    /**
     * @brief Returns the pitch multiplier.
     * @return Pitch multiplier.
     */
    [[nodiscard]] float pitch() const noexcept {
        return pitch_;
    }

    /**
     * @brief Sets whether playback loops.
     * @param looping True to loop.
     */
    void set_looping(bool looping) noexcept {
        looping_ = looping;
    }
    /**
     * @brief Tells whether playback loops.
     * @return True when looping.
     */
    [[nodiscard]] bool looping() const noexcept {
        return looping_;
    }

    /**
     * @brief Sets whether the sound is positioned in space.
     * @param spatial True for spatial playback.
     */
    void set_spatial(bool spatial) noexcept {
        spatial_ = spatial;
    }
    /**
     * @brief Tells whether the sound is positioned in space.
     * @return True when spatial.
     */
    [[nodiscard]] bool spatial() const noexcept {
        return spatial_;
    }

    /**
     * @brief Sets the distance attenuation.
     * @param attenuation Attenuation settings.
     */
    void set_attenuation(const AudioAttenuation& attenuation) noexcept;
    /**
     * @brief Returns the distance attenuation.
     * @return Attenuation settings.
     */
    [[nodiscard]] const AudioAttenuation& attenuation() const noexcept {
        return attenuation_;
    }

    /**
     * @brief Sets the directional cone.
     * @param cone Cone settings.
     */
    void set_cone(const AudioCone& cone) noexcept;
    /**
     * @brief Returns the directional cone.
     * @return Cone settings.
     */
    [[nodiscard]] const AudioCone& cone() const noexcept {
        return cone_;
    }

    /**
     * @brief Enables or disables Doppler shift.
     * @param enabled True to enable.
     */
    void set_doppler(bool enabled) noexcept {
        doppler_ = enabled;
    }
    /**
     * @brief Tells whether Doppler shift is enabled.
     * @return True when enabled.
     */
    [[nodiscard]] bool doppler() const noexcept {
        return doppler_;
    }

    /**
     * @brief Sets the Doppler strength.
     * @param scale Doppler multiplier.
     */
    void set_doppler_scale(float scale) noexcept;
    /**
     * @brief Returns the Doppler strength.
     * @return Doppler multiplier.
     */
    [[nodiscard]] float doppler_scale() const noexcept {
        return doppler_scale_;
    }

    /**
     * @brief Sets the voice priority used when voices are stolen.
     * @param priority Higher values survive longer.
     */
    void set_priority(std::int32_t priority) noexcept {
        priority_ = priority;
    }
    /**
     * @brief Returns the voice priority.
     * @return Priority.
     */
    [[nodiscard]] std::int32_t priority() const noexcept {
        return priority_;
    }

    /**
     * @brief Sets the reverb send level.
     * @param send Send level.
     */
    void set_reverb_send(float send) noexcept;
    /**
     * @brief Returns the reverb send level.
     * @return Send level.
     */
    [[nodiscard]] float reverb_send() const noexcept {
        return reverb_send_;
    }

    /**
     * @brief Sets the world transform, deriving velocity when none is supplied.
     * @param transform World transform.
     */
    void set_transform(const Transform& transform) noexcept;
    /**
     * @brief Returns the world transform.
     * @return World transform.
     */
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    /**
     * @brief Sets the world position.
     * @param position World position.
     */
    void set_position(Vec3 position) noexcept;
    /**
     * @brief Returns the world position.
     * @return World position.
     */
    [[nodiscard]] Vec3 position() const noexcept {
        return transform_.origin;
    }

    /**
     * @brief Sets an explicit velocity for Doppler shift.
     * @param velocity Velocity in meters per second.
     */
    void set_velocity(Vec3 velocity) noexcept {
        velocity_ = velocity;
        velocity_supplied_ = true;
    }
    /**
     * @brief Returns the velocity.
     * @return Velocity in meters per second.
     */
    [[nodiscard]] Vec3 velocity() const noexcept {
        return velocity_;
    }
    /**
     * @brief Sets the transform without deriving a velocity from the jump.
     * @param transform World transform.
     */
    void teleport(const Transform& transform) noexcept;

    /**
     * @brief Sets the obstruction target.
     * @param obstruction Obstruction from 0 to 1.
     */
    void set_obstruction(float obstruction) noexcept;
    /**
     * @brief Returns the obstruction target.
     * @return Obstruction from 0 to 1.
     */
    [[nodiscard]] float obstruction() const noexcept {
        return obstruction_;
    }

    /**
     * @brief Enables or disables obstruction queries for the source.
     * @param enabled True to enable.
     */
    void set_occlusion_enabled(bool enabled) noexcept {
        occlusion_enabled_ = enabled;
    }
    /**
     * @brief Tells whether obstruction queries are enabled.
     * @return True when enabled.
     */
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

/** @brief The point sounds are heard from. */
class AudioListener final {
  public:
    /**
     * @brief Enables or disables the listener.
     * @param enabled True to enable.
     */
    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    /**
     * @brief Tells whether the listener is enabled.
     * @return True when enabled.
     */
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    /**
     * @brief Sets the world transform, deriving velocity when none is supplied.
     * @param transform World transform.
     */
    void set_transform(const Transform& transform) noexcept;
    /**
     * @brief Returns the world transform.
     * @return World transform.
     */
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    /**
     * @brief Sets the transform without deriving a velocity from the jump.
     * @param transform World transform.
     */
    void teleport(const Transform& transform) noexcept;

    /**
     * @brief Sets an explicit velocity for Doppler shift.
     * @param velocity Velocity in meters per second.
     */
    void set_velocity(Vec3 velocity) noexcept {
        velocity_ = velocity;
        velocity_supplied_ = true;
    }
    /**
     * @brief Returns the velocity.
     * @return Velocity in meters per second.
     */
    [[nodiscard]] Vec3 velocity() const noexcept {
        return velocity_;
    }

    /**
     * @brief Sets the listener gain.
     * @param gain Linear gain.
     */
    void set_gain(float gain) noexcept;
    /**
     * @brief Returns the listener gain.
     * @return Linear gain.
     */
    [[nodiscard]] float gain() const noexcept {
        return gain_;
    }

    /**
     * @brief Returns the forward direction.
     * @return Unit vector.
     */
    [[nodiscard]] Vec3 forward() const noexcept {
        return -transform_.basis.z;
    }
    /**
     * @brief Returns the up direction.
     * @return Unit vector.
     */
    [[nodiscard]] Vec3 up() const noexcept {
        return transform_.basis.y;
    }
    /**
     * @brief Returns the right direction.
     * @return Unit vector.
     */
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

/** @brief A named mixing bus. */
class AudioBus final {
  public:
    /**
     * @brief Creates a bus.
     * @param id Bus identifier.
     * @param name Bus name.
     */
    AudioBus(AudioBusId id, std::string name)
        : id_{id}, name_{std::move(name)} {}

    /**
     * @brief Returns the bus name.
     * @return Name.
     */
    [[nodiscard]] const std::string& name() const noexcept {
        return name_;
    }
    /**
     * @brief Returns the bus identifier.
     * @return Identifier.
     */
    [[nodiscard]] AudioBusId id() const noexcept {
        return id_;
    }

    /**
     * @brief Sets the bus gain.
     * @param gain Linear gain.
     */
    void set_gain(float gain) noexcept;
    /**
     * @brief Returns the bus gain.
     * @return Linear gain.
     */
    [[nodiscard]] float gain() const noexcept {
        return settings_.gain;
    }
    /**
     * @brief Mutes or unmutes the bus.
     * @param muted True to mute.
     */
    void set_muted(bool muted) noexcept {
        settings_.muted = muted;
    }
    /**
     * @brief Tells whether the bus is muted.
     * @return True when muted.
     */
    [[nodiscard]] bool muted() const noexcept {
        return settings_.muted;
    }
    /**
     * @brief Sets the low pass cutoff.
     * @param cutoff Cutoff from 0 (closed) to 1 (open).
     */
    void set_low_pass(float cutoff) noexcept;
    /**
     * @brief Returns the low pass cutoff.
     * @return Cutoff from 0 to 1.
     */
    [[nodiscard]] float low_pass() const noexcept {
        return settings_.low_pass;
    }
    /**
     * @brief Sets the reverb send level.
     * @param send Send level.
     */
    void set_reverb_send(float send) noexcept;
    /**
     * @brief Returns the reverb send level.
     * @return Send level.
     */
    [[nodiscard]] float reverb_send() const noexcept {
        return settings_.reverb_send;
    }
    /**
     * @brief Returns all bus settings.
     * @return The settings.
     */
    [[nodiscard]] const AudioBusSettings& settings() const noexcept {
        return settings_;
    }

  private:
    friend class AudioWorld;

    AudioBusId id_{};
    std::string name_;
    AudioBusSettings settings_{};
};

/** @brief A named set of bus levels. */
struct AudioMix {
    std::string name;
    float master_gain{1.0F};
    std::vector<AudioMixBus> buses;

    /**
     * @brief Finds the entry for a bus.
     * @param bus Bus identifier.
     * @return Pointer to the entry, or null when absent.
     */
    [[nodiscard]] const AudioMixBus* find(AudioBusId bus) const noexcept;
    /**
     * @brief Adds or replaces the entry for a bus.
     * @param bus Bus identifier.
     * @param settings Levels to store.
     */
    void set(AudioBusId bus, const AudioMixBus& settings);

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool operator==(const AudioMix&) const noexcept = default;
};

/**
 * @brief Interpolates between two mixes.
 * @param from Mix at weight 0.
 * @param to Mix at weight 1.
 * @param weight Blend weight.
 * @return The blended mix.
 */
[[nodiscard]] AudioMix blend(const AudioMix& from, const AudioMix& to,
                             float weight);

/** @brief Owns clips, resources, buses, sources, listeners and zones, and mixes
 * them. */
class AudioWorld final {
  public:
    /** @brief Creates a world with the default configuration. */
    AudioWorld();
    /**
     * @brief Creates a world.
     * @param config World configuration.
     */
    explicit AudioWorld(const AudioWorldConfig& config);
    /** @brief Destroys the world and closes its backend. */
    ~AudioWorld();

    /** @brief Moves a world. */
    AudioWorld(AudioWorld&&) noexcept;
    /** @brief Move-assigns a world. */
    AudioWorld& operator=(AudioWorld&&) noexcept;
    AudioWorld(const AudioWorld&) = delete;
    AudioWorld& operator=(const AudioWorld&) = delete;

    /**
     * @brief Returns the configuration.
     * @return The configuration.
     */
    [[nodiscard]] const AudioWorldConfig& config() const noexcept;
    /**
     * @brief Returns the active backend.
     * @return Backend kind.
     */
    [[nodiscard]] AudioBackendKind backend() const noexcept;
    /**
     * @brief Returns the reason a requested backend was not used.
     * @return Diagnostic text, empty when none.
     */
    [[nodiscard]] const std::string& diagnostic() const noexcept;
    /**
     * @brief Returns the mixing sample rate.
     * @return Sample rate in hertz.
     */
    [[nodiscard]] std::uint32_t sample_rate() const noexcept;
    /**
     * @brief Returns the mixer clock.
     * @return Frames mixed so far.
     */
    [[nodiscard]] AudioFrames clock() const noexcept;
    /**
     * @brief Returns the counters of the latest update.
     * @return The statistics.
     */
    [[nodiscard]] const AudioStats& stats() const noexcept;

    /**
     * @brief Registers a decoded clip.
     * @param clip Clip to store.
     * @return Clip handle.
     */
    [[nodiscard]] AudioClipHandle add_clip(const AudioClip& clip);
    /**
     * @brief Registers a clip streamed from a file.
     * @param path Audio file path.
     * @return Clip handle.
     */
    [[nodiscard]] AudioClipHandle
    add_streaming_clip(const std::filesystem::path& path);
    /**
     * @brief Tells whether a clip streams.
     * @param handle Clip handle.
     * @return True when streamed.
     */
    [[nodiscard]] bool clip_streams(AudioClipHandle handle) const noexcept;
    /**
     * @brief Tells whether a clip handle is live.
     * @param handle Clip handle.
     * @return True when the clip exists.
     */
    [[nodiscard]] bool has_clip(AudioClipHandle handle) const noexcept;
    /**
     * @brief Returns clip information.
     * @param handle Clip handle.
     * @return The information.
     */
    [[nodiscard]] const AudioClipInfo& clip_info(AudioClipHandle handle) const;
    /**
     * @brief Destroys a clip.
     * @param handle Clip handle.
     */
    void destroy_clip(AudioClipHandle handle);
    /**
     * @brief Returns the live clip handles.
     * @return View of clip handles.
     */
    [[nodiscard]] std::span<const AudioClipHandle> clips() const noexcept;

    /**
     * @brief Registers a resource over registered clips.
     * @param asset Resource definition.
     * @param clips Clip handle for each entry.
     * @return Resource handle.
     */
    [[nodiscard]] AudioResourceHandle
    add_resource(const AudioResourceAsset& asset,
                 std::span<const AudioClipHandle> clips);
    /**
     * @brief Registers a resource that plays one clip.
     * @param clip Clip handle.
     * @return Resource handle.
     */
    [[nodiscard]] AudioResourceHandle add_clip_resource(AudioClipHandle clip);
    /**
     * @brief Tells whether a resource handle is live.
     * @param handle Resource handle.
     * @return True when the resource exists.
     */
    [[nodiscard]] bool has_resource(AudioResourceHandle handle) const noexcept;
    /**
     * @brief Destroys a resource.
     * @param handle Resource handle.
     */
    void destroy_resource(AudioResourceHandle handle);
    /**
     * @brief Returns the live resource handles.
     * @return View of resource handles.
     */
    [[nodiscard]] std::span<const AudioResourceHandle>
    resources() const noexcept;
    /**
     * @brief Returns the clip a resource plays first.
     * @param handle Resource handle.
     * @return Clip handle.
     */
    [[nodiscard]] AudioClipHandle
    resource_clip(AudioResourceHandle handle) const;
    /**
     * @brief Finds the clip bound to an asset.
     * @param asset Asset identifier.
     * @return Handle, or an invalid handle when unbound.
     */
    [[nodiscard]] AudioClipHandle find_asset_clip(Guid asset) const noexcept;
    /**
     * @brief Binds an asset identifier to a clip handle.
     * @param asset Asset identifier.
     * @param handle Clip handle.
     */
    void bind_asset_clip(Guid asset, AudioClipHandle handle);
    /**
     * @brief Finds the resource bound to an asset.
     * @param asset Asset identifier.
     * @return Handle, or an invalid handle when unbound.
     */
    [[nodiscard]] AudioResourceHandle
    find_asset_resource(Guid asset) const noexcept;
    /**
     * @brief Binds an asset identifier to a resource handle.
     * @param asset Asset identifier.
     * @param handle Resource handle.
     */
    void bind_asset_resource(Guid asset, AudioResourceHandle handle);

    /**
     * @brief Creates a bus.
     * @param name Bus name.
     * @return Bus identifier.
     */
    [[nodiscard]] AudioBusId create_bus(std::string name);
    /**
     * @brief Finds a bus by name.
     * @param name Bus name.
     * @return Bus identifier, invalid when unknown.
     */
    [[nodiscard]] AudioBusId find_bus(std::string_view name) const noexcept;
    /**
     * @brief Tells whether a bus exists.
     * @param id Bus identifier.
     * @return True when the bus exists.
     */
    [[nodiscard]] bool has_bus(AudioBusId id) const noexcept;
    /**
     * @brief Returns a bus for modification.
     * @param id Bus identifier.
     * @return The bus.
     */
    [[nodiscard]] AudioBus& bus(AudioBusId id);
    /**
     * @brief Returns a bus.
     * @param id Bus identifier.
     * @return The bus.
     */
    [[nodiscard]] const AudioBus& bus(AudioBusId id) const;
    /**
     * @brief Returns all bus identifiers.
     * @return View of bus identifiers.
     */
    [[nodiscard]] std::span<const AudioBusId> buses() const noexcept;
    /**
     * @brief Returns the master bus.
     * @return Bus identifier.
     */
    [[nodiscard]] AudioBusId master_bus() const noexcept;

    /**
     * @brief Creates a source.
     * @return Source handle.
     */
    [[nodiscard]] AudioSourceHandle create_source();
    /**
     * @brief Tells whether a source handle is live.
     * @param handle Source handle.
     * @return True when the source exists.
     */
    [[nodiscard]] bool has_source(AudioSourceHandle handle) const noexcept;
    /**
     * @brief Returns a source for modification.
     * @param handle Source handle.
     * @return The source.
     */
    [[nodiscard]] AudioSource& source(AudioSourceHandle handle);
    /**
     * @brief Returns a source.
     * @param handle Source handle.
     * @return The source.
     */
    [[nodiscard]] const AudioSource& source(AudioSourceHandle handle) const;
    /**
     * @brief Destroys a source and stops its playbacks.
     * @param handle Source handle.
     */
    void destroy_source(AudioSourceHandle handle);
    /**
     * @brief Returns the live source handles.
     * @return View of source handles.
     */
    [[nodiscard]] std::span<const AudioSourceHandle> sources() const noexcept;

    /**
     * @brief Creates a listener.
     * @return Listener handle.
     */
    [[nodiscard]] AudioListenerHandle create_listener();
    /**
     * @brief Tells whether a listener handle is live.
     * @param handle Listener handle.
     * @return True when the listener exists.
     */
    [[nodiscard]] bool has_listener(AudioListenerHandle handle) const noexcept;
    /**
     * @brief Returns a listener for modification.
     * @param handle Listener handle.
     * @return The listener.
     */
    [[nodiscard]] AudioListener& listener(AudioListenerHandle handle);
    /**
     * @brief Returns a listener.
     * @param handle Listener handle.
     * @return The listener.
     */
    [[nodiscard]] const AudioListener&
    listener(AudioListenerHandle handle) const;
    /**
     * @brief Destroys a listener.
     * @param handle Listener handle.
     */
    void destroy_listener(AudioListenerHandle handle);
    /**
     * @brief Returns the live listener handles.
     * @return View of listener handles.
     */
    [[nodiscard]] std::span<const AudioListenerHandle>
    listeners() const noexcept;
    /**
     * @brief Chooses the listener that is heard.
     * @param handle Listener handle.
     */
    void set_active_listener(AudioListenerHandle handle);
    /**
     * @brief Returns the chosen listener.
     * @return Listener handle.
     */
    [[nodiscard]] AudioListenerHandle active_listener() const noexcept;
    /**
     * @brief Returns the listener used for mixing.
     * @return Pointer to the listener, or null when none is usable.
     */
    [[nodiscard]] const AudioListener* find_active_listener() const noexcept;

    /**
     * @brief Creates a zone.
     * @return Zone handle.
     */
    [[nodiscard]] AudioZoneHandle create_zone();
    /**
     * @brief Tells whether a zone handle is live.
     * @param handle Zone handle.
     * @return True when the zone exists.
     */
    [[nodiscard]] bool has_zone(AudioZoneHandle handle) const noexcept;
    /**
     * @brief Returns a zone for modification.
     * @param handle Zone handle.
     * @return The zone.
     */
    [[nodiscard]] AudioZone& zone(AudioZoneHandle handle);
    /**
     * @brief Returns a zone.
     * @param handle Zone handle.
     * @return The zone.
     */
    [[nodiscard]] const AudioZone& zone(AudioZoneHandle handle) const;
    /**
     * @brief Destroys a zone.
     * @param handle Zone handle.
     */
    void destroy_zone(AudioZoneHandle handle);
    /**
     * @brief Returns the live zone handles.
     * @return View of zone handles.
     */
    [[nodiscard]] std::span<const AudioZoneHandle> zones() const noexcept;
    /**
     * @brief Sets the environment used outside every zone.
     * @param environment Environment to use.
     */
    void set_default_environment(const AudioEnvironment& environment);
    /**
     * @brief Returns the environment used outside every zone.
     * @return The environment.
     */
    [[nodiscard]] const AudioEnvironment& default_environment() const noexcept;
    /**
     * @brief Returns the environment currently applied at the listener.
     * @return The blended environment.
     */
    [[nodiscard]] const AudioEnvironment& environment() const noexcept;
    /** @brief Snaps the applied environment to the default. */
    void reset_environment();

    /**
     * @brief Returns the obstruction settings for modification.
     * @return The settings.
     */
    [[nodiscard]] AudioObstructionSettings& obstruction_settings() noexcept;
    /**
     * @brief Returns the obstruction settings.
     * @return The settings.
     */
    [[nodiscard]] const AudioObstructionSettings&
    obstruction_settings() const noexcept;
    /**
     * @brief Returns the obstruction queries the world wants answered.
     * @return View of queries.
     */
    [[nodiscard]] std::span<const AudioObstructionQuery>
    obstruction_queries() const noexcept;
    /**
     * @brief Supplies the result of an obstruction query.
     * @param handle Source handle.
     * @param obstruction Obstruction from 0 to 1.
     */
    void set_obstruction(AudioSourceHandle handle, float obstruction);

    /**
     * @brief Starts a source.
     * @param handle Source handle.
     * @return Playback handle.
     */
    [[nodiscard]] AudioPlaybackHandle play(AudioSourceHandle handle);
    /**
     * @brief Starts a source at a future time.
     * @param handle Source handle.
     * @param start World clock frame to start on.
     * @return Playback handle.
     */
    [[nodiscard]] AudioPlaybackHandle play_scheduled(AudioSourceHandle handle,
                                                     AudioFrames start);
    /**
     * @brief Plays a fire-and-forget sound.
     * @param shot Sound parameters.
     * @return Playback handle.
     */
    [[nodiscard]] AudioPlaybackHandle play_one_shot(const AudioOneShot& shot);
    /**
     * @brief Pauses a playback.
     * @param handle Playback handle.
     */
    void pause(AudioPlaybackHandle handle);
    /**
     * @brief Resumes a paused playback.
     * @param handle Playback handle.
     */
    void resume(AudioPlaybackHandle handle);
    /**
     * @brief Stops a playback.
     * @param handle Playback handle.
     */
    void stop(AudioPlaybackHandle handle);
    /**
     * @brief Stops every playback of a source.
     * @param handle Source handle.
     */
    void stop_source(AudioSourceHandle handle);
    /** @brief Stops every playback. */
    void stop_all();
    /**
     * @brief Reports the state of a playback.
     * @param handle Playback handle.
     * @return Status, invalid state for unknown handles.
     */
    [[nodiscard]] AudioPlaybackStatus
    status(AudioPlaybackHandle handle) const noexcept;
    /**
     * @brief Returns the live playback handles.
     * @return View of playback handles.
     */
    [[nodiscard]] std::span<const AudioPlaybackHandle>
    playbacks() const noexcept;
    /**
     * @brief Returns the playbacks that finished in the last update.
     * @return View of playback handles.
     */
    [[nodiscard]] std::span<const AudioPlaybackHandle>
    finished() const noexcept;

    /**
     * @brief Applies a mix, optionally fading to it.
     * @param mix Target mix.
     * @param seconds Fade duration.
     */
    void set_mix(const AudioMix& mix, float seconds = 0.0F);
    /**
     * @brief Removes the mix, optionally fading back.
     * @param seconds Fade duration.
     */
    void clear_mix(float seconds = 0.0F);
    /**
     * @brief Returns the mix currently applied.
     * @return The mix.
     */
    [[nodiscard]] const AudioMix& mix() const noexcept;
    /**
     * @brief Returns the mix being faded to.
     * @return The mix.
     */
    [[nodiscard]] const AudioMix& target_mix() const noexcept;
    /**
     * @brief Tells whether a mix fade is in progress.
     * @return True while fading.
     */
    [[nodiscard]] bool mixing() const noexcept;

    /**
     * @brief Sets the master gain.
     * @param gain Linear gain.
     */
    void set_master_gain(float gain);
    /**
     * @brief Returns the master gain.
     * @return Linear gain.
     */
    [[nodiscard]] float master_gain() const noexcept;
    /**
     * @brief Suspends or resumes mixing.
     * @param suspended True to suspend.
     */
    void set_suspended(bool suspended);
    /**
     * @brief Tells whether mixing is suspended.
     * @return True when suspended.
     */
    [[nodiscard]] bool suspended() const noexcept;

    /**
     * @brief Advances world state such as zones, mixes and playbacks.
     * @param delta_seconds Time step.
     */
    void update(float delta_seconds);
    /**
     * @brief Mixes audio into a buffer.
     * @param interleaved_stereo Destination of interleaved stereo frames.
     * @return Number of frames written.
     */
    std::size_t render(std::span<float> interleaved_stereo);

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
