#include "output/writer.hpp"
#include "tests/check.hpp"
#include "tests/project_fixture.hpp"

#include <string>
#include <voxel/animation_clip.hpp>

namespace voxel::cli::test {

void test_animation_clips() {
    const TempProject project{"animation"};

    const Execution made =
        project.run({"anim", "new", "anims/swing.anim", "--duration", "1.5",
                     "--loop", "pingpong", "--name", "swing"});
    VOXEL_CHECK(made.result.ok());
    VOXEL_CHECK(text_at(made.result.value, "name") == "swing");
    VOXEL_CHECK(text_at(made.result.value, "loop") == "pingpong");

    const Execution again = project.run({"anim", "new", "anims/swing.anim"});
    VOXEL_CHECK(!again.result.ok());
    VOXEL_CHECK(again.result.error_key() == "already_exists");

    VOXEL_CHECK(project
                    .run({"anim", "track-add", "anims/swing.anim", "position",
                          "--target", "head"})
                    .result.ok());
    VOXEL_CHECK(project
                    .run({"anim", "key-set", "anims/swing.anim", "0", "0",
                          "--value", "0,0,0"})
                    .result.ok());
    VOXEL_CHECK(project
                    .run({"anim", "key-set", "anims/swing.anim", "0", "0.75",
                          "--value", "0,2,0"})
                    .result.ok());
    VOXEL_CHECK(project.run({"anim", "track-add", "anims/swing.anim", "event"})
                    .result.ok());
    VOXEL_CHECK(project
                    .run({"anim", "key-set", "anims/swing.anim", "1", "0.5",
                          "--value", "impact"})
                    .result.ok());

    const Execution shown = project.run({"anim", "show", "anims/swing.anim"});
    VOXEL_CHECK(shown.result.ok());
    VOXEL_CHECK(count_at(shown.result.value, "tracks") == 2);
    VOXEL_CHECK(count_at(shown.result.value, "problems") == 0);
    const Value& tracks = at(shown.result.value, "tracks");
    VOXEL_CHECK(text_at(tracks.items()[0], "target") == "head");
    VOXEL_CHECK(number_at(tracks.items()[0], "keys") == 2);
    VOXEL_CHECK(text_at(tracks.items()[1], "kind") == "event");

    const Execution listed = project.run({"asset", "show", "anims/swing.anim"});
    VOXEL_CHECK(listed.result.ok());
    VOXEL_CHECK(text_at(listed.result.value, "kind") == "animation");
    VOXEL_CHECK(text_at(listed.result.value, "name") == "swing");

    const Execution dry = project.run(
        {"anim", "key-remove", "anims/swing.anim", "0", "0.75", "--dry-run"});
    VOXEL_CHECK(dry.result.ok());
    const AnimationClipAsset kept =
        load_animation_clip(project.root() / "anims" / "swing.anim");
    VOXEL_CHECK(kept.tracks.front().keys.size() == 2);

    VOXEL_CHECK(
        project.run({"anim", "key-remove", "anims/swing.anim", "0", "0.75"})
            .result.ok());
    const AnimationClipAsset trimmed =
        load_animation_clip(project.root() / "anims" / "swing.anim");
    VOXEL_CHECK(trimmed.tracks.front().keys.size() == 1);

    const Execution unknown =
        project.run({"anim", "key-remove", "anims/swing.anim", "9", "0"});
    VOXEL_CHECK(!unknown.result.ok());
    VOXEL_CHECK(unknown.result.error_key() == "unknown_track");

    VOXEL_CHECK(project.run({"anim", "track-remove", "anims/swing.anim", "1"})
                    .result.ok());
    const AnimationClipAsset single =
        load_animation_clip(project.root() / "anims" / "swing.anim");
    VOXEL_CHECK(single.tracks.size() == 1);

    const Execution retimed =
        project.run({"anim", "set", "anims/swing.anim", "--duration", "2.0",
                     "--loop", "linear"});
    VOXEL_CHECK(retimed.result.ok());
    VOXEL_CHECK(text_at(retimed.result.value, "loop") == "linear");

    VOXEL_CHECK(project
                    .run({"anim", "track-add", "anims/swing.anim", "scale",
                          "--interpolation", "cubic"})
                    .result.ok());
    VOXEL_CHECK(
        project
            .run({"anim", "key-set", "anims/swing.anim", "1", "0.5", "--value",
                  "2,2,2", "--transition", "back", "--ease", "out"})
            .result.ok());
    const AnimationClipAsset scaled =
        load_animation_clip(project.root() / "anims" / "swing.anim");
    VOXEL_CHECK(scaled.tracks.back().kind == AnimationTrackKind::Scale);
    VOXEL_CHECK(scaled.tracks.back().interpolation ==
                AnimationInterpolation::Cubic);
    VOXEL_CHECK(scaled.tracks.back().keys.front().easing.transition ==
                AnimationTransition::Back);
    VOXEL_CHECK(scaled.tracks.back().keys.front().easing.ease ==
                AnimationEase::Out);

    VOXEL_CHECK(
        project.run({"anim", "marker-set", "anims/swing.anim", "impact", "0.5"})
            .result.ok());
    const Execution marked = project.run({"anim", "show", "anims/swing.anim"});
    VOXEL_CHECK(marked.result.ok());
    VOXEL_CHECK(count_at(marked.result.value, "markers") == 1);
    VOXEL_CHECK(text_at(at(marked.result.value, "markers").items()[0],
                        "name") == "impact");
    const Execution missing =
        project.run({"anim", "marker-remove", "anims/swing.anim", "other"});
    VOXEL_CHECK(!missing.result.ok());
    VOXEL_CHECK(missing.result.error_key() == "unknown_marker");
    VOXEL_CHECK(
        project.run({"anim", "marker-remove", "anims/swing.anim", "impact"})
            .result.ok());
    VOXEL_CHECK(load_animation_clip(project.root() / "anims" / "swing.anim")
                    .markers.empty());

    const Execution rejected =
        project.run({"anim", "show", "scenes/main.scene"});
    VOXEL_CHECK(!rejected.result.ok());
    VOXEL_CHECK(rejected.result.error_key() == "not_an_animation");
}

void test_animation_component() {
    const TempProject project{"animation-component"};
    const std::string address =
        "scenes/main.scene#" + to_string(project.sample().light);
    VOXEL_CHECK(project.run({"anim", "new", "anims/swing.anim"}).result.ok());
    VOXEL_CHECK(
        project.run({"anim", "track-add", "anims/swing.anim", "position"})
            .result.ok());
    VOXEL_CHECK(project
                    .run({"anim", "key-set", "anims/swing.anim", "0", "0",
                          "--value", "0,0,0"})
                    .result.ok());

    VOXEL_CHECK(
        project.run({"component", "add", address, "voxel.animation_player"})
            .result.ok());
    const Execution listed = project.run({"component", "list", address});
    VOXEL_CHECK(
        contains(write_json(listed.result.value), "voxel.animation_player"));

    VOXEL_CHECK(project
                    .run({"component", "set", address,
                          "voxel.animation_player.autoplay=swing"})
                    .result.ok());
    const Execution checked =
        project.run({"scene", "validate", "scenes/main.scene"});
    VOXEL_CHECK(!checked.result.ok());
    VOXEL_CHECK(contains(write_json(checked.result.value),
                         "autoplays an animation but has no clips"));
}

} // namespace voxel::cli::test
