#include "tests/check.hpp"

#include <algorithm>
#include <array>
#include <string>
#include <vector>
#include <voxel/audio_resource.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] AudioResourceAsset make_footsteps(std::size_t count) {
    AudioResourceAsset asset;
    asset.mode = AudioSelectionMode::Random;
    asset.avoid_recent = 1;
    asset.gain = AudioRange{0.8F, 1.0F};
    asset.pitch = AudioRange{0.95F, 1.05F};
    for (std::size_t index = 0; index < count; ++index) {
        AudioResourceEntry entry;
        entry.id = generate_guid();
        entry.clip.asset = generate_guid();
        entry.clip.last_known_path =
            "audio/step" + std::to_string(index) + ".wav";
        asset.entries.push_back(entry);
    }
    return asset;
}

} // namespace

void test_audio_resource() {
    VOXEL_CHECK(audio_selection_mode_key(AudioSelectionMode::Shuffle) ==
                "shuffle");
    VOXEL_CHECK(audio_selection_mode_from_key("sequential") ==
                AudioSelectionMode::Sequential);
    VOXEL_CHECK(audio_selection_mode_from_key("nonsense") ==
                AudioSelectionMode::Random);

    const AudioResourceAsset original = make_footsteps(4);
    const std::string text = write_audio_resource_text(original);
    const AudioResourceAsset parsed = read_audio_resource_text(text);
    VOXEL_CHECK(parsed.mode == original.mode);
    VOXEL_CHECK(parsed.avoid_recent == original.avoid_recent);
    VOXEL_CHECK(parsed.gain == original.gain);
    VOXEL_CHECK(parsed.pitch == original.pitch);
    VOXEL_CHECK(parsed.entries.size() == original.entries.size());
    VOXEL_CHECK(parsed.entries.front().clip.asset ==
                original.entries.front().clip.asset);
    VOXEL_CHECK(parsed.entries.back().clip.last_known_path ==
                "audio/step3.wav");

    VOXEL_CHECK(throws<std::runtime_error>([] {
        static_cast<void>(
            read_audio_resource_text(R"({"format":"voxel.scene"})"));
    }));
    VOXEL_CHECK(throws<std::runtime_error>([] {
        static_cast<void>(read_audio_resource_text(
            R"({"format":"voxel.audio","format_version":9999})"));
    }));

    AudioResourceAsset ordered = make_footsteps(3);
    ordered.mode = AudioSelectionMode::Sequential;
    ordered.avoid_recent = 0;
    ordered.gain = AudioRange{1.0F, 1.0F};
    ordered.pitch = AudioRange{1.0F, 1.0F};
    AudioSelector sequential;
    VOXEL_CHECK(sequential.select(ordered).entry == 0);
    VOXEL_CHECK(sequential.select(ordered).entry == 1);
    VOXEL_CHECK(sequential.select(ordered).entry == 2);
    VOXEL_CHECK(sequential.select(ordered).entry == 0);
    sequential.reset();
    VOXEL_CHECK(sequential.select(ordered).entry == 0);

    AudioSelector first{7};
    AudioSelector second{7};
    AudioResourceAsset random = make_footsteps(5);
    for (int index = 0; index < 32; ++index) {
        VOXEL_CHECK(first.select(random).entry == second.select(random).entry);
    }

    AudioSelector avoiding{11};
    AudioResourceAsset pair = make_footsteps(2);
    pair.avoid_recent = 1;
    std::size_t previous = avoiding.select(pair).entry;
    for (int index = 0; index < 16; ++index) {
        const std::size_t chosen = avoiding.select(pair).entry;
        VOXEL_CHECK(chosen != previous);
        previous = chosen;
    }

    AudioResourceAsset weighted = make_footsteps(2);
    weighted.avoid_recent = 0;
    weighted.entries[0].weight = 0.0F;
    weighted.entries[1].weight = 1.0F;
    AudioSelector weighting{3};
    for (int index = 0; index < 16; ++index) {
        VOXEL_CHECK(weighting.select(weighted).entry == 1);
    }

    AudioResourceAsset shuffled = make_footsteps(4);
    shuffled.mode = AudioSelectionMode::Shuffle;
    shuffled.avoid_recent = 1;
    AudioSelector shuffling{5};
    std::array<int, 4> seen{};
    for (int index = 0; index < 4; ++index) {
        ++seen[shuffling.select(shuffled).entry];
    }
    VOXEL_CHECK(
        std::ranges::all_of(seen, [](int count) { return count == 1; }));

    AudioResourceAsset varying = make_footsteps(1);
    varying.avoid_recent = 0;
    varying.gain = AudioRange{0.5F, 0.5F};
    varying.pitch = AudioRange{2.0F, 2.0F};
    varying.entries[0].gain = 0.5F;
    AudioSelector varied{2};
    const AudioSelection selection = varied.select(varying);
    VOXEL_CHECK(approx(selection.gain, 0.25F));
    VOXEL_CHECK(approx(selection.pitch, 2.0F));

    const AudioResourceAsset empty;
    AudioSelector none;
    VOXEL_CHECK(!none.select(empty).valid());

    VOXEL_CHECK(validate_audio_resource(make_footsteps(3)).empty());
    VOXEL_CHECK(!validate_audio_resource(empty).empty());
    AudioResourceAsset invalid = make_footsteps(2);
    invalid.entries[0].clip = AssetReference{};
    invalid.entries[1].weight = -1.0F;
    invalid.avoid_recent = 4;
    invalid.pitch = AudioRange{2.0F, 1.0F};
    VOXEL_CHECK(validate_audio_resource(invalid).size() >= 3);
}

} // namespace voxel::test
