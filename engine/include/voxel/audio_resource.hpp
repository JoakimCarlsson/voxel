#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/audio.hpp>
#include <voxel/guid.hpp>
#include <voxel/property.hpp>

namespace voxel {

inline constexpr std::uint32_t audio_resource_format_version = 1;
inline constexpr std::string_view audio_resource_extension = ".audio";

enum class AudioSelectionMode : std::uint8_t { Sequential, Shuffle, Random };

[[nodiscard]] std::string_view
audio_selection_mode_key(AudioSelectionMode mode) noexcept;
[[nodiscard]] AudioSelectionMode
audio_selection_mode_from_key(std::string_view key) noexcept;

struct AudioResourceEntry {
    Guid id{};
    AssetReference clip{};
    float weight{1.0F};
    float gain{1.0F};

    [[nodiscard]] bool
    operator==(const AudioResourceEntry&) const noexcept = default;
};

struct AudioRange {
    float minimum{1.0F};
    float maximum{1.0F};

    [[nodiscard]] constexpr bool fixed() const noexcept {
        return minimum == maximum;
    }
    [[nodiscard]] constexpr bool
    operator==(const AudioRange&) const noexcept = default;
};

struct AudioResourceAsset {
    Guid id{};
    AudioSelectionMode mode{AudioSelectionMode::Random};
    std::uint32_t avoid_recent{1};
    AudioRange gain{1.0F, 1.0F};
    AudioRange pitch{1.0F, 1.0F};
    AudioBusId bus{};
    std::vector<AudioResourceEntry> entries;

    [[nodiscard]] bool
    operator==(const AudioResourceAsset&) const noexcept = default;
};

[[nodiscard]] std::string
write_audio_resource_text(const AudioResourceAsset& asset);
[[nodiscard]] AudioResourceAsset
read_audio_resource_text(std::string_view source);
[[nodiscard]] AudioResourceAsset
load_audio_resource(const std::filesystem::path& path);
Guid save_audio_resource(const AudioResourceAsset& asset,
                         const std::filesystem::path& path,
                         const std::filesystem::path& backup_directory = {});

struct AudioSelection {
    std::size_t entry{};
    float gain{1.0F};
    float pitch{1.0F};

    [[nodiscard]] bool valid() const noexcept {
        return gain >= 0.0F;
    }
};

class AudioSelector final {
  public:
    AudioSelector() = default;
    explicit AudioSelector(std::uint64_t seed) noexcept : state_{seed} {}

    [[nodiscard]] AudioSelection select(const AudioResourceAsset& asset);
    void reset() noexcept;
    [[nodiscard]] std::uint64_t seed() const noexcept {
        return state_;
    }

  private:
    [[nodiscard]] std::uint64_t next() noexcept;
    [[nodiscard]] float unit() noexcept;

    std::uint64_t state_{0x9E3779B97F4A7C15ull};
    std::size_t cursor_{};
    std::vector<std::size_t> recent_;
    std::vector<std::size_t> bag_;
};

[[nodiscard]] std::vector<std::string>
validate_audio_resource(const AudioResourceAsset& asset);

} // namespace voxel
