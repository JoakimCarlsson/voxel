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

/** @brief How an audio resource picks among its entries. */
enum class AudioSelectionMode : std::uint8_t { Sequential, Shuffle, Random };

/**
 * @brief Returns the serialized key for a selection mode.
 * @param mode Selection mode.
 * @return Stable text key.
 */
[[nodiscard]] std::string_view
audio_selection_mode_key(AudioSelectionMode mode) noexcept;
/**
 * @brief Parses a selection mode from its serialized key.
 * @param key Text key.
 * @return Matching mode, or the default when unknown.
 */
[[nodiscard]] AudioSelectionMode
audio_selection_mode_from_key(std::string_view key) noexcept;

/** @brief A weighted clip choice in an audio resource. */
struct AudioResourceEntry {
    Guid id{};
    AssetReference clip{};
    float weight{1.0F};
    float gain{1.0F};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const AudioResourceEntry&) const noexcept = default;
};

/** @brief A minimum and maximum value. */
struct AudioRange {
    float minimum{1.0F};
    float maximum{1.0F};

    /**
     * @brief Tells whether the range collapses to one value.
     * @return True when minimum equals maximum.
     */
    [[nodiscard]] constexpr bool fixed() const noexcept {
        return minimum == maximum;
    }
    /**
     * @brief Compares both bounds.
     * @return True when equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const AudioRange&) const noexcept = default;
};

/** @brief An authored set of clips with selection and variation rules. */
struct AudioResourceAsset {
    Guid id{};
    AudioSelectionMode mode{AudioSelectionMode::Random};
    std::uint32_t avoid_recent{1};
    AudioRange gain{1.0F, 1.0F};
    AudioRange pitch{1.0F, 1.0F};
    AudioBusId bus{};
    std::vector<AudioResourceEntry> entries;

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const AudioResourceAsset&) const noexcept = default;
};

/**
 * @brief Serializes a resource to JSON text.
 * @param asset Resource to write.
 * @return Document text.
 */
[[nodiscard]] std::string
write_audio_resource_text(const AudioResourceAsset& asset);
/**
 * @brief Parses a resource from JSON text.
 * @param source Document text.
 * @return The parsed resource.
 */
[[nodiscard]] AudioResourceAsset
read_audio_resource_text(std::string_view source);
/**
 * @brief Loads a resource from a file.
 * @param path Path of the .audio file.
 * @return The parsed resource.
 */
[[nodiscard]] AudioResourceAsset
load_audio_resource(const std::filesystem::path& path);
/**
 * @brief Saves a resource to a file.
 * @param asset Resource to write.
 * @param path Destination path.
 * @param backup_directory Directory for backups of the replaced file.
 * @return Identifier stored with the resource.
 */
Guid save_audio_resource(const AudioResourceAsset& asset,
                         const std::filesystem::path& path,
                         const std::filesystem::path& backup_directory = {});

/** @brief The entry, gain and pitch chosen for one play. */
struct AudioSelection {
    std::size_t entry{};
    float gain{1.0F};
    float pitch{1.0F};

    /**
     * @brief Tells whether a selection was made.
     * @return True when the gain is not negative.
     */
    [[nodiscard]] bool valid() const noexcept {
        return gain >= 0.0F;
    }
};

/** @brief Picks entries of an audio resource deterministically from a seed. */
class AudioSelector final {
  public:
    /** @brief Creates a selector with the default seed. */
    AudioSelector() = default;
    /**
     * @brief Creates a selector with a seed.
     * @param seed Random generator state.
     */
    explicit AudioSelector(std::uint64_t seed) noexcept : state_{seed} {}

    /**
     * @brief Picks an entry and randomizes gain and pitch.
     * @param asset Resource to select from.
     * @return The selection, invalid when the resource has no usable entry.
     */
    [[nodiscard]] AudioSelection select(const AudioResourceAsset& asset);
    /** @brief Clears the selection history. */
    void reset() noexcept;
    /**
     * @brief Returns the generator state.
     * @return The seed.
     */
    [[nodiscard]] std::uint64_t seed() const noexcept {
        return state_;
    }

  private:
    /**
     * @brief Advances the generator.
     * @return Next 64-bit random value.
     */
    [[nodiscard]] std::uint64_t next() noexcept;
    /**
     * @brief Draws a random value.
     * @return Value in 0..1.
     */
    [[nodiscard]] float unit() noexcept;

    std::uint64_t state_{0x9E3779B97F4A7C15ull};
    std::size_t cursor_{};
    std::vector<std::size_t> recent_;
    std::vector<std::size_t> bag_;
};

/**
 * @brief Checks a resource for authoring problems.
 * @param asset Resource to validate.
 * @return One message per problem, empty when valid.
 */
[[nodiscard]] std::vector<std::string>
validate_audio_resource(const AudioResourceAsset& asset);

} // namespace voxel
