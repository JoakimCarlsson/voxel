#include "tests/check.hpp"

#include <algorithm>
#include <cmath>
#include <string>
#include <vector>
#include <voxel/animation.hpp>
#include <voxel/scene.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] AnimationClipAsset make_swing() {
    AnimationClipAsset clip;
    clip.name = "swing";
    clip.duration_seconds = 1.0F;
    clip.loop = AnimationLoopMode::None;

    AnimationTrack position;
    position.kind = AnimationTrackKind::Position;
    position.keys.push_back(AnimationKey{0.0F, Vec3{0.0F, 0.0F, 0.0F}});
    position.keys.push_back(AnimationKey{1.0F, Vec3{0.0F, 2.0F, 0.0F}});
    clip.tracks.push_back(position);

    AnimationTrack events;
    events.kind = AnimationTrackKind::Event;
    AnimationKey impact;
    impact.time = 0.5F;
    impact.event = "impact";
    events.keys.push_back(impact);
    clip.tracks.push_back(events);
    return clip;
}

void test_clip_file() {
    const AnimationClipAsset original = make_swing();
    const std::string text = write_animation_clip_text(original);
    const AnimationClipAsset parsed = read_animation_clip_text(text);
    VOXEL_CHECK(parsed.name == "swing");
    VOXEL_CHECK(parsed.loop == AnimationLoopMode::None);
    VOXEL_CHECK(parsed.tracks.size() == 2);
    VOXEL_CHECK(parsed.tracks.front().keys.size() == 2);
    VOXEL_CHECK(parsed.tracks.back().keys.front().event == "impact");
    VOXEL_CHECK(validate_animation_clip(parsed).empty());

    VOXEL_CHECK(throws<std::runtime_error>([] {
        static_cast<void>(
            read_animation_clip_text(R"({"format":"voxel.scene"})"));
    }));
    VOXEL_CHECK(throws<std::runtime_error>([] {
        static_cast<void>(read_animation_clip_text(
            R"({"format":"voxel.animation","format_version":9999})"));
    }));
}

void test_sampling() {
    const AnimationClipAsset clip = make_swing();
    const AnimationTrack& position = clip.tracks.front();
    VOXEL_CHECK(
        approx(sample_animation_vector(position, 0.5F, Vec3{}).y, 1.0F));
    VOXEL_CHECK(
        approx(sample_animation_vector(position, -1.0F, Vec3{}).y, 0.0F));
    VOXEL_CHECK(
        approx(sample_animation_vector(position, 5.0F, Vec3{}).y, 2.0F));

    AnimationTrack stepped = position;
    stepped.interpolation = AnimationInterpolation::Nearest;
    VOXEL_CHECK(approx(sample_animation_vector(stepped, 0.9F, Vec3{}).y, 0.0F));

    const AnimationTrack& events = clip.tracks.back();
    VOXEL_CHECK(animation_keys_in_range(
                    events, AnimationRange{0.0F, 0.4F, 0.0F, 1.0F, false})
                    .empty());
    VOXEL_CHECK(animation_keys_in_range(
                    events, AnimationRange{0.4F, 0.6F, 0.0F, 1.0F, false})
                    .size() == 1);
    VOXEL_CHECK(animation_keys_in_range(
                    events, AnimationRange{0.6F, 0.4F, 0.0F, 1.0F, false})
                    .size() == 1);
    VOXEL_CHECK(animation_keys_in_range(
                    events, AnimationRange{0.9F, 0.6F, 0.0F, 1.0F, true})
                    .size() == 1);
}

void test_keys() {
    AnimationTrack track;
    track.kind = AnimationTrackKind::Position;
    static_cast<void>(
        set_animation_key(track, AnimationKey{1.0F, Vec3{0.0F, 1.0F, 0.0F}}));
    static_cast<void>(
        set_animation_key(track, AnimationKey{0.0F, Vec3{0.0F, 0.0F, 0.0F}}));
    VOXEL_CHECK(track.keys.size() == 2);
    VOXEL_CHECK(approx(track.keys.front().time, 0.0F));
    static_cast<void>(
        set_animation_key(track, AnimationKey{1.0F, Vec3{0.0F, 5.0F, 0.0F}}));
    VOXEL_CHECK(track.keys.size() == 2);
    VOXEL_CHECK(approx(track.keys.back().vector.y, 5.0F));
    VOXEL_CHECK(erase_animation_key(track, 1.0F));
    VOXEL_CHECK(!erase_animation_key(track, 1.0F));
    VOXEL_CHECK(track.keys.size() == 1);
}

void test_player() {
    Scene scene;
    const EntityHandle entity = scene.create_entity(EntityConfig{"Hammer"});
    const AnimationPlayerHandle handle = scene.create_animation_player(entity);
    VOXEL_CHECK(scene.find_animation_player(entity) == handle);

    AnimationWorld& animations = scene.animations();
    const AnimationClipHandle clip = animations.add_clip(make_swing());
    AnimationPlayer& player = animations.player(handle);
    player.add_clip("swing", clip);
    VOXEL_CHECK(player.has_clip("swing"));
    player.play("swing");
    VOXEL_CHECK(player.playing());

    scene.advance_animations(0.25F);
    VOXEL_CHECK(approx(player.position(), 0.25F));
    VOXEL_CHECK(approx(scene.entity(entity).transform().origin.y, 0.5F));
    VOXEL_CHECK(scene.animation_events().empty());

    scene.advance_animations(0.5F);
    VOXEL_CHECK(scene.animation_events().size() == 1);
    VOXEL_CHECK(scene.animation_events().front().name == "impact");
    VOXEL_CHECK(scene.animation_events().front().player == entity);

    scene.advance_animations(0.5F);
    VOXEL_CHECK(!player.playing());
    VOXEL_CHECK(approx(scene.entity(entity).transform().origin.y, 2.0F));

    player.play("swing");
    scene.advance_animations(2.0F);
    VOXEL_CHECK(!player.playing());

    scene.destroy_animation_player(handle);
    VOXEL_CHECK(!scene.find_animation_player(entity).valid());
}

void test_looping() {
    Scene scene;
    const EntityHandle entity = scene.create_entity(EntityConfig{"Fan"});
    const AnimationPlayerHandle handle = scene.create_animation_player(entity);
    AnimationClipAsset spin = make_swing();
    spin.loop = AnimationLoopMode::Linear;
    const AnimationClipHandle clip = scene.animations().add_clip(spin);
    AnimationPlayer& player = scene.animations().player(handle);
    player.add_clip("spin", clip);
    player.play("spin");
    scene.advance_animations(1.5F);
    VOXEL_CHECK(player.playing());
    VOXEL_CHECK(approx(player.position(), 0.5F));
    VOXEL_CHECK(scene.animation_events().size() == 1);
}

void test_queue_and_next() {
    Scene scene;
    const EntityHandle entity = scene.create_entity(EntityConfig{"Door"});
    const AnimationPlayerHandle handle = scene.create_animation_player(entity);
    AnimationWorld& animations = scene.animations();
    const AnimationClipHandle open = animations.add_clip(make_swing());
    AnimationClipAsset shut_asset = make_swing();
    shut_asset.name = "shut";
    const AnimationClipHandle shut = animations.add_clip(shut_asset);
    AnimationPlayer& player = animations.player(handle);
    player.add_clip("open", open);
    player.add_clip("shut", shut);
    player.play("open");
    player.queue("shut");
    scene.advance_animations(1.5F);
    VOXEL_CHECK(player.current_clip() == "shut");
    VOXEL_CHECK(player.playing());

    player.stop();
    player.set_next("open", "shut");
    player.play("open");
    scene.advance_animations(1.5F);
    VOXEL_CHECK(player.current_clip() == "shut");
}

void test_easing_and_cubic() {
    VOXEL_CHECK(approx(animation_ease_curve(0.5F, AnimationEasing{}), 0.5F));
    const AnimationEasing quad_in{AnimationTransition::Quad, AnimationEase::In};
    VOXEL_CHECK(approx(animation_ease_curve(0.5F, quad_in), 0.25F));
    const AnimationEasing quad_out{AnimationTransition::Quad,
                                   AnimationEase::Out};
    VOXEL_CHECK(approx(animation_ease_curve(0.5F, quad_out), 0.75F));
    VOXEL_CHECK(approx(animation_ease_curve(0.0F, quad_out), 0.0F));
    VOXEL_CHECK(approx(animation_ease_curve(1.0F, quad_out), 1.0F));

    AnimationTrack eased;
    eased.kind = AnimationTrackKind::Position;
    AnimationKey first{0.0F, Vec3{}};
    first.easing = quad_in;
    eased.keys.push_back(first);
    eased.keys.push_back(AnimationKey{1.0F, Vec3{0.0F, 4.0F, 0.0F}});
    VOXEL_CHECK(approx(sample_animation_vector(eased, 0.5F, Vec3{}).y, 1.0F));

    AnimationTrack curved;
    curved.kind = AnimationTrackKind::Position;
    curved.interpolation = AnimationInterpolation::Cubic;
    curved.keys.push_back(AnimationKey{0.0F, Vec3{}});
    curved.keys.push_back(AnimationKey{1.0F, Vec3{}});
    curved.keys.push_back(AnimationKey{2.0F, Vec3{0.0F, 1.0F, 0.0F}});
    curved.keys.push_back(AnimationKey{3.0F, Vec3{0.0F, 3.0F, 0.0F}});
    VOXEL_CHECK(approx(sample_animation_vector(curved, 2.0F, Vec3{}).y, 1.0F));
    VOXEL_CHECK(sample_animation_vector(curved, 1.5F, Vec3{}).y < 0.5F);

    const AnimationClipAsset parsed =
        read_animation_clip_text(write_animation_clip_text([] {
            AnimationClipAsset clip;
            clip.name = "eased";
            AnimationTrack track;
            track.kind = AnimationTrackKind::Scale;
            track.interpolation = AnimationInterpolation::Cubic;
            AnimationKey key{0.0F, animation_default_scale};
            key.easing = AnimationEasing{AnimationTransition::Back,
                                         AnimationEase::OutIn};
            track.keys.push_back(key);
            clip.tracks.push_back(track);
            clip.markers.push_back(AnimationMarker{"hit", 0.0F});
            return clip;
        }()));
    VOXEL_CHECK(parsed.tracks.front().kind == AnimationTrackKind::Scale);
    VOXEL_CHECK(parsed.tracks.front().interpolation ==
                AnimationInterpolation::Cubic);
    VOXEL_CHECK(parsed.tracks.front().keys.front().easing.transition ==
                AnimationTransition::Back);
    VOXEL_CHECK(parsed.tracks.front().keys.front().easing.ease ==
                AnimationEase::OutIn);
    VOXEL_CHECK(parsed.markers.size() == 1);
    VOXEL_CHECK(parsed.markers.front().name == "hit");
}

void test_markers() {
    AnimationClipAsset clip;
    clip.name = "shot";
    clip.duration_seconds = 2.0F;
    set_animation_marker(clip, AnimationMarker{"end", 1.5F});
    set_animation_marker(clip, AnimationMarker{"start", 0.5F});
    VOXEL_CHECK(clip.markers.size() == 2);
    VOXEL_CHECK(clip.markers.front().name == "start");
    set_animation_marker(clip, AnimationMarker{"end", 1.0F});
    VOXEL_CHECK(clip.markers.size() == 2);
    VOXEL_CHECK(approx(find_animation_marker(clip, "end")->time, 1.0F));
    VOXEL_CHECK(find_animation_marker(clip, "missing") == nullptr);
    set_animation_marker(clip, AnimationMarker{"late", 9.0F});
    const std::vector<std::string> problems = validate_animation_clip(clip);
    VOXEL_CHECK(std::ranges::any_of(problems, [](const std::string& text) {
        return text.find("late") != std::string::npos;
    }));
    VOXEL_CHECK(erase_animation_marker(clip, "late"));
    VOXEL_CHECK(!erase_animation_marker(clip, "late"));
}

void test_scale_track() {
    Scene scene;
    const EntityHandle entity = scene.create_entity(EntityConfig{"Balloon"});
    const AnimationPlayerHandle handle = scene.create_animation_player(entity);
    AnimationClipAsset clip;
    clip.name = "swell";
    clip.duration_seconds = 1.0F;
    AnimationTrack scale;
    scale.kind = AnimationTrackKind::Scale;
    scale.keys.push_back(AnimationKey{0.0F, animation_default_scale});
    scale.keys.push_back(AnimationKey{1.0F, Vec3{3.0F, 3.0F, 3.0F}});
    clip.tracks.push_back(scale);
    AnimationTrack rotation;
    rotation.kind = AnimationTrackKind::Rotation;
    rotation.keys.push_back(AnimationKey{
        0.0F, Vec3{}, quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, 0.0F)});
    rotation.keys.push_back(AnimationKey{
        1.0F, Vec3{},
        quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(90.0F))});
    clip.tracks.push_back(rotation);
    AnimationWorld& animations = scene.animations();
    AnimationPlayer& player = animations.player(handle);
    player.add_clip("swell", animations.add_clip(clip));
    player.play("swell");
    scene.advance_animations(0.5F);
    const Transform pose = scene.entity(entity).transform();
    VOXEL_CHECK(approx(basis_scale(pose.basis).x, 2.0F, 1e-3F));
    VOXEL_CHECK(approx(basis_scale(pose.basis).z, 2.0F, 1e-3F));
    VOXEL_CHECK(approx(basis_rotation(pose.basis).y,
                       std::sin(radians(45.0F) * 0.5F), 1e-3F));
}

void test_sections() {
    Scene scene;
    const EntityHandle entity = scene.create_entity(EntityConfig{"Gate"});
    const AnimationPlayerHandle handle = scene.create_animation_player(entity);
    AnimationClipAsset clip = make_swing();
    clip.duration_seconds = 4.0F;
    clip.tracks.front().keys.back().time = 4.0F;
    clip.markers.push_back(AnimationMarker{"open", 1.0F});
    clip.markers.push_back(AnimationMarker{"shut", 2.0F});
    AnimationWorld& animations = scene.animations();
    AnimationPlayer& player = animations.player(handle);
    player.add_clip("gate", animations.add_clip(clip));
    player.play_section("gate", AnimationSectionRange{1.0F, 2.0F});
    scene.advance_animations(0.0F);
    VOXEL_CHECK(player.has_section());
    VOXEL_CHECK(approx(player.section().from, 1.0F));
    VOXEL_CHECK(approx(player.section().to, 2.0F));
    scene.advance_animations(0.5F);
    VOXEL_CHECK(approx(player.position(), 1.5F));
    scene.advance_animations(1.0F);
    VOXEL_CHECK(approx(player.position(), 2.0F));
    VOXEL_CHECK(!player.playing());

    player.play_section_with_markers("gate",
                                     AnimationMarkerRange{"open", "shut"});
    scene.advance_animations(0.0F);
    VOXEL_CHECK(approx(player.section().from, 1.0F));
    VOXEL_CHECK(approx(player.section().to, 2.0F));
    player.stop();
    player.reset_section();
    player.play("gate");
    scene.advance_animations(3.0F);
    VOXEL_CHECK(approx(player.position(), 3.0F));
}

void test_capture_and_status() {
    Scene scene;
    const EntityHandle entity = scene.create_entity(EntityConfig{"Arm"});
    const AnimationPlayerHandle handle = scene.create_animation_player(entity);
    AnimationWorld& animations = scene.animations();
    AnimationPlayer& player = animations.player(handle);
    player.add_clip("swing", animations.add_clip(make_swing()));
    scene.set_entity_transform(entity,
                               Transform{Basis{}, Vec3{0.0F, 10.0F, 0.0F}});
    player.play_with_capture("swing", 1.0F);
    VOXEL_CHECK(player.capture_pending());
    scene.advance_animations(0.5F);
    VOXEL_CHECK(!player.capture_pending());
    VOXEL_CHECK(scene.entity(entity).transform().origin.y > 4.0F);
    VOXEL_CHECK(scene.animation_status_events().size() == 1);
    VOXEL_CHECK(scene.animation_status_events().front().status ==
                AnimationStatusKind::Started);
    VOXEL_CHECK(scene.animation_status_events().front().clip == "swing");
    scene.advance_animations(0.5F);
    VOXEL_CHECK(approx(scene.entity(entity).transform().origin.y, 2.0F, 1e-3F));
    VOXEL_CHECK(scene.animation_status_events().size() == 1);
    VOXEL_CHECK(scene.animation_status_events().front().status ==
                AnimationStatusKind::Finished);
    VOXEL_CHECK(!player.playing());
}

void test_root_motion() {
    Scene scene;
    const EntityHandle entity = scene.create_entity(EntityConfig{"Walker"});
    EntityConfig root_config;
    root_config.name = "Root";
    root_config.parent = entity;
    const EntityHandle root = scene.create_entity(root_config);
    const AnimationPlayerHandle handle = scene.create_animation_player(entity);
    AnimationClipAsset clip;
    clip.name = "walk";
    clip.duration_seconds = 1.0F;
    clip.loop = AnimationLoopMode::Linear;
    AnimationTrack position;
    position.kind = AnimationTrackKind::Position;
    position.target = "Root";
    position.keys.push_back(AnimationKey{0.0F, Vec3{}});
    position.keys.push_back(AnimationKey{1.0F, Vec3{0.0F, 0.0F, 4.0F}});
    clip.tracks.push_back(position);
    AnimationWorld& animations = scene.animations();
    AnimationPlayer& player = animations.player(handle);
    player.add_clip("walk", animations.add_clip(clip));
    player.set_root_motion_target("Root");
    player.play("walk");
    scene.advance_animations(0.5F);
    VOXEL_CHECK(approx(player.root_motion().position.z, 2.0F, 1e-3F));
    VOXEL_CHECK(approx(scene.entity(root).transform().origin.z, 0.0F));
    scene.advance_animations(0.5F);
    VOXEL_CHECK(
        approx(player.root_motion_accumulator().position.z, 4.0F, 1e-3F));
    player.reset_root_motion();
    VOXEL_CHECK(approx(player.root_motion_accumulator().position.z, 0.0F));
}

} // namespace

void test_animation() {
    test_clip_file();
    test_sampling();
    test_keys();
    test_player();
    test_looping();
    test_queue_and_next();
    test_easing_and_cubic();
    test_markers();
    test_scale_track();
    test_sections();
    test_capture_and_status();
    test_root_motion();
}

} // namespace voxel::test
