#include "renderer/particle_batch.hpp"
#include "renderer/voxel_constants.hpp"
#include "scene/render_frame.hpp"
#include "tests/check.hpp"
#include "vfx/particle_field.hpp"

#include <algorithm>
#include <cmath>
#include <vector>
#include <voxel/particle_effect.hpp>
#include <voxel/particles.hpp>
#include <voxel/scene.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] ParticleEffectAsset make_rain() {
    ParticleEffectAsset effect;
    effect.field.enabled = true;
    effect.field.extents = Vec3{40.0F, 32.0F, 40.0F};
    effect.field.density = 2.0F;
    effect.field.velocity = Vec3{0.0F, -9.0F, 0.0F};
    effect.field.speed_random = 0.0F;
    effect.wind_influence = 0.5F;
    effect.draw.sprite = ParticleSprite::Streak;
    effect.draw.billboard = ParticleBillboard::Velocity;
    effect.draw.shading = ParticleShading::Analytic;
    effect.draw.layer = ParticleLayer::Sharp;
    effect.draw.velocity_stretch = 0.035F;
    return effect;
}

[[nodiscard]] float wrapped_difference(float a, float b, float period) {
    float difference = std::fmod(a - b, period);
    if (difference > period * 0.5F) {
        difference -= period;
    } else if (difference < -period * 0.5F) {
        difference += period;
    }
    return difference;
}

void test_field_file() {
    ParticleEffectAsset effect = make_rain();
    effect.field.sway = Vec3{0.3F, 0.1F, 0.2F};
    effect.field.sway_frequency = 0.4F;
    effect.field.twinkle = 0.5F;
    effect.field.twinkle_rate = 2.0F;
    effect.field.size_random = 0.25F;
    effect.field.alpha = 0.4F;
    effect.field.edge_fade = 0.2F;
    effect.field.near_fade_start = 0.5F;
    effect.field.near_fade_end = 1.5F;
    effect.field.minimum_pixels = 2.0F;
    effect.field.cover = ParticleFieldCover::Ignore;
    effect.field.impact_ratio = 0.3F;
    effect.draw.ambient_share = 0.4F;
    effect.draw.scatter_anisotropy = 0.55F;
    effect.draw.scatter_floor = 0.2F;
    effect.sub_emitter.mode = ParticleSubEmitterMode::AtCollision;
    effect.sub_emitter.effect =
        AssetReference{generate_guid(), "fx/splash.particles"};
    VOXEL_CHECK(validate_particle_effect(effect).empty());
    const ParticleEffectAsset read =
        read_particle_effect_text(write_particle_effect_text(effect));
    VOXEL_CHECK(read == effect);
    VOXEL_CHECK(read.field.enabled);
    VOXEL_CHECK(read.draw.layer == ParticleLayer::Sharp);
    VOXEL_CHECK(read.draw.shading == ParticleShading::Analytic);
    VOXEL_CHECK(read.draw.sprite == ParticleSprite::Streak);
    VOXEL_CHECK(read.field.cover == ParticleFieldCover::Ignore);

    ParticleEffectAsset plain;
    const std::string text = write_particle_effect_text(plain);
    VOXEL_CHECK(!read_particle_effect_text(text).field.enabled);
    VOXEL_CHECK(read_particle_effect_text(text) == plain);
    VOXEL_CHECK(throws<std::runtime_error>([] {
        static_cast<void>(read_particle_effect_text(
            R"({"format":"voxel.particles","format_version":1,"field":{"cover":"sideways"}})"));
    }));
    const ParticleEffectAsset without = read_particle_effect_text(
        R"({"format":"voxel.particles","format_version":1,"draw":{"sprite":"ring"}})");
    VOXEL_CHECK(without.draw.sprite == ParticleSprite::Ring);
    VOXEL_CHECK(without.draw.layer == ParticleLayer::Scene);
    VOXEL_CHECK(!without.field.enabled);
}

void test_field_validation() {
    ParticleEffectAsset effect = make_rain();
    VOXEL_CHECK(validate_particle_effect(effect).empty());
    ParticleEffectAsset thin = effect;
    thin.field.extents.y = 0.5F;
    VOXEL_CHECK(!validate_particle_effect(thin).empty());
    ParticleEffectAsset huge = effect;
    huge.field.extents.x = particle_field_max_extent * 2.0F;
    VOXEL_CHECK(!validate_particle_effect(huge).empty());
    ParticleEffectAsset empty = effect;
    empty.field.density = 0.0F;
    VOXEL_CHECK(!validate_particle_effect(empty).empty());
    ParticleEffectAsset dense = effect;
    dense.field.density = particle_field_max_density * 2.0F;
    VOXEL_CHECK(!validate_particle_effect(dense).empty());
    ParticleEffectAsset ratio = effect;
    ratio.field.impact_ratio = 1.5F;
    VOXEL_CHECK(!validate_particle_effect(ratio).empty());
    ParticleEffectAsset near = effect;
    near.field.near_fade_end = near.field.near_fade_start - 0.1F;
    VOXEL_CHECK(!validate_particle_effect(near).empty());
    ParticleEffectAsset anisotropy = effect;
    anisotropy.draw.scatter_anisotropy = 1.0F;
    VOXEL_CHECK(!validate_particle_effect(anisotropy).empty());
    ParticleEffectAsset fast = effect;
    fast.field.velocity = Vec3{0.0F, -500.0F, 0.0F};
    VOXEL_CHECK(!validate_particle_effect(fast).empty());
    ParticleEffectAsset splash = effect;
    splash.sub_emitter.mode = ParticleSubEmitterMode::AtCollision;
    splash.sub_emitter.effect =
        AssetReference{generate_guid(), "fx/splash.particles"};
    VOXEL_CHECK(splash.collision.mode == ParticleCollisionMode::Disabled);
    VOXEL_CHECK(validate_particle_effect(splash).empty());
    splash.field.enabled = false;
    VOXEL_CHECK(!validate_particle_effect(splash).empty());
    ParticleEffectAsset disabled = thin;
    disabled.field.enabled = false;
    VOXEL_CHECK(validate_particle_effect(disabled).empty());
}

void test_field_count() {
    ParticleField field;
    field.enabled = true;
    field.extents = Vec3{10.0F, 10.0F, 10.0F};
    field.density = 2.0F;
    VOXEL_CHECK(particle_field_count(field, 1.0F) == 2000);
    VOXEL_CHECK(particle_field_count(field, 0.5F) == 1000);
    VOXEL_CHECK(particle_field_count(field, 0.0F) == 0);
    VOXEL_CHECK(particle_field_count(field, 4.0F) == 2000);
    field.extents = Vec3{200.0F, 200.0F, 200.0F};
    field.density = 100.0F;
    VOXEL_CHECK(particle_field_count(field, 1.0F) == particle_field_max_count);
    field.enabled = false;
    VOXEL_CHECK(particle_field_count(field, 1.0F) == 0);
    field.enabled = true;
    field.cover = ParticleFieldCover::Stop;
    field.impact_ratio = 0.1F;
    VOXEL_CHECK(particle_impact_count(field, 1000) == 100);
    VOXEL_CHECK(particle_impact_count(field, 0) == 0);
    VOXEL_CHECK(particle_impact_count(field, 10000000) ==
                particle_impact_max_count);
    field.cover = ParticleFieldCover::Ignore;
    VOXEL_CHECK(particle_impact_count(field, 1000) == 0);
}

void test_field_positions() {
    ParticleField field;
    field.enabled = true;
    field.extents = Vec3{40.0F, 32.0F, 40.0F};
    field.velocity = Vec3{0.0F, -9.0F, 0.0F};
    field.speed_random = 0.15F;
    field.sway = Vec3{0.4F, 0.2F, 0.3F};
    ParticleFieldFrame frame;
    frame.center = Vec3{100.0F, 5.0F, -30.0F};
    frame.seed = 7;
    frame.state.travel = Vec3{3.0F, -120.0F, 1.0F};
    frame.state.drift = Vec3{4.0F, 0.0F, 9.0F};
    frame.state.phase = Vec3{1.0F, 2.0F, 0.0F};
    bool moved = false;
    for (std::uint32_t index = 0; index < 512; ++index) {
        const Vec3 position = particle_field_position(field, frame, index);
        VOXEL_CHECK(std::abs(position.x - frame.center.x) <= 20.001F);
        VOXEL_CHECK(std::abs(position.y - frame.center.y) <= 16.001F);
        VOXEL_CHECK(std::abs(position.z - frame.center.z) <= 20.001F);
        VOXEL_CHECK(particle_field_position(field, frame, index) == position);
        moved = moved || !approx(position, particle_field_position(field, frame,
                                                                   index + 1));
    }
    VOXEL_CHECK(moved);

    ParticleFieldFrame shifted = frame;
    shifted.center = frame.center + Vec3{field.extents.x, 0.0F, 0.0F};
    const Vec3 base = particle_field_position(field, frame, 11);
    const Vec3 moved_box = particle_field_position(field, shifted, 11);
    VOXEL_CHECK(
        approx(moved_box, base + Vec3{field.extents.x, 0.0F, 0.0F}, 2e-3F));

    ParticleFieldFrame nudged = frame;
    nudged.center = frame.center + Vec3{0.25F, 0.1F, -0.2F};
    int identical = 0;
    for (std::uint32_t index = 0; index < 256; ++index) {
        identical += approx(particle_field_position(field, frame, index),
                            particle_field_position(field, nudged, index))
                         ? 1
                         : 0;
    }
    VOXEL_CHECK(identical > 240);
}

void test_field_motion() {
    ParticleField field;
    field.enabled = true;
    field.extents = Vec3{40.0F, 32.0F, 40.0F};
    field.velocity = Vec3{0.0F, -8.0F, 0.0F};
    field.speed_random = 0.0F;
    ParticleFieldFrame frame;
    frame.center = Vec3{0.0F, 0.0F, 0.0F};
    frame.seed = 3;
    const Vec3 start = particle_field_position(field, frame, 5);
    advance_particle_field(field, Vec3{}, 0.5F, frame.state);
    const Vec3 later = particle_field_position(field, frame, 5);
    VOXEL_CHECK(
        approx(wrapped_difference(later.y, start.y, 32.0F), -4.0F, 5e-3F));
    VOXEL_CHECK(approx(later.x, start.x, 1e-3F));

    ParticleFieldFrame cycle = frame;
    cycle.state = ParticleFieldState{};
    advance_particle_field(field, Vec3{}, 4.0F, cycle.state);
    VOXEL_CHECK(
        approx(particle_field_position(field, cycle, 5),
               particle_field_position(
                   field, ParticleFieldFrame{frame.center, frame.seed, {}}, 5),
               5e-3F));

    ParticleFieldState state;
    advance_particle_field(field, Vec3{6.0F, 0.0F, -3.0F}, 2.0F, state);
    VOXEL_CHECK(approx(state.drift.x, 12.0F));
    VOXEL_CHECK(approx(state.drift.z, wrapped_difference(-6.0F, 0.0F, 40.0F)));
    advance_particle_field(field, Vec3{30.0F, 0.0F, 0.0F}, 1.0F, state);
    VOXEL_CHECK(state.drift.x >= 0.0F && state.drift.x < 40.0F);
    VOXEL_CHECK(approx(state.drift.x, 2.0F, 1e-3F));
}

void test_field_seam() {
    ParticleField field;
    field.enabled = true;
    field.extents = Vec3{40.0F, 32.0F, 40.0F};
    field.velocity = Vec3{1.5F, -9.0F, 0.5F};
    field.speed_random = 0.15F;
    ParticleFieldFrame frame;
    frame.center = Vec3{};
    frame.seed = 9;
    frame.state.travel = Vec3{-40.0F * particle_field_travel_cycles + 0.04F,
                              -32.0F * particle_field_travel_cycles + 0.09F,
                              -40.0F * particle_field_travel_cycles + 0.03F};
    ParticleFieldFrame after = frame;
    advance_particle_field(field, Vec3{}, 0.02F, after.state);
    VOXEL_CHECK(after.state.travel.y >
                -32.0F * particle_field_travel_cycles * 0.5F);
    for (std::uint32_t index = 0; index < 64; ++index) {
        const float speed =
            particle_field_speed_factor(field, frame.seed, index);
        const Vec3 from = particle_field_position(field, frame, index);
        const Vec3 to = particle_field_position(field, after, index);
        VOXEL_CHECK(std::abs(wrapped_difference(to.y, from.y, 32.0F) -
                             (-9.0F * 0.02F * speed)) < 0.06F);
        VOXEL_CHECK(std::abs(wrapped_difference(to.x, from.x, 40.0F) -
                             (1.5F * 0.02F * speed)) < 0.06F);
    }
}

void test_field_speed() {
    ParticleField field;
    field.speed_random = 0.2F;
    for (std::uint32_t index = 0; index < 256; ++index) {
        const float factor = particle_field_speed_factor(field, 5, index);
        VOXEL_CHECK(factor >= 0.8F - 1e-3F && factor <= 1.2F + 1e-3F);
        const float steps = factor * particle_field_speed_steps;
        VOXEL_CHECK(approx(steps, std::round(steps), 1e-2F));
    }
    field.speed_random = 0.0F;
    VOXEL_CHECK(approx(particle_field_speed_factor(field, 5, 3), 1.0F));
    const Vec3 velocity =
        particle_field_velocity(field, Vec3{2.0F, 0.0F, 0.0F}, 5, 3);
    VOXEL_CHECK(approx(velocity.x, 2.0F));
    VOXEL_CHECK(approx(velocity.y, field.velocity.y));
}

void test_field_fades() {
    ParticleField field;
    field.extents = Vec3{40.0F, 32.0F, 40.0F};
    field.edge_fade = 0.3F;
    VOXEL_CHECK(approx(particle_field_edge_fade(field, Vec3{}), 1.0F));
    VOXEL_CHECK(
        approx(particle_field_edge_fade(field, Vec3{13.0F, 0.0F, 0.0F}), 1.0F));
    VOXEL_CHECK(
        approx(particle_field_edge_fade(field, Vec3{20.0F, 0.0F, 0.0F}), 0.0F));
    VOXEL_CHECK(
        approx(particle_field_edge_fade(field, Vec3{0.0F, 16.0F, 0.0F}), 0.0F));
    const float half = particle_field_edge_fade(field, Vec3{17.0F, 0.0F, 0.0F});
    VOXEL_CHECK(half > 0.1F && half < 0.9F);
    field.near_fade_start = 0.3F;
    field.near_fade_end = 1.2F;
    VOXEL_CHECK(approx(particle_field_near_fade(field, 0.1F), 0.0F));
    VOXEL_CHECK(approx(particle_field_near_fade(field, 2.0F), 1.0F));
    const float middle = particle_field_near_fade(field, 0.75F);
    VOXEL_CHECK(approx(middle, 0.5F, 1e-3F));
}

void test_field_impacts() {
    ParticleField field;
    field.enabled = true;
    field.extents = Vec3{40.0F, 32.0F, 40.0F};
    ParticleFieldFrame frame;
    frame.center = Vec3{10.0F, 2.0F, -5.0F};
    frame.seed = 4;
    const auto flat = [](float, float) { return 0.0F; };
    const auto roofs = [](float x, float) { return x > 10.0F ? 6.0F : 0.0F; };
    const auto nothing = [](float, float) { return particle_no_cover; };
    const auto too_high = [](float, float) { return 200.0F; };
    int active = 0;
    int roof_hits = 0;
    constexpr std::uint32_t candidates = 2000;
    for (int step = 0; step < 9; ++step) {
        frame.state.clock = 100.0F + (0.37F * static_cast<float>(step));
        for (std::uint32_t candidate = 0; candidate < candidates; ++candidate) {
            const ParticleImpact impact =
                particle_field_impact(field, frame, 0.3F, candidate, flat);
            if (!impact.active) {
                continue;
            }
            ++active;
            VOXEL_CHECK(approx(impact.position.y, particle_impact_lift, 1e-4F));
            VOXEL_CHECK(std::abs(impact.position.x - frame.center.x) <=
                        20.001F);
            VOXEL_CHECK(std::abs(impact.position.z - frame.center.z) <=
                        20.001F);
            VOXEL_CHECK(impact.progress >= 0.0F && impact.progress < 1.0F);
            const ParticleImpact roofed =
                particle_field_impact(field, frame, 0.3F, candidate, roofs);
            if (roofed.active) {
                VOXEL_CHECK(approx(roofed.position.x, impact.position.x));
                const float expected = roofed.position.x > 10.0F ? 6.0F : 0.0F;
                VOXEL_CHECK(approx(roofed.position.y,
                                   expected + particle_impact_lift, 1e-4F));
                roof_hits += expected > 0.0F ? 1 : 0;
            }
            VOXEL_CHECK(
                !particle_field_impact(field, frame, 0.3F, candidate, nothing)
                     .active);
            VOXEL_CHECK(
                !particle_field_impact(field, frame, 0.3F, candidate, too_high)
                     .active);
        }
    }
    const int samples = 9 * static_cast<int>(candidates);
    const float share =
        static_cast<float>(active) / static_cast<float>(samples);
    VOXEL_CHECK(share > 0.15F && share < 0.35F);
    VOXEL_CHECK(roof_hits > 100);
}

void test_impact_clock_wrap() {
    ParticleField field;
    field.enabled = true;
    field.extents = Vec3{40.0F, 32.0F, 40.0F};
    ParticleFieldFrame before;
    before.center = Vec3{};
    before.seed = 12;
    before.state.clock = particle_field_clock_wrap - 0.002F;
    ParticleFieldFrame after = before;
    after.state.clock = 0.0F;
    const auto flat = [](float, float) { return 0.0F; };
    int compared = 0;
    for (std::uint32_t candidate = 0; candidate < 4000; ++candidate) {
        const ParticleImpact a =
            particle_field_impact(field, before, 0.3F, candidate, flat);
        const ParticleImpact b =
            particle_field_impact(field, after, 0.3F, candidate, flat);
        if (a.active && b.active) {
            ++compared;
            VOXEL_CHECK(approx(a.position, b.position, 1e-3F));
            VOXEL_CHECK(std::abs(a.progress - b.progress) < 0.05F);
        }
    }
    VOXEL_CHECK(compared > 100);
}

void test_field_emitter() {
    Scene scene;
    const EntityHandle entity =
        scene.create_entity(EntityConfig{.name = "Rain"});
    const ParticleEmitterHandle handle = scene.create_particle_emitter(entity);
    ParticleEffectAsset effect = make_rain();
    effect.field.extents = Vec3{10.0F, 10.0F, 10.0F};
    effect.field.density = 2.0F;
    effect.wind_influence = 0.5F;
    ParticleEmitter& emitter = scene.particles().emitter(handle);
    emitter.set_effect(scene.particles().add_effect(effect));
    scene.weather().set_wind(Vec3{4.0F, 0.0F, 0.0F});
    scene.advance_particles(0.5F);
    const ParticleEmitter& advanced = scene.particles().emitter(handle);
    VOXEL_CHECK(advanced.alive() == 0);
    VOXEL_CHECK(advanced.particles().empty());
    VOXEL_CHECK(approx(advanced.field_state().drift.x, 1.0F, 1e-3F));
    VOXEL_CHECK(approx(advanced.field_state().travel.y, -4.5F, 1e-3F));
    VOXEL_CHECK(approx(advanced.field_state().clock, 0.5F, 1e-4F));

    RenderFrame frame = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(frame.particles.empty());
    VOXEL_CHECK(frame.particle_fields.size() == 1);
    if (!frame.particle_fields.empty()) {
        const RenderParticleField& field = frame.particle_fields.front();
        VOXEL_CHECK(field.count == 2000);
        VOXEL_CHECK(approx(field.wind, Vec3{2.0F, 0.0F, 0.0F}));
        VOXEL_CHECK(field.style.layer == ParticleLayer::Sharp);
        VOXEL_CHECK(field.impact.count == 0);
    }
    VOXEL_CHECK(particles_are_sharp(frame));
    VOXEL_CHECK(particles_use_cover(frame));
    const std::uint32_t flags = weather_flags(frame);
    VOXEL_CHECK((flags & weather_flag_sharp) != 0U);
    VOXEL_CHECK((flags & weather_flag_cover) != 0U);
    VOXEL_CHECK((flags & weather_flag_surface) == 0U);

    scene.particles().emitter(handle).set_amount_ratio(0.5F);
    frame = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(frame.particle_fields.size() == 1 &&
                frame.particle_fields.front().count == 1000);
    scene.particles().emitter(handle).set_amount_ratio(0.0F);
    frame = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(frame.particle_fields.empty());
    VOXEL_CHECK(!particles_are_sharp(frame));
    VOXEL_CHECK((weather_flags(frame) & weather_flag_cover) == 0U);

    scene.particles().emitter(handle).set_amount_ratio(1.0F);
    scene.particles().emitter(handle).set_emitting(false);
    frame = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(frame.particle_fields.empty());
    scene.particles().emitter(handle).set_emitting(true);
    scene.particles().emitter(handle).set_tint(Color{0.5F, 1.0F, 1.0F});
    frame = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(frame.particle_fields.size() == 1);
    if (!frame.particle_fields.empty()) {
        VOXEL_CHECK(approx(frame.particle_fields.front().color.r,
                           effect.color.r * 0.5F));
    }
}

void test_field_impact_frame() {
    Scene scene;
    const EntityHandle entity =
        scene.create_entity(EntityConfig{.name = "Rain"});
    const ParticleEmitterHandle handle = scene.create_particle_emitter(entity);
    ParticleEffectAsset splash;
    splash.lifetime = 0.4F;
    splash.draw.sprite = ParticleSprite::Ring;
    splash.draw.billboard = ParticleBillboard::Horizontal;
    splash.draw.size = 0.5F;
    splash.parameter(ParticleParameterId::Scale).curve.points = {
        ParticleCurvePoint{0.0F, 0.0F}, ParticleCurvePoint{1.0F, 1.0F}};
    splash.alpha_curve.points = {ParticleCurvePoint{0.0F, 1.0F},
                                 ParticleCurvePoint{1.0F, 0.0F}};
    ParticleEffectAsset rain = make_rain();
    rain.field.extents = Vec3{10.0F, 10.0F, 10.0F};
    rain.field.density = 1.0F;
    rain.field.impact_ratio = 0.2F;
    rain.sub_emitter.mode = ParticleSubEmitterMode::AtCollision;
    ParticleWorld& world = scene.particles();
    const ParticleEffectHandle sub = world.add_effect(splash);
    ParticleEmitter& emitter = world.emitter(handle);
    emitter.set_effect(world.add_effect(rain, sub));
    scene.advance_particles(0.1F);
    RenderFrame frame = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(frame.particle_fields.size() == 1);
    if (frame.particle_fields.empty()) {
        return;
    }
    const RenderParticleImpact& impact = frame.particle_fields.front().impact;
    VOXEL_CHECK(impact.count == 200);
    VOXEL_CHECK(approx(impact.lifetime, 0.4F));
    VOXEL_CHECK(approx(impact.size, 0.5F));
    VOXEL_CHECK(impact.style.sprite == ParticleSprite::Ring);
    VOXEL_CHECK(approx(impact.scale.front(), 0.0F));
    VOXEL_CHECK(approx(impact.scale.back(), 1.0F));
    VOXEL_CHECK(approx(impact.alpha.front(), 1.0F));
    VOXEL_CHECK(approx(impact.alpha.back(), 0.0F));

    frame.camera = RenderCamera{};
    ParticleBatch batch;
    build_particle_batch(frame, batch);
    VOXEL_CHECK(batch.fields.size() == 1);
    VOXEL_CHECK(batch.layer(ParticleLayer::Sharp).drops.size() == 1);
    VOXEL_CHECK(batch.layer(ParticleLayer::Sharp).drops.front().vertices ==
                1000U * particle_quad_vertices);
    VOXEL_CHECK(batch.layer(ParticleLayer::Scene).impacts.size() == 1);
    VOXEL_CHECK(batch.layer(ParticleLayer::Scene).impacts.front().vertices ==
                200U * particle_quad_vertices);
    VOXEL_CHECK(batch.layer(ParticleLayer::Sharp).impacts.empty());
    if (!batch.fields.empty()) {
        const GpuParticleField& gpu = batch.fields.front();
        VOXEL_CHECK(gpu.count == 1000);
        VOXEL_CHECK(gpu.impact_count == 200);
        VOXEL_CHECK((gpu.flags & particle_field_flag_analytic) != 0U);
        VOXEL_CHECK((gpu.flags & particle_field_flag_cover_stop) != 0U);
        VOXEL_CHECK(gpu.sprite == 2U);
        VOXEL_CHECK(gpu.impact_sprite == 3U);
        VOXEL_CHECK(approx(gpu.stretch, 0.035F));
        VOXEL_CHECK(approx(gpu.impact_scale[1][3], 1.0F));
        VOXEL_CHECK(
            approx(gpu.impact_color[particle_impact_samples - 1][3], 0.0F));
        VOXEL_CHECK(approx(gpu.palette[0][3], 1.0F));
    }
}

void test_layer_partition() {
    RenderFrame frame;
    frame.camera = RenderCamera{};
    frame.camera->forward = Vec3{0.0F, 0.0F, -1.0F};
    RenderParticleStyle scene_style;
    RenderParticleStyle sharp_style;
    sharp_style.layer = ParticleLayer::Sharp;
    frame.particle_styles = {scene_style, sharp_style};
    for (std::uint32_t index = 0; index < 6; ++index) {
        RenderParticle particle;
        particle.position = Vec3{0.0F, 0.0F, -static_cast<float>(index + 1)};
        particle.style = index % 2;
        particle.size = 0.1F;
        frame.particles.push_back(particle);
    }
    ParticleBatch batch;
    build_particle_batch(frame, batch);
    VOXEL_CHECK(batch.particles.size() == 6);
    VOXEL_CHECK(batch.layer(ParticleLayer::Scene).first == 0);
    VOXEL_CHECK(batch.layer(ParticleLayer::Scene).count == 3);
    VOXEL_CHECK(batch.layer(ParticleLayer::Sharp).first == 3);
    VOXEL_CHECK(batch.layer(ParticleLayer::Sharp).count == 3);
    for (std::size_t slot = 0; slot < batch.particles.size(); ++slot) {
        VOXEL_CHECK(batch.particles[slot].style == (slot < 3 ? 0U : 1U));
    }
    for (std::size_t slot = 1; slot < 3; ++slot) {
        VOXEL_CHECK(batch.particles[slot - 1].position.z <
                    batch.particles[slot].position.z);
    }
    VOXEL_CHECK(particles_are_sharp(frame));
    frame.particles.erase(std::remove_if(frame.particles.begin(),
                                         frame.particles.end(),
                                         [](const RenderParticle& particle) {
                                             return particle.style == 1;
                                         }),
                          frame.particles.end());
    VOXEL_CHECK(!particles_are_sharp(frame));
    build_particle_batch(frame, batch);
    VOXEL_CHECK(batch.layer(ParticleLayer::Sharp).empty());
}

void test_cover_extent() {
    RenderFrame frame;
    frame.camera = RenderCamera{};
    VOXEL_CHECK(approx(cover_map_extent(frame), frame.weather.cover_extent()));
    RenderParticleField field;
    field.field.cover = ParticleFieldCover::Stop;
    field.field.extents = Vec3{200.0F, 30.0F, 200.0F};
    field.count = 10;
    frame.particle_fields.push_back(field);
    VOXEL_CHECK(approx(cover_map_extent(frame), 200.0F));
    frame.particle_fields.front().center = Vec3{100.0F, 0.0F, 0.0F};
    VOXEL_CHECK(approx(cover_map_extent(frame), 400.0F));
    frame.particle_fields.front().center = Vec3{900.0F, 0.0F, 0.0F};
    VOXEL_CHECK(approx(cover_map_extent(frame), Weather::max_cover_extent));
    frame.particle_fields.front().field.cover = ParticleFieldCover::Ignore;
    VOXEL_CHECK(approx(cover_map_extent(frame), frame.weather.cover_extent()));
    frame.weather.set_cover_extent(10.0F);
    VOXEL_CHECK(
        approx(frame.weather.cover_extent(), Weather::min_cover_extent));
    frame.weather.set_cover_extent(5000.0F);
    VOXEL_CHECK(
        approx(frame.weather.cover_extent(), Weather::max_cover_extent));
}

void test_analytic_style() {
    RenderParticleStyle style;
    style.shading = ParticleShading::Analytic;
    style.ambient_share = 0.4F;
    style.scatter_anisotropy = 0.6F;
    style.scatter_floor = 0.2F;
    const GpuParticleStyle gpu = make_gpu_particle_style(style);
    VOXEL_CHECK(gpu.shading ==
                static_cast<std::uint32_t>(ParticleShading::Analytic));
    VOXEL_CHECK(approx(gpu.ambient_share, 0.4F));
    VOXEL_CHECK(approx(gpu.scatter_anisotropy, 0.6F));
    VOXEL_CHECK(approx(gpu.scatter_floor, 0.2F));
}

} // namespace

void test_particle_field() {
    test_field_file();
    test_field_validation();
    test_field_count();
    test_field_positions();
    test_field_motion();
    test_field_seam();
    test_field_speed();
    test_field_fades();
    test_field_impacts();
    test_impact_clock_wrap();
    test_field_emitter();
    test_field_impact_frame();
    test_layer_partition();
    test_cover_extent();
    test_analytic_style();
}

} // namespace voxel::test
