#include "tests/check.hpp"

#include <string>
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
    VOXEL_CHECK(
        animation_keys_in_range(events, AnimationRange{0.0F, 0.4F, false}, 1.0F)
            .empty());
    VOXEL_CHECK(
        animation_keys_in_range(events, AnimationRange{0.4F, 0.6F, false}, 1.0F)
            .size() == 1);
    VOXEL_CHECK(
        animation_keys_in_range(events, AnimationRange{0.6F, 0.4F, false}, 1.0F)
            .size() == 1);
    VOXEL_CHECK(
        animation_keys_in_range(events, AnimationRange{0.9F, 0.6F, true}, 1.0F)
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

} // namespace

void test_animation() {
    test_clip_file();
    test_sampling();
    test_keys();
    test_player();
    test_looping();
    test_queue_and_next();
}

} // namespace voxel::test
