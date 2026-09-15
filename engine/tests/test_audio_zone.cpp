#include "tests/check.hpp"

#include <voxel/audio_zone.hpp>

namespace voxel::test {

void test_audio_zone() {
    AudioZone zone;
    AudioZoneSettings settings;
    settings.half_extents = Vec3{2.0F, 2.0F, 2.0F};
    settings.transition_distance = 1.0F;
    zone.set_settings(settings);
    zone.set_transform(Transform{});

    VOXEL_CHECK(approx(zone.weight_at(Vec3{}), 1.0F));
    VOXEL_CHECK(approx(zone.weight_at(Vec3{2.0F, 0.0F, 0.0F}), 0.5F));
    VOXEL_CHECK(approx(zone.weight_at(Vec3{3.0F, 0.0F, 0.0F}), 0.0F));
    VOXEL_CHECK(approx(zone.weight_at(Vec3{1.5F, 0.0F, 0.0F}), 0.75F));
    VOXEL_CHECK(approx(zone.weight_at(Vec3{0.0F, 40.0F, 0.0F}), 0.0F));

    zone.set_transform(Transform{Basis{}, Vec3{10.0F, 0.0F, 0.0F}});
    VOXEL_CHECK(approx(zone.weight_at(Vec3{10.0F, 0.0F, 0.0F}), 1.0F));
    VOXEL_CHECK(approx(zone.weight_at(Vec3{}), 0.0F));

    zone.set_enabled(false);
    VOXEL_CHECK(approx(zone.weight_at(Vec3{10.0F, 0.0F, 0.0F}), 0.0F));
    zone.set_enabled(true);

    AudioZoneSettings clamped;
    clamped.half_extents = Vec3{-1.0F, -2.0F, -3.0F};
    clamped.transition_distance = -5.0F;
    clamped.transition_seconds = -1.0F;
    zone.set_settings(clamped);
    VOXEL_CHECK(approx(zone.settings().half_extents, Vec3{}));
    VOXEL_CHECK(zone.settings().transition_distance > 0.0F);
    VOXEL_CHECK(approx(zone.settings().transition_seconds, 0.0F));

    AudioEnvironment outdoor;
    outdoor.reverb.send = 0.0F;
    outdoor.reverb.decay_seconds = 1.0F;
    outdoor.high_frequency_damping = 0.0F;
    outdoor.ambient_gain = 1.0F;
    AudioEnvironment cave;
    cave.reverb.send = 0.8F;
    cave.reverb.decay_seconds = 5.0F;
    cave.reverb.damping = 0.2F;
    cave.high_frequency_damping = 0.6F;
    cave.ambient_gain = 0.2F;

    const AudioEnvironment half = blend(outdoor, cave, 0.5F);
    VOXEL_CHECK(approx(half.reverb.send, 0.4F));
    VOXEL_CHECK(approx(half.reverb.decay_seconds, 3.0F));
    VOXEL_CHECK(approx(half.high_frequency_damping, 0.3F));
    VOXEL_CHECK(approx(half.ambient_gain, 0.6F));
    VOXEL_CHECK(blend(outdoor, cave, 0.0F) == outdoor);
    VOXEL_CHECK(blend(outdoor, cave, -4.0F) == outdoor);
    const AudioEnvironment saturated = blend(outdoor, cave, 4.0F);
    VOXEL_CHECK(approx(saturated.reverb.send, cave.reverb.send));
    VOXEL_CHECK(
        approx(saturated.reverb.decay_seconds, cave.reverb.decay_seconds));
    VOXEL_CHECK(approx(saturated.reverb.damping, cave.reverb.damping));
    VOXEL_CHECK(
        approx(saturated.high_frequency_damping, cave.high_frequency_damping));
    VOXEL_CHECK(approx(saturated.ambient_gain, cave.ambient_gain));
}

} // namespace voxel::test
