#include "scenarios/atmosphere.hpp"

#include "scenarios/staging.hpp"

#include <algorithm>
#include <cmath>

namespace voxel::bench {

namespace {

constexpr float wind_heading = 0.349066F;
constexpr Color fog_colour{0.66F, 0.69F, 0.72F};
constexpr std::uint64_t strike_period = 90;

/** Returns the field particle effect of rain or snow. */
ParticleEffectAsset precipitation(bool snow) {
    ParticleEffectAsset effect;
    effect.amount = 16;
    effect.lifetime = 1.0F;
    effect.wind_influence = snow ? 1.0F : 0.6F;
    effect.color = snow ? Color{0.95F, 0.97F, 1.0F} : Color{0.75F, 0.8F, 0.9F};
    effect.draw.sprite = snow ? ParticleSprite::Disc : ParticleSprite::Streak;
    effect.draw.billboard =
        snow ? ParticleBillboard::Camera : ParticleBillboard::Velocity;
    effect.draw.shading = ParticleShading::Analytic;
    effect.draw.layer = ParticleLayer::Sharp;
    effect.draw.size = snow ? 0.022F : 0.008F;
    effect.draw.energy = snow ? 1.3F : 2.0F;
    effect.draw.velocity_stretch = snow ? 0.0F : 0.035F;
    effect.draw.scatter_anisotropy = snow ? 0.4F : 0.7F;
    effect.draw.scatter_floor = snow ? 0.25F : 0.06F;
    effect.field.enabled = true;
    effect.field.extents = {40.0F, snow ? 24.0F : 32.0F, 40.0F};
    effect.field.density = 3.0F;
    effect.field.velocity = {0.0F, snow ? -1.4F : -9.0F, 0.0F};
    effect.field.speed_random = 0.15F;
    effect.field.sway = snow ? Vec3{0.35F, 0.05F, 0.35F} : Vec3{};
    effect.field.sway_frequency = snow ? 0.27F : 1.0F;
    effect.field.alpha = snow ? 0.85F : 0.22F;
    effect.field.impact_ratio = 0.0F;
    return effect;
}

/** Adds a disabled emitter for rain or snow. */
ParticleEmitterHandle add_emitter(Scene& scene, bool snow) {
    const ParticleEffectHandle effect =
        scene.particles().add_effect(precipitation(snow));
    const ParticleEmitterHandle handle = scene.particles().create_emitter();
    scene.particles().emitter(handle).set_effect(effect);
    scene.particles().emitter(handle).set_enabled(false);
    return handle;
}

/** Enables an emitter at an amount ratio and moves it to a position. */
void drive(Scene& scene, ParticleEmitterHandle handle, float amount,
           Vec3 position) {
    ParticleEmitter& emitter = scene.particles().emitter(handle);
    emitter.set_enabled(amount > 0.0F);
    emitter.set_amount_ratio(amount);
    Transform transform{};
    transform.origin = position;
    emitter.teleport(transform);
}

} // namespace

void AtmosphereScene::build(Scene& scene) {
    sun_ = add_camera_and_sun(scene);
    district_.configure_world(scene);
    for (std::uint32_t index = 0; index < lit_buildings; ++index) {
        district_.add(scene, index);
    }
    Environment& environment = scene.environment();
    environment.set_background_mode(BackgroundMode::Sky);
    environment.set_sky_model(SkyModel::Physical);
    rain_ = add_emitter(scene, false);
    snow_ = add_emitter(scene, true);
}

void AtmosphereScene::apply(Scene& scene, const Condition& condition) {
    current_ = condition;
    Environment& environment = scene.environment();
    Clouds clouds = environment.clouds();
    clouds.enabled = true;
    clouds.coverage = condition.cloud_coverage;
    clouds.density = condition.cloud_density;
    clouds.type = condition.cloud_type;
    clouds.wind = {std::cos(wind_heading) * condition.wind, 1.5F,
                   std::sin(wind_heading) * condition.wind};
    environment.set_clouds(clouds);
    Fog fog = environment.fog();
    fog.enabled = condition.fog > 0.0005F;
    fog.density = condition.fog;
    fog.color = fog_colour;
    fog.height = 0.0F;
    fog.falloff = 0.06F;
    fog.distance = 200.0F;
    environment.set_fog(fog);
    const float overcast = std::clamp(
        (condition.cloud_coverage - 0.55F) / (0.95F - 0.55F), 0.0F, 1.0F);
    environment.set_sky_haze(1.0F + 5.0F * overcast);
    scene.weather().set_wind({std::cos(wind_heading) * condition.wind, 0.0F,
                              std::sin(wind_heading) * condition.wind});
    SurfaceWeather surface;
    surface.wetness = std::clamp(condition.rain * 1.6F, 0.0F, 1.0F);
    surface.puddles = condition.rain * condition.rain;
    surface.snow = condition.snow;
    scene.weather().set_surface(surface);
}

void AtmosphereScene::tick(Scene& scene, std::uint64_t frame) {
    const Vec3 camera = scene.camera(scene.current_camera()).position();
    drive(scene, rain_, current_.rain, camera);
    drive(scene, snow_, current_.snow, camera);
    Lightning lightning;
    const std::uint64_t phase = frame % strike_period;
    if (current_.lightning > 0.0F) {
        lightning.flash =
            (phase < 3 ? 1.0F : (phase < 6 ? 0.4F : 0.0F)) * current_.lightning;
    }
    scene.weather().set_lightning(lightning);
}

} // namespace voxel::bench
