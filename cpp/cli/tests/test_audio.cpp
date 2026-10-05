#include "output/writer.hpp"
#include "tests/check.hpp"
#include "tests/project_fixture.hpp"

#include <cstdint>
#include <fstream>
#include <string>
#include <vector>
#include <voxel/asset_meta.hpp>
#include <voxel/audio_resource.hpp>

namespace voxel::cli::test {
namespace {

void append_u32(std::string& bytes, std::uint32_t value) {
    for (std::size_t index = 0; index < 4; ++index) {
        bytes.push_back(static_cast<char>((value >> (8u * index)) & 0xFFu));
    }
}

void append_u16(std::string& bytes, std::uint16_t value) {
    bytes.push_back(static_cast<char>(value & 0xFFu));
    bytes.push_back(static_cast<char>((value >> 8u) & 0xFFu));
}

[[nodiscard]] std::string wav_bytes(std::uint32_t frames) {
    const std::uint32_t data_size = frames * 2;
    std::string bytes;
    bytes += "RIFF";
    append_u32(bytes, 36 + data_size);
    bytes += "WAVE";
    bytes += "fmt ";
    append_u32(bytes, 16);
    append_u16(bytes, 1);
    append_u16(bytes, 1);
    append_u32(bytes, 48000);
    append_u32(bytes, 96000);
    append_u16(bytes, 2);
    append_u16(bytes, 16);
    bytes += "data";
    append_u32(bytes, data_size);
    for (std::uint32_t index = 0; index < frames; ++index) {
        append_u16(bytes, static_cast<std::uint16_t>(index * 37));
    }
    return bytes;
}

void write_bytes(const std::filesystem::path& path, const std::string& bytes) {
    std::error_code failure;
    std::filesystem::create_directories(path.parent_path(), failure);
    std::ofstream file{path, std::ios::binary | std::ios::trunc};
    file.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
}

[[nodiscard]] const Value* find_row(const Value& table, std::string_view key,
                                    const std::string& wanted) {
    for (const Value& row : table.items()) {
        const Value* found = row.find(key);
        if (found != nullptr && found->as_text() == wanted) {
            return &row;
        }
    }
    return nullptr;
}

} // namespace

void test_audio_assets() {
    const TempProject project;
    const std::filesystem::path clip = project.root() / "audio" / "step.wav";
    write_bytes(clip, wav_bytes(4800));
    const Guid clip_id = ensure_asset_meta(clip).id;

    AudioResourceAsset resource;
    resource.mode = AudioSelectionMode::Shuffle;
    resource.avoid_recent = 1;
    resource.gain = AudioRange{0.8F, 1.0F};
    resource.pitch = AudioRange{0.9F, 1.1F};
    AudioResourceEntry entry;
    entry.id = generate_guid();
    entry.clip = AssetReference{clip_id, "audio/step.wav"};
    entry.weight = 2.0F;
    resource.entries.push_back(entry);
    static_cast<void>(save_audio_resource(resource, project.root() / "audio" /
                                                        "steps.audio"));

    const Execution listed = project.run({"asset", "list"});
    VOXEL_CHECK(listed.result.ok());
    const Value* clip_row =
        find_row(listed.result.value, "path", "audio/step.wav");
    VOXEL_CHECK(clip_row != nullptr);
    if (clip_row != nullptr) {
        VOXEL_CHECK(text_at(*clip_row, "kind") == "audio");
    }
    const Value* resource_row =
        find_row(listed.result.value, "path", "audio/steps.audio");
    VOXEL_CHECK(resource_row != nullptr);
    if (resource_row != nullptr) {
        VOXEL_CHECK(text_at(*resource_row, "kind") == "audio_resource");
    }

    const Execution filtered =
        project.run({"asset", "list", "--kind", "audio"});
    VOXEL_CHECK(filtered.result.ok());
    VOXEL_CHECK(filtered.result.value.items().size() == 1);

    const Execution shown = project.run({"asset", "show", "audio/step.wav"});
    VOXEL_CHECK(shown.result.ok());
    VOXEL_CHECK(text_at(shown.result.value, "kind") == "audio");
    VOXEL_CHECK(text_at(shown.result.value, "audio_format") == "wav");
    VOXEL_CHECK(number_at(shown.result.value, "channels") == 1);
    VOXEL_CHECK(number_at(shown.result.value, "sample_rate") == 48000);
    VOXEL_CHECK(number_at(shown.result.value, "frames") == 4800);
    VOXEL_CHECK(text_at(shown.result.value, "streaming") == "decompressed");

    const Execution described =
        project.run({"asset", "show", "audio/steps.audio"});
    VOXEL_CHECK(described.result.ok());
    VOXEL_CHECK(text_at(described.result.value, "kind") == "audio_resource");
    VOXEL_CHECK(text_at(described.result.value, "mode") == "shuffle");
    VOXEL_CHECK(number_at(described.result.value, "avoid_recent") == 1);
    VOXEL_CHECK(count_at(described.result.value, "entries") == 1);
    VOXEL_CHECK(count_at(described.result.value, "problems") == 0);
    const Value& entries = at(described.result.value, "entries");
    if (entries.items().size() == 1) {
        VOXEL_CHECK(text_at(entries.items()[0], "clip") == "audio/step.wav");
        VOXEL_CHECK(!entries.items()[0].find("missing")->as_bool());
    }

    const Execution human =
        project.run_human({"asset", "show", "audio/steps.audio"});
    VOXEL_CHECK(human.result.ok());
    VOXEL_CHECK(text_at(human.result.value, "mode") == "shuffle");

    const Execution valid = project.run({"validate"});
    VOXEL_CHECK(valid.result.ok());

    AudioResourceAsset broken = resource;
    broken.entries.front().clip =
        AssetReference{generate_guid(), "audio/gone.wav"};
    static_cast<void>(
        save_audio_resource(broken, project.root() / "audio" / "broken.audio"));
    const Execution invalid = project.run({"validate"});
    VOXEL_CHECK(!invalid.result.ok());
    VOXEL_CHECK(invalid.result.code() == ExitCode::Validation);
    VOXEL_CHECK(contains(write_json(invalid.result.value), "missing"));

    const Execution unreadable =
        project.run({"asset", "show", "audio/nothing.wav"});
    VOXEL_CHECK(!unreadable.result.ok());
    VOXEL_CHECK(unreadable.result.error_key() == "unknown_asset");
}

void test_audio_asset_formats() {
    const TempProject project{"audio-formats"};
    write_bytes(project.root() / "audio" / "step.wav", wav_bytes(4800));
    static_cast<void>(ensure_asset_meta(project.root() / "audio" / "step.wav"));

    const Execution listed = project.run({"asset", "list", "--kind", "audio"});
    VOXEL_CHECK(listed.result.ok());
    VOXEL_CHECK(listed.result.value.items().size() == 1);
    for (const Format format :
         {Format::Human, Format::Json, Format::Ndjson, Format::Tsv}) {
        const std::string text = render(listed.result, format);
        VOXEL_CHECK(contains(text, "audio/step.wav"));
        VOXEL_CHECK(contains(text, "audio"));
    }

    const Execution shown = project.run({"asset", "show", "audio/step.wav"});
    VOXEL_CHECK(shown.result.ok());
    for (const Format format :
         {Format::Human, Format::Json, Format::Ndjson, Format::Tsv}) {
        const std::string text = render(shown.result, format);
        VOXEL_CHECK(contains(text, "48000"));
        VOXEL_CHECK(contains(text, "wav"));
    }
}

void test_audio_component_dry_run() {
    const TempProject project{"audio-dry-run"};
    const std::string address =
        "scenes/main.scene#" + to_string(project.sample().light);

    const Execution attempted = project.run(
        {"component", "add", address, "voxel.audio_source", "--dry-run"});
    VOXEL_CHECK(attempted.result.ok());
    const Execution listed = project.run({"component", "list", address});
    VOXEL_CHECK(listed.result.ok());
    VOXEL_CHECK(
        !contains(write_json(listed.result.value), "voxel.audio_source"));

    VOXEL_CHECK(project.run({"component", "add", address, "voxel.audio_source"})
                    .result.ok());
    const Execution missing =
        project.run({"component", "set", address,
                     "voxel.audio_source.resource=audio/gone.wav"});
    VOXEL_CHECK(!missing.result.ok());

    const Execution zoned =
        project.run({"component", "add", address, "voxel.audio_zone"});
    VOXEL_CHECK(zoned.result.ok());
    const Execution sized = project.run(
        {"component", "set", address, "voxel.audio_zone.half_extents=3,2,3"});
    VOXEL_CHECK(sized.result.ok());
    const Execution shown = project.run({"component", "list", address});
    VOXEL_CHECK(contains(write_json(shown.result.value), "voxel.audio_zone"));
}

void test_audio_scene_validation() {
    const TempProject project;
    const std::string address =
        "scenes/main.scene#" + to_string(project.sample().parent);
    VOXEL_CHECK(
        project.run({"component", "add", address, "voxel.audio_listener"})
            .result.ok());
    const std::string second =
        "scenes/main.scene#" + to_string(project.sample().child);
    VOXEL_CHECK(
        project.run({"component", "add", second, "voxel.audio_listener"})
            .result.ok());

    const Execution checked =
        project.run({"scene", "validate", "scenes/main.scene"});
    VOXEL_CHECK(!checked.result.ok());
    VOXEL_CHECK(checked.result.code() == ExitCode::Validation);
    VOXEL_CHECK(contains(write_json(checked.result.value),
                         "more than one audio listener"));

    const std::string source_address =
        "scenes/main.scene#" + to_string(project.sample().light);
    VOXEL_CHECK(
        project.run({"component", "add", source_address, "voxel.audio_source"})
            .result.ok());
    VOXEL_CHECK(project
                    .run({"component", "set", source_address,
                          "voxel.audio_source.maximum_distance=0.5"})
                    .result.ok());
    const Execution ranged =
        project.run({"scene", "validate", "scenes/main.scene"});
    VOXEL_CHECK(contains(write_json(ranged.result.value), "distance range"));
}

} // namespace voxel::cli::test
