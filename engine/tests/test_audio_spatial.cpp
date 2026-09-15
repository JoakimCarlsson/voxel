#include "audio/spatial.hpp"
#include "tests/check.hpp"

namespace voxel::test {

void test_audio_spatial() {
    AudioAttenuation attenuation{};
    attenuation.minimum_distance = 1.0F;
    attenuation.maximum_distance = 11.0F;
    VOXEL_CHECK(approx(distance_attenuation(attenuation, 0.5F), 1.0F));
    VOXEL_CHECK(approx(distance_attenuation(attenuation, 1.0F), 1.0F));
    VOXEL_CHECK(approx(distance_attenuation(attenuation, 20.0F), 0.0F));
    const float near_gain = distance_attenuation(attenuation, 2.0F);
    const float far_gain = distance_attenuation(attenuation, 6.0F);
    VOXEL_CHECK(near_gain > far_gain);
    VOXEL_CHECK(far_gain > 0.0F);

    attenuation.rolloff = AudioRolloff::Linear;
    VOXEL_CHECK(approx(distance_attenuation(attenuation, 6.0F), 0.5F));
    attenuation.rolloff = AudioRolloff::None;
    VOXEL_CHECK(approx(distance_attenuation(attenuation, 500.0F), 1.0F));

    AudioCone cone{};
    VOXEL_CHECK(!cone.directional());
    VOXEL_CHECK(approx(cone_attenuation(cone, ConeAim{Vec3{0.0F, 0.0F, -1.0F},
                                                      Vec3{0.0F, 0.0F, 1.0F}}),
                       1.0F));
    cone.inner_degrees = 60.0F;
    cone.outer_degrees = 120.0F;
    cone.outer_gain = 0.25F;
    VOXEL_CHECK(cone.directional());
    VOXEL_CHECK(approx(cone_attenuation(cone, ConeAim{Vec3{0.0F, 0.0F, -1.0F},
                                                      Vec3{0.0F, 0.0F, -1.0F}}),
                       1.0F));
    VOXEL_CHECK(approx(cone_attenuation(cone, ConeAim{Vec3{0.0F, 0.0F, -1.0F},
                                                      Vec3{0.0F, 0.0F, 1.0F}}),
                       0.25F));
    const float edge = cone_attenuation(
        cone, ConeAim{Vec3{0.0F, 0.0F, -1.0F}, Vec3{1.0F, 0.0F, -1.0F}});
    VOXEL_CHECK(approx(edge, 0.625F, 1e-3F));
    VOXEL_CHECK(approx(cone_attenuation(cone, ConeAim{Vec3{0.0F, 0.0F, -1.0F},
                                                      Vec3{1.0F, 0.0F, 0.0F}}),
                       0.25F));

    SpatialInput input;
    input.source_position = Vec3{5.0F, 0.0F, 0.0F};
    input.attenuation = AudioAttenuation{AudioRolloff::None, 1.0F, 100.0F};
    SpatialResult right = spatialize(input);
    VOXEL_CHECK(right.gain_right > right.gain_left);
    VOXEL_CHECK(approx(right.distance, 5.0F));

    input.source_position = Vec3{-5.0F, 0.0F, 0.0F};
    const SpatialResult left = spatialize(input);
    VOXEL_CHECK(left.gain_left > left.gain_right);
    VOXEL_CHECK(approx(left.gain_left, right.gain_right, 1e-4F));

    input.source_position = Vec3{0.0F, 0.0F, -5.0F};
    const SpatialResult front = spatialize(input);
    VOXEL_CHECK(approx(front.gain_left, front.gain_right, 1e-4F));

    input.source_position = Vec3{0.0F, 0.0F, 5.0F};
    const SpatialResult back = spatialize(input);
    VOXEL_CHECK(approx(back.gain_left, back.gain_right, 1e-4F));
    VOXEL_CHECK(back.gain_left < front.gain_left);

    input.source_position = Vec3{0.0F, 0.0F, -5.0F};
    input.doppler = false;
    VOXEL_CHECK(approx(spatialize(input).rate, 1.0F));
    input.doppler = true;
    input.source_velocity = Vec3{0.0F, 0.0F, 20.0F};
    const SpatialResult approaching = spatialize(input);
    VOXEL_CHECK(approaching.rate > 1.0F);
    input.source_velocity = Vec3{0.0F, 0.0F, -20.0F};
    VOXEL_CHECK(spatialize(input).rate < 1.0F);
    input.doppler_scale = 0.0F;
    VOXEL_CHECK(approx(spatialize(input).rate, 1.0F));

    input.source_position = Vec3{};
    input.doppler = true;
    input.doppler_scale = 1.0F;
    VOXEL_CHECK(approx(spatialize(input).rate, 1.0F));
}

} // namespace voxel::test
