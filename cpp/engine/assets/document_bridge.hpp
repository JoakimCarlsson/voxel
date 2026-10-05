#pragma once

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/animation_clip.hpp>
#include <voxel/audio_resource.hpp>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/game_schema.hpp>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>
#include <voxel/particle_effect.hpp>
#include <voxel/project.hpp>
#include <voxel/scene_asset.hpp>

extern "C" {

/**
 * A caller-owned byte buffer that Rust writes into. Mirrors `Buffer` in
 * `engine/rust/voxel_native/src/ffi/buffer.rs`.
 */
struct VoxelDocumentBuffer {
    /** First byte; may be null when capacity is zero. */
    std::uint8_t* data;
    /** Bytes Rust may write. */
    std::size_t capacity;
    /** Set by Rust to the full number of bytes the content needs. */
    std::size_t length;
};

/**
 * @brief Runs one operation of the Rust document crate.
 * @param op Operation code, one of voxel::DocumentOp.
 * @param input Request bytes in the layout of
 * `engine/rust/voxel_native/src/ffi/document_layout.rs`; may be null when
 * length is zero.
 * @param length Size of input.
 * @param output Receives the answer. On voxel_document_ok its length is the
 * bytes written; on voxel_document_buffer_too_small it is the bytes needed.
 * @param message Receives a UTF-8 description on a failure, truncated to its
 * capacity; its length is the full size.
 * @return voxel_document_ok, voxel_document_buffer_too_small or a failure
 * status.
 */
std::int32_t voxel_document_call(std::uint32_t op, const std::uint8_t* input,
                                 std::size_t length,
                                 VoxelDocumentBuffer* output,
                                 VoxelDocumentBuffer* message);

} // extern "C"

namespace voxel {

/** Outcome of voxel_document_call; mirrors `Status` in `ffi/status.rs`. */
inline constexpr std::int32_t voxel_document_ok = 0;
/** The output buffer was too small; its length is the size needed. */
inline constexpr std::int32_t voxel_document_buffer_too_small = 1;

/** Operation codes of voxel_document_call; mirror `document.rs`. */
enum class DocumentOp : std::uint8_t {
    JsonParse = 0,
    JsonWrite = 1,
    ReadText = 2,
    WriteText = 3,
    Load = 4,
    Save = 5,
    Insert = 6,
    Effective = 7,
    Validate = 8,
    WriteFile = 10,
    ReplaceFile = 11,
    MetaLoad = 12,
    MetaSave = 13,
    MetaEnsure = 14,
    Scan = 15,
    Move = 16,
    Duplicate = 17,
    Recover = 18,
    ValidateAsset = 19,
    SchemaRead = 20,
    SchemaWrite = 21,
    Fingerprint = 22,
    ExecutableIdentity = 23,
    ProjectRead = 24,
    ProjectWrite = 25,
    BuiltinSchemas = 26,
};

/** Document file formats; mirror `FormatKind` in the Rust crate. */
enum class DocumentFormat : std::uint8_t {
    Scene = 0,
    Prefab = 1,
    Ui = 2,
    AnimationClip = 3,
    AudioResource = 4,
    ParticleEffect = 5,
};

/** Appends little-endian values to a request for the Rust document crate. */
class ByteWriter final {
  public:
    /** @brief Appends a byte. */
    void u8(std::uint8_t value);
    /** @brief Appends a boolean as one byte. */
    void boolean(bool value);
    /** @brief Appends a 32-bit unsigned integer. */
    void u32(std::uint32_t value);
    /** @brief Appends a 32-bit signed integer. */
    void i32(std::int32_t value);
    /** @brief Appends a 64-bit unsigned integer. */
    void u64(std::uint64_t value);
    /** @brief Appends a 64-bit signed integer. */
    void i64(std::int64_t value);
    /** @brief Appends a 32-bit float. */
    void f32(float value);
    /** @brief Appends a 64-bit float. */
    void f64(double value);
    /**
     * @brief Appends an element count.
     * @param count Number of elements that follow.
     * @throws std::runtime_error If the count does not fit in 32 bits.
     */
    void count(std::size_t count);
    /**
     * @brief Appends a length-prefixed string.
     * @param text String bytes.
     * @throws std::runtime_error If the length does not fit in 32 bits.
     */
    void string(std::string_view text);
    /** @brief Appends an identifier. */
    void guid(Guid value);
    /** @brief Appends a vector. */
    void vec3(Vec3 value);
    /** @brief Appends a colour. */
    void color(Color value);
    /** @brief Appends a quaternion. */
    void quat(Quat value);
    /** @brief Appends a transform as basis columns then origin. */
    void transform(const Transform& value);

    /** @brief Returns the bytes written so far. */
    [[nodiscard]] const std::vector<std::uint8_t>& bytes() const noexcept {
        return bytes_;
    }

  private:
    std::vector<std::uint8_t> bytes_;
};

/** Reads little-endian values from an answer of the Rust document crate. */
class ByteReader final {
  public:
    /**
     * @brief Starts reading at the first byte.
     * @param bytes Answer bytes; must outlive the reader.
     */
    explicit ByteReader(std::span<const std::uint8_t> bytes) noexcept
        : bytes_{bytes} {}

    /** @brief Reads a byte. @throws std::runtime_error When truncated. */
    [[nodiscard]] std::uint8_t u8();
    /** @brief Reads a boolean. @throws std::runtime_error When truncated. */
    [[nodiscard]] bool boolean();
    /** @brief Reads a 32-bit unsigned integer. @throws std::runtime_error
     * When truncated. */
    [[nodiscard]] std::uint32_t u32();
    /** @brief Reads a 32-bit signed integer. @throws std::runtime_error When
     * truncated. */
    [[nodiscard]] std::int32_t i32();
    /** @brief Reads a 64-bit unsigned integer. @throws std::runtime_error
     * When truncated. */
    [[nodiscard]] std::uint64_t u64();
    /** @brief Reads a 64-bit signed integer. @throws std::runtime_error When
     * truncated. */
    [[nodiscard]] std::int64_t i64();
    /** @brief Reads a 32-bit float. @throws std::runtime_error When
     * truncated. */
    [[nodiscard]] float f32();
    /** @brief Reads a 64-bit float. @throws std::runtime_error When
     * truncated. */
    [[nodiscard]] double f64();
    /**
     * @brief Reads an element count and checks the rest can hold it.
     * @throws std::runtime_error When truncated or the count is impossible.
     */
    [[nodiscard]] std::size_t count();
    /** @brief Reads a length-prefixed string. @throws std::runtime_error When
     * truncated. */
    [[nodiscard]] std::string string();
    /** @brief Reads an identifier. @throws std::runtime_error When
     * truncated. */
    [[nodiscard]] Guid guid();
    /** @brief Reads a vector. @throws std::runtime_error When truncated. */
    [[nodiscard]] Vec3 vec3();
    /** @brief Reads a colour. @throws std::runtime_error When truncated. */
    [[nodiscard]] Color color();
    /** @brief Reads a quaternion. @throws std::runtime_error When
     * truncated. */
    [[nodiscard]] Quat quat();
    /** @brief Reads a transform. @throws std::runtime_error When
     * truncated. */
    [[nodiscard]] Transform transform();

    /** @brief Returns the bytes not yet read. */
    [[nodiscard]] std::span<const std::uint8_t> rest() const noexcept {
        return bytes_.subspan(position_);
    }

  private:
    [[nodiscard]] std::span<const std::uint8_t> take(std::size_t count);

    std::span<const std::uint8_t> bytes_;
    std::size_t position_{};
};

/**
 * @brief Converts a path to the UTF-8 text the Rust crate takes.
 * @param path Path to convert.
 * @return The path as UTF-8, empty for an empty path.
 */
[[nodiscard]] std::string path_text(const std::filesystem::path& path);

/**
 * @brief Converts UTF-8 text from the Rust crate to a path.
 * @param text The path as UTF-8.
 * @return The path, empty for empty text.
 */
[[nodiscard]] std::filesystem::path path_from_text(std::string_view text);

/**
 * @brief Runs an operation of the Rust document crate, growing the answer
 * buffer when the first one is too small.
 * @param op Operation to run.
 * @param request Request bytes.
 * @return The answer bytes.
 * @throws std::runtime_error With the crate's message when it refuses.
 */
[[nodiscard]] std::vector<std::uint8_t>
document_call(DocumentOp op, const ByteWriter& request);

/**
 * @brief Appends a property value with every field.
 * @param out Request being built.
 * @param value Value to append.
 */
void put_property_value(ByteWriter& out, const PropertyValue& value);
/**
 * @brief Reads a property value.
 * @param in Answer being read.
 * @return The value.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] PropertyValue get_property_value(ByteReader& in);
/**
 * @brief Appends the entities and prefab instances of a document.
 * @param out Request being built.
 * @param document Document to append.
 */
void put_document(ByteWriter& out, const EntityDocument& document);
/**
 * @brief Reads the entities and prefab instances of a document.
 * @param in Answer being read.
 * @return The document.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] EntityDocument get_document(ByteReader& in);
/**
 * @brief Appends a prefab instance.
 * @param out Request being built.
 * @param instance Instance to append.
 */
void put_instance(ByteWriter& out, const PrefabInstanceRecord& instance);
/**
 * @brief Appends a scene: identity, entities and settings.
 * @param out Request being built.
 * @param asset Scene to append.
 */
void put_scene(ByteWriter& out, const SceneAsset& asset);
/**
 * @brief Reads a scene.
 * @param in Answer being read.
 * @return The scene; the settings the file does not hold keep their defaults.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] SceneAsset get_scene(ByteReader& in);

/**
 * @brief Appends a prefab or interface file: identity and entities.
 * @param out Request being built.
 * @param id Asset identity.
 * @param content The entities and instances.
 */
void put_entity_asset(ByteWriter& out, Guid id, const EntityDocument& content);
/**
 * @brief Reads a prefab or interface file.
 * @param in Answer being read.
 * @param id Receives the asset identity.
 * @return The entities and instances.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] EntityDocument get_entity_asset(ByteReader& in, Guid& id);

/**
 * @brief Appends component type descriptions.
 * @param out Request being built.
 * @param types Descriptors to append.
 */
void put_component_types(ByteWriter& out,
                         std::span<const ComponentTypeDescriptor> types);
/**
 * @brief Reads component type descriptions.
 * @param in Answer being read.
 * @return The descriptors.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] std::vector<ComponentTypeDescriptor>
get_component_types(ByteReader& in);
/**
 * @brief Appends a game schema.
 * @param out Request being built.
 * @param schema Schema to append.
 */
void put_game_schema(ByteWriter& out, const GameSchema& schema);
/**
 * @brief Reads a game schema.
 * @param in Answer being read.
 * @return The schema.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] GameSchema get_game_schema(ByteReader& in);
/**
 * @brief Appends an animation clip file.
 * @param out Request being built.
 * @param clip Clip to append.
 */
void put_animation_clip(ByteWriter& out, const AnimationClipAsset& clip);
/**
 * @brief Reads an animation clip file.
 * @param in Answer being read.
 * @return The clip.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] AnimationClipAsset get_animation_clip(ByteReader& in);
/**
 * @brief Appends an audio resource file.
 * @param out Request being built.
 * @param asset Resource to append.
 */
void put_audio_resource(ByteWriter& out, const AudioResourceAsset& asset);
/**
 * @brief Reads an audio resource file.
 * @param in Answer being read.
 * @return The resource.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] AudioResourceAsset get_audio_resource(ByteReader& in);
/**
 * @brief Appends a particle effect file.
 * @param out Request being built.
 * @param effect Effect to append.
 */
void put_particle_effect(ByteWriter& out, const ParticleEffectAsset& effect);
/**
 * @brief Reads a particle effect file.
 * @param in Answer being read.
 * @return The effect.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] ParticleEffectAsset get_particle_effect(ByteReader& in);
/**
 * @brief Appends project settings.
 * @param out Request being built.
 * @param settings Settings to append.
 */
void put_project_settings(ByteWriter& out, const ProjectSettings& settings);
/**
 * @brief Reads project settings.
 * @param in Answer being read.
 * @return The settings.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] ProjectSettings get_project_settings(ByteReader& in);
/**
 * @brief Reads a list of strings.
 * @param in Answer being read.
 * @return The strings.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] std::vector<std::string> get_strings(ByteReader& in);
/**
 * @brief Turns an answer that is plain text into a string.
 * @param answer Answer bytes.
 * @return The text.
 */
[[nodiscard]] std::string answer_text(std::span<const std::uint8_t> answer);

} // namespace voxel
