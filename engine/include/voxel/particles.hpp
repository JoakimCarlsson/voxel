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

inline constexpr float particle_max_step_seconds = 1.0F / 60.0F;
inline constexpr float particle_preprocess_step_seconds = 1.0F / 30.0F;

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

struct ParticleSpawn {
    Vec3 position{};
    Vec3 velocity{};
    Color tint{};
};

struct ParticleMover {
    Transform transform{};
    Vec3 half_extents{};
    Vec3 velocity{};
    Vec3 angular_velocity{};
};

struct ParticleContact {
    Vec3 position{};
    Vec3 normal{};
};

class ParticleCollider {
  public:
    ParticleCollider() = default;
    virtual ~ParticleCollider() = default;

    ParticleCollider(const ParticleCollider&) = delete;
    ParticleCollider& operator=(const ParticleCollider&) = delete;

    [[nodiscard]] virtual std::optional<ParticleContact>
    sweep(Vec3 from, Vec3 to) const = 0;
};

struct ParticleFieldState {
    Vec3 travel{};
    Vec3 drift{};
    Vec3 phase{};
    float clock{};

    [[nodiscard]] bool
    operator==(const ParticleFieldState&) const noexcept = default;
};

struct ParticleStats {
    std::uint32_t emitters{};
    std::uint32_t simulating{};
    std::uint32_t alive{};
    std::uint32_t collisions{};
};

class ParticleWorld;

class ParticleEmitter final {
  public:
    void set_effect(ParticleEffectHandle effect) noexcept;
    [[nodiscard]] ParticleEffectHandle effect() const noexcept;

    void set_enabled(bool enabled) noexcept;
    [[nodiscard]] bool enabled() const noexcept;

    void set_suspended(bool suspended) noexcept;
    [[nodiscard]] bool suspended() const noexcept;

    void set_emitting(bool emitting) noexcept;
    [[nodiscard]] bool emitting() const noexcept;

    void set_speed_scale(float scale) noexcept;
    [[nodiscard]] float speed_scale() const noexcept;

    void set_amount_ratio(float ratio) noexcept;
    [[nodiscard]] float amount_ratio() const noexcept;

    void set_tint(Color tint) noexcept;
    [[nodiscard]] Color tint() const noexcept;

    void set_seed(std::uint32_t seed) noexcept;
    [[nodiscard]] std::uint32_t seed() const noexcept;

    void restart() noexcept;
    void burst(std::uint32_t count) noexcept;
    void emit(const ParticleSpawn& spawn);
    void clear() noexcept;

    void set_transform(const Transform& transform) noexcept;
    void teleport(const Transform& transform) noexcept;
    [[nodiscard]] const Transform& transform() const noexcept;
    [[nodiscard]] Vec3 velocity() const noexcept;

    [[nodiscard]] const ParticleFieldState& field_state() const noexcept;
    [[nodiscard]] std::span<const Particle> particles() const noexcept;
    [[nodiscard]] std::span<const Particle> sub_particles() const noexcept;
    [[nodiscard]] std::uint32_t alive() const noexcept;
    [[nodiscard]] bool active() const noexcept;
    [[nodiscard]] float elapsed() const noexcept;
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

class ParticleWorld final {
  public:
    ParticleWorld();
    ~ParticleWorld();

    ParticleWorld(ParticleWorld&&) noexcept;
    ParticleWorld& operator=(ParticleWorld&&) noexcept;
    ParticleWorld(const ParticleWorld&) = delete;
    ParticleWorld& operator=(const ParticleWorld&) = delete;

    [[nodiscard]] ParticleEffectHandle
    add_effect(ParticleEffectAsset effect,
               ParticleEffectHandle sub_effect = {});
    [[nodiscard]] bool has_effect(ParticleEffectHandle handle) const noexcept;
    [[nodiscard]] const ParticleEffectAsset&
    effect(ParticleEffectHandle handle) const;
    void replace_effect(ParticleEffectHandle handle, ParticleEffectAsset effect,
                        ParticleEffectHandle sub_effect = {});
    void destroy_effect(ParticleEffectHandle handle);
    [[nodiscard]] std::span<const ParticleEffectHandle>
    effects() const noexcept;
    [[nodiscard]] ParticleEffectHandle
    find_asset_effect(Guid asset) const noexcept;
    void bind_asset_effect(Guid asset, ParticleEffectHandle handle);
    [[nodiscard]] ParticleEffectHandle
    sub_effect(ParticleEffectHandle handle) const noexcept;

    [[nodiscard]] ParticleEmitterHandle create_emitter();
    [[nodiscard]] bool has_emitter(ParticleEmitterHandle handle) const noexcept;
    [[nodiscard]] ParticleEmitter& emitter(ParticleEmitterHandle handle);
    [[nodiscard]] const ParticleEmitter&
    emitter(ParticleEmitterHandle handle) const;
    void destroy_emitter(ParticleEmitterHandle handle);
    [[nodiscard]] std::span<const ParticleEmitterHandle>
    emitters() const noexcept;

    void set_wind(Vec3 velocity) noexcept;
    [[nodiscard]] Vec3 wind() const noexcept;

    void advance(float delta_seconds,
                 const ParticleCollider* collider = nullptr,
                 std::span<const ParticleMover> movers = {});
    void advance(ParticleEmitterHandle handle, float delta_seconds,
                 const ParticleCollider* collider = nullptr,
                 std::span<const ParticleMover> movers = {});

    [[nodiscard]] const ParticleStats& stats() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
