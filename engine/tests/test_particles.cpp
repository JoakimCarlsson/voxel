#include "renderer/particle_batch.hpp"
#include "scene/particle_collider.hpp"
#include "scene/render_frame.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <algorithm>
#include <cmath>
#include <span>
#include <stdexcept>
#include <string>
#include <vector>
#include <voxel/particles.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_particles.hpp>
#include <voxel/scene_realization.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] ParticleEffectAsset make_sparks() {
    ParticleEffectAsset effect;
    effect.amount = 10;
    effect.lifetime = 1.0F;
    effect.gravity = Vec3{};
    effect.spread_degrees = 0.0F;
    effect.parameter(ParticleParameterId::InitialVelocity) =
        ParticleParameter{2.0F, 2.0F, {}};
    return effect;
}

[[nodiscard]] std::uint32_t
advance_for(ParticleWorld& world, float seconds,
            const ParticleCollider* collider = nullptr) {
    const auto frames = std::lround(seconds * 60.0F);
    for (long frame = 0; frame < frames; ++frame) {
        world.advance(1.0F / 60.0F, collider);
    }
    return world.stats().alive;
}

void test_effect_file() {
    ParticleEffectAsset effect = make_sparks();
    effect.one_shot = true;
    effect.explosiveness = 0.5F;
    effect.emission.shape = ParticleEmissionShape::Ring;
    effect.emission.ring_radius = 2.0F;
    effect.parameter(ParticleParameterId::Scale).curve.points = {
        ParticleCurvePoint{0.0F, 0.0F}, ParticleCurvePoint{1.0F, 1.0F}};
    effect.color_ramp.stops = {
        ParticleGradientStop{0.0F,
                             ParticleColor{Color{1.0F, 0.5F, 0.0F}, 1.0F}},
        ParticleGradientStop{1.0F,
                             ParticleColor{Color{0.2F, 0.2F, 0.2F}, 0.0F}}};
    effect.draw.sprite = ParticleSprite::Smoke;
    effect.draw.shading = ParticleShading::Volumetric;
    effect.collision.mode = ParticleCollisionMode::Rigid;
    effect.collision.bounce = 0.5F;
    const ParticleEffectAsset parsed =
        read_particle_effect_text(write_particle_effect_text(effect));
    VOXEL_CHECK(parsed == effect);
    VOXEL_CHECK(validate_particle_effect(parsed).empty());

    VOXEL_CHECK(throws<std::runtime_error>([] {
        static_cast<void>(
            read_particle_effect_text(R"({"format":"voxel.animation"})"));
    }));
    VOXEL_CHECK(throws<std::runtime_error>([] {
        static_cast<void>(read_particle_effect_text(
            R"({"format":"voxel.particles","format_version":2})"));
    }));
    VOXEL_CHECK(throws<std::runtime_error>([] {
        static_cast<void>(read_particle_effect_text(
            R"({"format":"voxel.particles","format_version":1,)"
            R"("draw":{"sprite":"sparkle"}})"));
    }));
    VOXEL_CHECK(read_particle_effect_text(
                    R"({"format":"voxel.particles","format_version":1,)"
                    R"("amount":-5,"sub_emitter":{"amount":1e12}})")
                    .amount == 0);
    VOXEL_CHECK(!particle_sprite_from_key("sparkle").has_value());
    VOXEL_CHECK(particle_sprite_from_key("cube") == ParticleSprite::Cube);

    ParticleEffectAsset broken = make_sparks();
    broken.amount = 0;
    broken.lifetime = 0.0F;
    broken.explosiveness = 2.0F;
    broken.parameter(ParticleParameterId::Damping) =
        ParticleParameter{3.0F, 1.0F, {}};
    broken.sub_emitter.mode = ParticleSubEmitterMode::AtCollision;
    VOXEL_CHECK(validate_particle_effect(broken).size() >= 5);
}

void test_curves() {
    ParticleCurve curve;
    VOXEL_CHECK(approx(sample_particle_curve(curve, 0.3F), 1.0F));
    curve.points = {ParticleCurvePoint{0.0F, 0.0F},
                    ParticleCurvePoint{1.0F, 2.0F}};
    VOXEL_CHECK(approx(sample_particle_curve(curve, 0.25F), 0.5F));
    curve.interpolation = ParticleCurveInterpolation::Smooth;
    VOXEL_CHECK(approx(sample_particle_curve(curve, 0.5F), 1.0F));
    VOXEL_CHECK(sample_particle_curve(curve, 0.25F) < 0.5F);
    VOXEL_CHECK(approx(sample_particle_curve(curve, 5.0F), 2.0F));

    ParticleGradient gradient;
    VOXEL_CHECK(sample_particle_gradient(gradient, 0.5F) == ParticleColor{});
    gradient.stops = {ParticleGradientStop{
                          0.0F, ParticleColor{Color{0.0F, 0.0F, 0.0F}, 0.0F}},
                      ParticleGradientStop{
                          1.0F, ParticleColor{Color{1.0F, 1.0F, 1.0F}, 1.0F}}};
    const ParticleColor middle = sample_particle_gradient(gradient, 0.5F);
    VOXEL_CHECK(approx(middle.color.g, 0.5F) && approx(middle.alpha, 0.5F));
}

void test_emission_timing() {
    ParticleWorld world;
    const ParticleEffectHandle steady = world.add_effect(make_sparks());
    const ParticleEmitterHandle handle = world.create_emitter();
    world.emitter(handle).set_effect(steady);
    const std::uint32_t half = advance_for(world, 0.5F);
    VOXEL_CHECK(half >= 4 && half <= 6);
    VOXEL_CHECK(advance_for(world, 2.0F) == 10);

    ParticleEffectAsset burst = make_sparks();
    burst.explosiveness = 1.0F;
    ParticleWorld explosive;
    const ParticleEmitterHandle blast = explosive.create_emitter();
    explosive.emitter(blast).set_effect(explosive.add_effect(burst));
    explosive.advance(1.0F / 60.0F);
    VOXEL_CHECK(explosive.emitter(blast).alive() == 10);

    ParticleEffectAsset once = burst;
    once.one_shot = true;
    ParticleWorld single;
    const ParticleEmitterHandle shot = single.create_emitter();
    single.emitter(shot).set_effect(single.add_effect(once));
    VOXEL_CHECK(advance_for(single, 0.5F) == 10);
    static_cast<void>(advance_for(single, 1.5F));
    VOXEL_CHECK(single.emitter(shot).alive() == 0);
    VOXEL_CHECK(!single.emitter(shot).emitting());
    VOXEL_CHECK(!single.emitter(shot).active());
    single.emitter(shot).restart();
    single.advance(1.0F / 60.0F);
    VOXEL_CHECK(single.emitter(shot).alive() == 10);

    ParticleWorld ratio;
    const ParticleEmitterHandle thin = ratio.create_emitter();
    ratio.emitter(thin).set_effect(ratio.add_effect(burst));
    ratio.emitter(thin).set_amount_ratio(0.0F);
    ratio.advance(1.0F / 60.0F);
    VOXEL_CHECK(ratio.emitter(thin).alive() == 0);
    ratio.emitter(thin).burst(3);
    ratio.advance(1.0F / 60.0F);
    VOXEL_CHECK(ratio.emitter(thin).alive() == 3);
}

void test_motion() {
    ParticleWorld world;
    const ParticleEmitterHandle handle = world.create_emitter();
    ParticleEffectAsset effect = make_sparks();
    effect.explosiveness = 1.0F;
    world.emitter(handle).set_effect(world.add_effect(effect));
    world.emitter(handle).teleport(Transform{Basis{}, Vec3{5.0F, 0.0F, 0.0F}});
    static_cast<void>(advance_for(world, 0.5F));
    for (const Particle& particle : world.emitter(handle).particles()) {
        VOXEL_CHECK(approx(particle.position,
                           Vec3{5.0F, particle.age * 2.0F, 0.0F}, 1e-3F));
    }

    ParticleEffectAsset falling = effect;
    falling.gravity = Vec3{0.0F, -10.0F, 0.0F};
    falling.parameter(ParticleParameterId::InitialVelocity) =
        ParticleParameter{};
    falling.parameter(ParticleParameterId::Damping) =
        ParticleParameter{100.0F, 100.0F, {}};
    ParticleWorld damped;
    const ParticleEmitterHandle still = damped.create_emitter();
    damped.emitter(still).set_effect(damped.add_effect(falling));
    static_cast<void>(advance_for(damped, 0.5F));
    for (const Particle& particle : damped.emitter(still).particles()) {
        VOXEL_CHECK(approx(particle.position.y, 0.0F, 1e-3F));
    }
}

void test_determinism() {
    ParticleEffectAsset effect = make_sparks();
    effect.spread_degrees = 90.0F;
    effect.randomness = 1.0F;
    effect.emission.shape = ParticleEmissionShape::Sphere;
    effect.turbulence.enabled = true;
    effect.parameter(ParticleParameterId::TurbulenceInfluence) =
        ParticleParameter{0.2F, 0.4F, {}};
    const auto run = [&effect] {
        ParticleWorld world;
        const ParticleEmitterHandle handle = world.create_emitter();
        world.emitter(handle).set_effect(world.add_effect(effect));
        world.emitter(handle).set_seed(1234);
        static_cast<void>(advance_for(world, 1.5F));
        std::vector<Vec3> positions;
        for (const Particle& particle : world.emitter(handle).particles()) {
            positions.push_back(particle.position);
        }
        return positions;
    };
    VOXEL_CHECK(run() == run());
}

void test_local_coordinates() {
    ParticleEffectAsset effect = make_sparks();
    effect.explosiveness = 1.0F;
    effect.local_coords = true;
    ParticleWorld world;
    const ParticleEmitterHandle handle = world.create_emitter();
    world.emitter(handle).set_effect(world.add_effect(effect));
    static_cast<void>(advance_for(world, 0.25F));
    const Vec3 before = world.emitter(handle).particles().front().position;
    world.emitter(handle).set_transform(
        Transform{Basis{}, Vec3{0.0F, 0.0F, 3.0F}});
    world.advance(0.0F);
    VOXEL_CHECK(
        approx(world.emitter(handle).particles().front().position, before));
}

void test_collision() {
    VoxelGrid floor{GridDims{20, 2, 20}, Vec3{-1.0F, -0.2F, -1.0F}};
    floor.fill(VoxelBox{VoxelCoord{0, 0, 0}, VoxelCoord{19, 1, 19}}, 60);
    GridParticleCollider collider;
    collider.add(floor);
    const std::optional<ParticleContact> hit =
        collider.sweep(Vec3{0.0F, 1.0F, 0.0F}, Vec3{0.0F, -1.0F, 0.0F});
    VOXEL_CHECK(hit.has_value());
    if (hit.has_value()) {
        VOXEL_CHECK(approx(hit->position.y, 0.0F, 1e-3F));
        VOXEL_CHECK(approx(hit->normal, Vec3{0.0F, 1.0F, 0.0F}));
    }
    VOXEL_CHECK(!collider.sweep(Vec3{0.0F, 1.0F, 0.0F}, Vec3{0.0F, 0.5F, 0.0F})
                     .has_value());

    ParticleEffectAsset effect = make_sparks();
    effect.explosiveness = 1.0F;
    effect.lifetime = 3.0F;
    effect.gravity = Vec3{0.0F, -9.8F, 0.0F};
    effect.parameter(ParticleParameterId::InitialVelocity) =
        ParticleParameter{};
    effect.collision.mode = ParticleCollisionMode::Rigid;
    effect.collision.bounce = 0.3F;
    ParticleWorld world;
    const ParticleEmitterHandle handle = world.create_emitter();
    world.emitter(handle).set_effect(world.add_effect(effect));
    world.emitter(handle).teleport(Transform{Basis{}, Vec3{0.0F, 1.0F, 0.0F}});
    static_cast<void>(advance_for(world, 2.0F, &collider));
    VOXEL_CHECK(world.stats().collisions > 0 ||
                world.emitter(handle).alive() > 0);
    for (const Particle& particle : world.emitter(handle).particles()) {
        VOXEL_CHECK(particle.position.y >= -1e-3F);
    }

    effect.collision.mode = ParticleCollisionMode::HideOnContact;
    ParticleWorld hiding;
    const ParticleEmitterHandle gone = hiding.create_emitter();
    hiding.emitter(gone).set_effect(hiding.add_effect(effect));
    hiding.emitter(gone).teleport(Transform{Basis{}, Vec3{0.0F, 1.0F, 0.0F}});
    VOXEL_CHECK(advance_for(hiding, 1.0F, &collider) == 0);
}

void test_sub_emitter() {
    ParticleEffectAsset child = make_sparks();
    child.amount = 64;
    child.lifetime = 5.0F;
    ParticleEffectAsset parent = make_sparks();
    parent.explosiveness = 1.0F;
    parent.one_shot = true;
    parent.lifetime = 0.2F;
    parent.sub_emitter.mode = ParticleSubEmitterMode::AtEnd;
    parent.sub_emitter.amount = 4;
    ParticleWorld world;
    const ParticleEffectHandle sub = world.add_effect(child);
    const ParticleEffectHandle top = world.add_effect(parent, sub);
    const ParticleEmitterHandle handle = world.create_emitter();
    world.emitter(handle).set_effect(top);
    static_cast<void>(advance_for(world, 0.5F));
    const auto spawned = std::ranges::count_if(
        world.emitter(handle).sub_particles(),
        [](const Particle& particle) { return particle.active; });
    VOXEL_CHECK(spawned == 40);
}

void test_scene_emitters() {
    Fixture fixture;
    const Guid effect_id = generate_guid();
    ParticleEffectAsset effect = make_sparks();
    effect.id = effect_id;
    effect.explosiveness = 1.0F;
    fixture.assets.add_particle_effect("effects/sparks.particles", effect);
    EntityDocument document;
    EntityRecord torch = make_entity("Torch");
    torch.transform.origin = Vec3{1.0F, 2.0F, 3.0F};
    ComponentRecord emitter = make_component(
        *fixture.registry.find(component_keys::particle_emitter));
    emitter.set("effect", make_asset_ref(AssetReference{
                              effect_id, "effects/sparks.particles"}));
    torch.components.push_back(emitter);
    const Guid torch_id = torch.id;
    document.entities.push_back(torch);
    VOXEL_CHECK(
        validate_particles_document(document, fixture.registry).empty());

    Scene scene;
    const Realization realized = realize_document(
        RealizeInput{scene, fixture.assets, fixture.registry}, document, {});
    VOXEL_CHECK(realized.diagnostics.empty());
    const EntityHandle entity = realized_entity(realized, {}, torch_id);
    const ParticleEmitterHandle handle = scene.find_particle_emitter(entity);
    VOXEL_CHECK(handle.valid());
    VOXEL_CHECK(scene.particle_emitter_entity(handle) == entity);
    scene.advance_particles(1.0F / 60.0F);
    VOXEL_CHECK(scene.particles().emitter(handle).alive() == 10);

    RenderFrame frame = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(frame.particles.size() == 10);
    VOXEL_CHECK(frame.particle_styles.size() == 1);
    VOXEL_CHECK(approx(frame.particles.front().position.x, 1.0F, 1e-3F));

    scene.set_entity_active(entity, false);
    VOXEL_CHECK(scene.particles().emitter(handle).suspended());
    frame = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(frame.particles.empty());

    scene.destroy_entity(entity);
    VOXEL_CHECK(scene.particle_emitters().empty());

    ComponentRecord empty = make_component(
        *fixture.registry.find(component_keys::particle_emitter));
    EntityRecord bare = make_entity("Bare");
    bare.components.push_back(empty);
    EntityDocument warned;
    warned.entities.push_back(bare);
    VOXEL_CHECK(validate_particles_document(warned, fixture.registry).size() ==
                1);
}

void test_render_batch() {
    RenderFrame frame;
    RenderCamera camera;
    camera.position = Vec3{};
    camera.forward = Vec3{0.0F, 0.0F, -1.0F};
    frame.camera = camera;
    RenderParticleStyle smoke;
    smoke.shading = ParticleShading::Volumetric;
    smoke.self_shadow = true;
    smoke.density = 2.0F;
    frame.particle_styles.push_back(smoke);
    for (int index = 0; index < 3; ++index) {
        RenderParticle particle;
        particle.position =
            Vec3{0.0F, 0.0F, -static_cast<float>(index + 1) * 2.0F};
        particle.size = 1.0F;
        frame.particles.push_back(particle);
    }
    ParticleBatch batch;
    build_particle_batch(frame, batch);
    VOXEL_CHECK(batch.particles.size() == 3);
    VOXEL_CHECK(approx(batch.particles.front().position.z, -6.0F));
    VOXEL_CHECK(approx(batch.particles.back().position.z, -2.0F));
    VOXEL_CHECK(!batch.volume.empty());
    VOXEL_CHECK(std::ranges::any_of(batch.volume.density,
                                    [](float value) { return value > 0.0F; }));
    VOXEL_CHECK(batch.volume.dims[0] <= particle_volume_max_dim);

    frame.particle_styles.front().shading = ParticleShading::Lit;
    build_particle_batch(frame, batch);
    VOXEL_CHECK(batch.volume.empty());
    frame.camera.reset();
    build_particle_batch(frame, batch);
    VOXEL_CHECK(batch.particles.empty());
}

void test_emit_and_light() {
    ParticleEffectAsset effect = make_sparks();
    effect.amount = 8;
    effect.lifetime = 2.0F;
    effect.parameter(ParticleParameterId::InitialVelocity) =
        ParticleParameter{};
    effect.color = Color{0.5F, 1.0F, 1.0F};
    ParticleWorld world;
    const ParticleEmitterHandle handle = world.create_emitter();
    ParticleEmitter& emitter = world.emitter(handle);
    emitter.set_effect(world.add_effect(effect));
    emitter.set_emitting(false);
    emitter.emit(ParticleSpawn{Vec3{3.0F, 0.0F, 0.0F}, Vec3{0.0F, 1.0F, 0.0F},
                               Color{1.0F, 0.0F, 0.5F}});
    world.advance(1.0F / 60.0F);
    VOXEL_CHECK(world.emitter(handle).alive() == 1);
    for (const Particle& particle : world.emitter(handle).particles()) {
        if (particle.active) {
            VOXEL_CHECK(approx(particle.position.x, 3.0F, 1e-3F));
            VOXEL_CHECK(particle.velocity.y > 0.5F);
            VOXEL_CHECK(approx(particle.color.color.r, 0.5F));
            VOXEL_CHECK(approx(particle.color.color.g, 0.0F));
            VOXEL_CHECK(approx(particle.color.color.b, 0.5F));
        }
    }

    Fixture fixture;
    const Guid effect_id = generate_guid();
    ParticleEffectAsset fire = make_sparks();
    fire.id = effect_id;
    fire.explosiveness = 1.0F;
    fire.light.enabled = true;
    fire.light.energy = 3.0F;
    fire.light.range = 6.0F;
    fixture.assets.add_particle_effect("fx/fire.particles", fire);
    EntityDocument document;
    EntityRecord torch = make_entity("Torch");
    torch.transform.origin = Vec3{0.0F, 1.0F, 0.0F};
    ComponentRecord record = make_component(
        *fixture.registry.find(component_keys::particle_emitter));
    record.set("effect",
               make_asset_ref(AssetReference{effect_id, "fx/fire.particles"}));
    torch.components.push_back(record);
    document.entities.push_back(torch);
    Scene scene;
    static_cast<void>(realize_document(
        RealizeInput{scene, fixture.assets, fixture.registry}, document, {}));
    const RenderFrame before = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(before.lights.empty());
    scene.advance_particles(1.0F / 60.0F);
    const RenderFrame lit = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(lit.lights.size() == 1);
    if (!lit.lights.empty()) {
        VOXEL_CHECK(lit.lights.front().kind == LightKind::Point);
        VOXEL_CHECK(approx(lit.lights.front().position.y, 1.0F, 0.1F));
        VOXEL_CHECK(approx(lit.lights.front().energy, 3.0F, 1e-3F));
        VOXEL_CHECK(approx(lit.lights.front().range, 6.0F));
    }
}

void test_destruction_debris() {
    constexpr MaterialId glass_id = material_band_first(MaterialType::Glass);
    constexpr MaterialId metal_id =
        material_band_first(MaterialType::HardMetal);
    constexpr MaterialId unbreakable_id =
        material_band_first(MaterialType::Unbreakable);
    Scene scene;
    scene.destruction_settings().minimum_impact_speed = 0.5F;
    scene.destruction_settings().maximum_damage_radius = 0.09F;
    ParticleEffectAsset dust = make_sparks();
    dust.amount = 32;
    dust.lifetime = 5.0F;
    const EntityHandle debris_entity =
        scene.create_entity(EntityConfig{.name = "Debris"});
    const ParticleEmitterHandle debris =
        scene.create_particle_emitter(debris_entity);
    scene.particles().emitter(debris).set_effect(
        scene.particles().add_effect(dust));
    scene.particles().emitter(debris).set_emitting(false);

    const VoxelBodyHandle target = scene.create_voxel_body(
        VoxelBodyConfig{GridDims{3, 1, 1}, {}, VoxelBodyKind::Static, 0});
    VoxelGrid& target_grid = scene.voxel_grid(scene.voxel_body_grid(target));
    Material weak = default_material(glass_id);
    weak.density = 500.0F;
    weak.strength = 1.0F;
    weak.color = Color{0.2F, 0.9F, 0.4F};
    target_grid.set_material(glass_id, weak);
    Material strong = default_material(unbreakable_id);
    strong.density = 500.0F;
    target_grid.set_material(unbreakable_id, strong);
    target_grid.fill({{0, 0, 0}, {2, 0, 0}}, unbreakable_id);
    target_grid.set({1, 0, 0}, glass_id);

    Transform falling_transform{};
    falling_transform.origin = {0.1F, 0.8F, 0.0F};
    const VoxelBodyHandle falling = scene.create_voxel_body(VoxelBodyConfig{
        GridDims{1, 1, 1}, falling_transform, VoxelBodyKind::Dynamic, -1});
    VoxelGrid& falling_grid = scene.voxel_grid(scene.voxel_body_grid(falling));
    Material impactor = default_material(metal_id);
    impactor.density = 20000.0F;
    falling_grid.set_material(metal_id, impactor);
    falling_grid.set({0, 0, 0}, metal_id);

    std::size_t breaks{};
    Color broken{};
    for (std::size_t step = 0; step < 180 && breaks == 0; ++step) {
        scene.step_physics();
        breaks = scene.voxel_breaks().size();
        for (const VoxelBreak& piece : scene.voxel_breaks()) {
            scene.particles().emitter(debris).emit(
                ParticleSpawn{piece.position, piece.velocity, piece.color});
        }
        if (breaks > 0) {
            broken = scene.voxel_breaks().front().color;
            VOXEL_CHECK(scene.voxel_breaks().front().material == glass_id);
            VOXEL_CHECK(
                approx(scene.voxel_breaks().front().position.x, 0.15F, 1e-3F));
        }
    }
    VOXEL_CHECK(breaks == 1);
    VOXEL_CHECK(broken == (Color{0.2F, 0.9F, 0.4F}));
    scene.advance_particles(1.0F / 60.0F);
    const ParticleEmitter& emitter = scene.particles().emitter(debris);
    VOXEL_CHECK(emitter.alive() == 1);
    for (const Particle& particle : emitter.particles()) {
        if (particle.active) {
            VOXEL_CHECK(approx(particle.color.color.g, 0.9F, 1e-3F));
        }
    }
    const RenderFrame frame = build_render_frame(scene, Extent{64, 64});
    VOXEL_CHECK(frame.particles.size() == 1);
}

[[nodiscard]] VoxelGrid make_room(bool hole) {
    constexpr MaterialId wall = material_band_first(MaterialType::Concrete);
    VoxelGrid room{GridDims{30, 20, 30}, Vec3{-1.5F, 0.0F, -1.5F}};
    room.fill(VoxelBox{VoxelCoord{0, 0, 0}, VoxelCoord{29, 19, 29}}, wall);
    room.fill(VoxelBox{VoxelCoord{1, 1, 1}, VoxelCoord{28, 18, 28}}, 0);
    if (hole) {
        room.fill(VoxelBox{VoxelCoord{22, 19, 22}, VoxelCoord{27, 19, 27}}, 0);
    }
    return room;
}

[[nodiscard]] ParticleEffectAsset make_room_smoke(bool gas) {
    ParticleEffectAsset smoke;
    smoke.amount = 240;
    smoke.lifetime = 60.0F;
    smoke.explosiveness = 1.0F;
    smoke.spread_degrees = 60.0F;
    smoke.gravity = Vec3{0.0F, 1.5F, 0.0F};
    smoke.parameter(ParticleParameterId::InitialVelocity) =
        ParticleParameter{0.2F, 0.6F, {}};
    smoke.parameter(ParticleParameterId::Damping) =
        ParticleParameter{0.4F, 0.4F, {}};
    smoke.draw.size = 0.35F;
    smoke.collision.mode = ParticleCollisionMode::Rigid;
    smoke.collision.use_scale = true;
    smoke.gas.enabled = gas;
    return smoke;
}

[[nodiscard]] std::size_t escaped_smoke(bool gas, bool hole) {
    const VoxelGrid room = make_room(hole);
    GridParticleCollider collider;
    collider.add(room);
    ParticleWorld world;
    const ParticleEmitterHandle handle = world.create_emitter();
    world.emitter(handle).set_effect(world.add_effect(make_room_smoke(gas)));
    world.emitter(handle).set_seed(7);
    world.emitter(handle).teleport(
        Transform{Basis{}, Vec3{-0.5F, 0.3F, -0.5F}});
    static_cast<void>(advance_for(world, 12.0F, &collider));
    std::size_t escaped{};
    for (const Particle& particle : world.emitter(handle).particles()) {
        if (particle.active && particle.position.y > 2.0F) {
            ++escaped;
        }
    }
    return escaped;
}

void test_gas_fills_a_room() {
    const ParticleEffectAsset smoke = make_room_smoke(true);
    VOXEL_CHECK(read_particle_effect_text(write_particle_effect_text(smoke)) ==
                smoke);
    VOXEL_CHECK(escaped_smoke(true, false) == 0);
    VOXEL_CHECK(escaped_smoke(false, true) == 0);
    VOXEL_CHECK(escaped_smoke(true, true) > 20);
}

[[nodiscard]] ParticleEffectAsset make_still_gas(std::uint32_t amount) {
    ParticleEffectAsset gas;
    gas.amount = amount;
    gas.lifetime = 60.0F;
    gas.explosiveness = 1.0F;
    gas.gravity = Vec3{};
    gas.parameter(ParticleParameterId::InitialVelocity) = ParticleParameter{};
    gas.parameter(ParticleParameterId::Damping) =
        ParticleParameter{0.5F, 0.5F, {}};
    gas.emission.shape = ParticleEmissionShape::Box;
    gas.emission.box_extents = Vec3{1.0F, 0.2F, 1.0F};
    gas.draw.size = 0.3F;
    gas.gas.enabled = true;
    gas.gas.pressure = 0.0F;
    gas.gas.viscosity = 0.0F;
    return gas;
}

void test_gas_between_emitters() {
    ParticleEffectAsset single = make_still_gas(1);
    single.emission.shape = ParticleEmissionShape::Point;
    single.gas.pressure = 2.0F;
    ParticleWorld world;
    const ParticleEffectHandle effect = world.add_effect(single);
    const ParticleEmitterHandle first = world.create_emitter();
    const ParticleEmitterHandle second = world.create_emitter();
    world.emitter(first).set_effect(effect);
    world.emitter(second).set_effect(effect);
    world.emitter(first).set_seed(1);
    world.emitter(second).set_seed(2);
    static_cast<void>(advance_for(world, 2.0F));
    const Vec3 a = world.emitter(first).particles().front().position;
    const Vec3 b = world.emitter(second).particles().front().position;
    VOXEL_CHECK(length(a - b) > 0.1F);
}

void test_movers_stir_gas() {
    ParticleWorld world;
    const ParticleEmitterHandle handle = world.create_emitter();
    world.emitter(handle).set_effect(world.add_effect(make_still_gas(200)));
    world.emitter(handle).set_seed(3);
    world.advance(1.0F / 60.0F);
    const Vec3 extent{0.25F, 0.25F, 0.25F};
    ParticleMover mover{Transform{Basis{}, Vec3{-2.0F, 0.0F, 0.0F}}, extent,
                        Vec3{6.0F, 0.0F, 0.0F}, Vec3{}};
    for (int frame = 0; frame < 40; ++frame) {
        mover.transform.origin =
            mover.transform.origin + (mover.velocity * (1.0F / 60.0F));
        world.advance(1.0F / 60.0F, nullptr,
                      std::span<const ParticleMover>{&mover, 1});
        for (const Particle& particle : world.emitter(handle).particles()) {
            if (!particle.active) {
                continue;
            }
            const Vec3 local = particle.position - mover.transform.origin;
            const bool outside = std::abs(local.x) >= extent.x - 1e-3F ||
                                 std::abs(local.y) >= extent.y - 1e-3F ||
                                 std::abs(local.z) >= extent.z - 1e-3F;
            VOXEL_CHECK(outside);
        }
    }
    float pushed = 0.0F;
    for (const Particle& particle : world.emitter(handle).particles()) {
        pushed = std::max(pushed, particle.velocity.x);
    }
    VOXEL_CHECK(pushed > 1.0F);
}

} // namespace

void test_particles() {
    test_effect_file();
    test_curves();
    test_emission_timing();
    test_motion();
    test_determinism();
    test_local_coordinates();
    test_collision();
    test_sub_emitter();
    test_scene_emitters();
    test_render_batch();
    test_emit_and_light();
    test_destruction_debris();
    test_gas_fills_a_room();
    test_gas_between_emitters();
    test_movers_stir_gas();
}

} // namespace voxel::test
