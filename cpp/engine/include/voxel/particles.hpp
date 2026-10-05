#pragma once

#include <cstdint>
#include <memory>
#include <optional>
#include <span>
#include <vector>
#include <voxel/guid.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/particle_effect.hpp>

namespace voxel {

/**
 * Longest simulation step; larger deltas are subdivided.
 */
inline constexpr float particle_max_step_seconds = 1.0F / 60.0F;
/**
 * Step length used when preprocessing an effect.
 */
inline constexpr float particle_preprocess_step_seconds = 1.0F / 30.0F;

/**
 * State of one simulated particle.
 */
struct Particle {
    Vec3 position{};
    Vec3 velocity{};
    Vec3 origin{};
    Vec3 axis{0.0F, 1.0F, 0.0F};
    ParticleColor color{};
    Color tint{};
    float angle{};
    float spin{};
    float size{};
    float age{};
    float lifetime{};
    float sub_timer{};
    std::uint32_t seed{};
    bool active{};
};

/**
 * A particle emitted manually with explicit state.
 */
struct ParticleSpawn {
    Vec3 position{};
    Vec3 velocity{};
    Color tint{};
};

/**
 * A moving box particles can collide with.
 */
struct ParticleMover {
    Transform transform{};
    Vec3 half_extents{};
    Vec3 velocity{};
    Vec3 angular_velocity{};
};

/**
 * A collision point and surface normal.
 */
struct ParticleContact {
    Vec3 position{};
    Vec3 normal{};
};

/**
 * Interface the simulation uses to sweep particles against the scene.
 */
class ParticleCollider {
  public:
    /**
     * @brief Constructs a collider.
     */
    ParticleCollider() = default;
    /**
     * @brief Destroys the collider.
     */
    virtual ~ParticleCollider() = default;

    ParticleCollider(const ParticleCollider&) = delete;
    ParticleCollider& operator=(const ParticleCollider&) = delete;

    /**
     * @brief Sweeps a point through the scene.
     * @param from Start position.
     * @param to End position.
     * @return The first contact, or nothing if the path is clear.
     */
    [[nodiscard]] virtual std::optional<ParticleContact>
    sweep(Vec3 from, Vec3 to) const = 0;
};

/**
 * Carried motion of a particle field between steps.
 */
struct ParticleFieldState {
    Vec3 travel{};
    Vec3 drift{};
    Vec3 phase{};
    float clock{};

    /**
     * @brief Compares all members for exact equality.
     */
    [[nodiscard]] bool
    operator==(const ParticleFieldState&) const noexcept = default;
};

/**
 * Counters from the most recent advance.
 */
struct ParticleStats {
    std::uint32_t emitters{};
    std::uint32_t simulating{};
    std::uint32_t alive{};
    std::uint32_t collisions{};
};

class ParticleWorld;

/**
 * One running instance of a particle effect.
 */
class ParticleEmitter final {
  public:
    /**
     * @brief Assigns an effect, clearing particles and scheduling a restart if
     * it changed.
     * @param effect Effect handle.
     */
    void set_effect(ParticleEffectHandle effect) noexcept;
    /**
     * @brief Returns the assigned effect.
     */
    [[nodiscard]] ParticleEffectHandle effect() const noexcept;

    /**
     * @brief Enables or disables simulation and drawing.
     * @param enabled New state.
     */
    void set_enabled(bool enabled) noexcept;
    /**
     * @brief Reports whether the emitter is enabled.
     */
    [[nodiscard]] bool enabled() const noexcept;

    /**
     * @brief Pauses or resumes simulation, keeping particles.
     * @param suspended New state.
     */
    void set_suspended(bool suspended) noexcept;
    /**
     * @brief Reports whether simulation is paused.
     */
    [[nodiscard]] bool suspended() const noexcept;

    /**
     * @brief Starts or stops spawning; resuming with no live particles restarts
     * the effect.
     * @param emitting New state.
     */
    void set_emitting(bool emitting) noexcept;
    /**
     * @brief Reports whether the emitter is spawning.
     */
    [[nodiscard]] bool emitting() const noexcept;

    /**
     * @brief Sets the simulation time multiplier.
     * @param scale Multiplier.
     */
    void set_speed_scale(float scale) noexcept;
    /**
     * @brief Returns the simulation time multiplier.
     */
    [[nodiscard]] float speed_scale() const noexcept;

    /**
     * @brief Sets the fraction of the effect's amount to emit.
     * @param ratio Fraction, typically in [0, 1].
     */
    void set_amount_ratio(float ratio) noexcept;
    /**
     * @brief Returns the amount fraction.
     */
    [[nodiscard]] float amount_ratio() const noexcept;

    /**
     * @brief Sets the colour multiplied into every particle.
     * @param tint New tint.
     */
    void set_tint(Color tint) noexcept;
    /**
     * @brief Returns the tint.
     */
    [[nodiscard]] Color tint() const noexcept;

    /**
     * @brief Sets the random seed used from the next restart.
     * @param seed New seed.
     */
    void set_seed(std::uint32_t seed) noexcept;
    /**
     * @brief Returns the random seed.
     */
    [[nodiscard]] std::uint32_t seed() const noexcept;

    /**
     * @brief Schedules a restart and resumes emitting.
     */
    void restart() noexcept;
    /**
     * @brief Queues extra particles to spawn on the next step.
     * @param count Number of particles.
     */
    void burst(std::uint32_t count) noexcept;
    /**
     * @brief Queues a particle with explicit state; ignored beyond the effect
     * amount limit.
     * @param spawn Initial particle state.
     */
    void emit(const ParticleSpawn& spawn);
    /**
     * @brief Deactivates every live particle.
     */
    void clear() noexcept;

    /**
     * @brief Moves the emitter; its velocity is derived from the motion on the
     * next step.
     * @param transform New world transform.
     */
    void set_transform(const Transform& transform) noexcept;
    /**
     * @brief Moves the emitter without implying velocity.
     * @param transform New world transform.
     */
    void teleport(const Transform& transform) noexcept;
    /**
     * @brief Returns the world transform.
     */
    [[nodiscard]] const Transform& transform() const noexcept;
    /**
     * @brief Returns the emitter velocity derived from its motion.
     */
    [[nodiscard]] Vec3 velocity() const noexcept;

    /**
     * @brief Returns the field's carried motion.
     */
    [[nodiscard]] const ParticleFieldState& field_state() const noexcept;
    /**
     * @brief Returns the main particle storage, including inactive slots.
     */
    [[nodiscard]] std::span<const Particle> particles() const noexcept;
    /**
     * @brief Returns the sub emitter particle storage, including inactive
     * slots.
     */
    [[nodiscard]] std::span<const Particle> sub_particles() const noexcept;
    /**
     * @brief Returns the number of live particles.
     */
    [[nodiscard]] std::uint32_t alive() const noexcept;
    /**
     * @brief Reports whether the emitter is emitting or has live particles.
     */
    [[nodiscard]] bool active() const noexcept;
    /**
     * @brief Returns the simulated time since the last restart in seconds.
     */
    [[nodiscard]] float elapsed() const noexcept;
    /**
     * @brief Returns the world bounds of live particles, or nothing if there
     * are none.
     */
    [[nodiscard]] std::optional<Aabb> bounds() const noexcept;

  private:
    friend class ParticleWorld;

    std::vector<Particle> particles_;
    std::vector<Particle> sub_particles_;
    std::vector<ParticleSpawn> pending_spawns_;
    Transform transform_{};
    Transform previous_transform_{};
    Vec3 velocity_{};
    Color tint_{};
    ParticleFieldState field_state_{};
    ParticleEffectHandle effect_{};
    std::uint64_t effect_version_{};
    std::uint64_t sub_version_{};
    std::uint64_t cycle_{};
    std::uint32_t seed_{};
    std::uint32_t current_seed_{};
    std::uint32_t restarts_{};
    std::uint32_t burst_pending_{};
    std::uint32_t bursts_{};
    std::uint32_t sub_cursor_{};
    std::uint32_t emit_cursor_{};
    std::uint32_t alive_{};
    float phase_{};
    float elapsed_{};
    float idle_{};
    float speed_scale_{1.0F};
    float amount_ratio_{1.0F};
    bool enabled_{true};
    bool suspended_{};
    bool emitting_{true};
    bool restart_pending_{true};
    bool moved_{};
    bool local_{};
};

/**
 * Owns particle effects and emitters and simulates them.
 */
class ParticleWorld final {
  public:
    /**
     * @brief Creates an empty world.
     */
    ParticleWorld();
    /**
     * @brief Destroys the world.
     */
    ~ParticleWorld();

    /**
     * @brief Move-constructs a world; handles remain valid.
     */
    ParticleWorld(ParticleWorld&&) noexcept;
    /**
     * @brief Move-assigns a world, replacing this one.
     */
    ParticleWorld& operator=(ParticleWorld&&) noexcept;
    ParticleWorld(const ParticleWorld&) = delete;
    ParticleWorld& operator=(const ParticleWorld&) = delete;

    /**
     * @brief Registers an effect.
     * @param effect Effect to copy in.
     * @param sub_effect Effect its sub emitter spawns, if any.
     * @return Handle of the new effect.
     */
    [[nodiscard]] ParticleEffectHandle
    add_effect(ParticleEffectAsset effect,
               ParticleEffectHandle sub_effect = {});
    /**
     * @brief Reports whether a handle refers to a live effect.
     */
    [[nodiscard]] bool has_effect(ParticleEffectHandle handle) const noexcept;
    /**
     * @brief Returns an effect.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] const ParticleEffectAsset&
    effect(ParticleEffectHandle handle) const;
    /**
     * @brief Replaces an effect's data in place, so emitters pick up the
     * change.
     * @param handle Live effect.
     * @param effect New data.
     * @param sub_effect New sub emitter effect, if any.
     */
    void replace_effect(ParticleEffectHandle handle, ParticleEffectAsset effect,
                        ParticleEffectHandle sub_effect = {});
    /**
     * @brief Removes an effect and its asset bindings.
     */
    void destroy_effect(ParticleEffectHandle handle);
    /**
     * @brief Returns the handles of all live effects.
     */
    [[nodiscard]] std::span<const ParticleEffectHandle>
    effects() const noexcept;
    /**
     * @brief Finds the live effect bound to an asset.
     * @return The handle, or an empty handle if unbound or destroyed.
     */
    [[nodiscard]] ParticleEffectHandle
    find_asset_effect(Guid asset) const noexcept;
    /**
     * @brief Binds an asset id to an effect, replacing any earlier binding of
     * that asset.
     * @param asset Asset id.
     * @param handle Effect handle.
     */
    void bind_asset_effect(Guid asset, ParticleEffectHandle handle);
    /**
     * @brief Returns the sub emitter effect of an effect, or an empty handle if
     * none or not live.
     */
    [[nodiscard]] ParticleEffectHandle
    sub_effect(ParticleEffectHandle handle) const noexcept;

    /**
     * @brief Creates an emitter and returns its handle.
     */
    [[nodiscard]] ParticleEmitterHandle create_emitter();
    /**
     * @brief Reports whether a handle refers to a live emitter.
     */
    [[nodiscard]] bool has_emitter(ParticleEmitterHandle handle) const noexcept;
    /**
     * @brief Returns an emitter.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] ParticleEmitter& emitter(ParticleEmitterHandle handle);
    /**
     * @brief Returns an emitter.
     * @throws std::out_of_range If the handle is not live.
     */
    [[nodiscard]] const ParticleEmitter&
    emitter(ParticleEmitterHandle handle) const;
    /**
     * @brief Destroys an emitter.
     */
    void destroy_emitter(ParticleEmitterHandle handle);
    /**
     * @brief Returns the handles of all live emitters.
     */
    [[nodiscard]] std::span<const ParticleEmitterHandle>
    emitters() const noexcept;

    /**
     * @brief Sets the wind velocity applied to wind-influenced particles.
     * @param velocity World-space velocity in meters per second.
     */
    void set_wind(Vec3 velocity) noexcept;
    /**
     * @brief Returns the wind velocity.
     */
    [[nodiscard]] Vec3 wind() const noexcept;

    /**
     * @brief Simulates every emitter, in handle index order, and refreshes the
     * stats.
     * @param delta_seconds Time to advance.
     * @param collider Scene collision, or null for none.
     * @param movers Moving boxes particles collide with.
     */
    void advance(float delta_seconds,
                 const ParticleCollider* collider = nullptr,
                 std::span<const ParticleMover> movers = {});
    /**
     * @brief Simulates a single emitter.
     * @param handle Live emitter.
     * @param delta_seconds Time to advance.
     * @param collider Scene collision, or null for none.
     * @param movers Moving boxes particles collide with.
     * @throws std::out_of_range If the handle is not live.
     */
    void advance(ParticleEmitterHandle handle, float delta_seconds,
                 const ParticleCollider* collider = nullptr,
                 std::span<const ParticleMover> movers = {});

    /**
     * @brief Returns the counters of the last world advance.
     */
    [[nodiscard]] const ParticleStats& stats() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
