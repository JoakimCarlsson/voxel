#include "assets/vox_bridge.hpp"

#include <algorithm>
#include <array>
#include <cstring>
#include <fstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <voxel/vox_model.hpp>

namespace voxel {

namespace {

/**
 * Palette fields a material patch from the parser sets, as mask bits.
 */
constexpr std::uint32_t patch_metallic = 1U << 0U;
constexpr std::uint32_t patch_roughness = 1U << 1U;
constexpr std::uint32_t patch_transmission = 1U << 2U;
constexpr std::uint32_t patch_emissive = 1U << 3U;

/**
 * Bytes of parser output reserved before the first attempt, beyond the size of
 * the input.
 */
constexpr std::size_t initial_output_slack = 4096;

/**
 * Bytes reserved for an error description from the parser.
 */
constexpr std::size_t message_capacity = 256;

/**
 * A bounds-checked little-endian reader over the parser's encoded output.
 */
class BlobReader final {
  public:
    /**
     * @brief Creates a reader at the start of the bytes.
     * @param bytes Encoded model; must outlive the reader.
     */
    explicit BlobReader(const std::vector<std::uint8_t>& bytes) noexcept
        : bytes_{bytes} {}

    /**
     * @brief Reads a little-endian 32-bit unsigned integer.
     * @throws std::runtime_error When the data ends.
     */
    [[nodiscard]] std::uint32_t u32() {
        std::uint32_t value{};
        std::memcpy(&value, take(sizeof(value)), sizeof(value));
        return value;
    }

    /**
     * @brief Reads a little-endian 32-bit signed integer.
     * @throws std::runtime_error When the data ends.
     */
    [[nodiscard]] std::int32_t i32() {
        return static_cast<std::int32_t>(u32());
    }

    /**
     * @brief Reads a little-endian 32-bit float.
     * @throws std::runtime_error When the data ends.
     */
    [[nodiscard]] float f32() {
        float value{};
        std::memcpy(&value, take(sizeof(value)), sizeof(value));
        return value;
    }

    /**
     * @brief Reads three floats as a vector.
     * @throws std::runtime_error When the data ends.
     */
    [[nodiscard]] Vec3 vec3() {
        const float x = f32();
        const float y = f32();
        const float z = f32();
        return Vec3{x, y, z};
    }

    /**
     * @brief Reads a length-prefixed string.
     * @throws std::runtime_error When the data ends.
     */
    [[nodiscard]] std::string text() {
        const std::size_t length = u32();
        const std::uint8_t* data = take(length);
        return std::string{reinterpret_cast<const char*>(data), length};
    }

    /**
     * @brief Reads cell material ids.
     * @param count Number of cells.
     * @throws std::runtime_error When the data ends.
     */
    [[nodiscard]] std::vector<MaterialId> cells(std::size_t count) {
        const std::uint8_t* data = take(count);
        return std::vector<MaterialId>(data, data + count);
    }

  private:
    /**
     * @brief Consumes bytes and returns a pointer to them.
     * @param count Number of bytes.
     * @throws std::runtime_error When fewer bytes remain.
     */
    [[nodiscard]] const std::uint8_t* take(std::size_t count) {
        if (bytes_.size() - offset_ < count) {
            throw std::runtime_error{"vox parser returned truncated data"};
        }
        const std::uint8_t* data = bytes_.data() + offset_;
        offset_ += count;
        return data;
    }

    const std::vector<std::uint8_t>& bytes_;
    std::size_t offset_{};
};

/**
 * @brief Throws the exception class that a parser status stands for.
 * @param status Failure status from the parser.
 * @param message Description written by the parser.
 * @throws std::invalid_argument, std::out_of_range or std::runtime_error.
 */
[[noreturn]] void throw_status(std::int32_t status,
                               const std::string& message) {
    if (status == voxel_vox_invalid_argument) {
        throw std::invalid_argument{message};
    }
    if (status == voxel_vox_out_of_range) {
        throw std::out_of_range{message};
    }
    throw std::runtime_error{message};
}

/**
 * @brief Runs the parser, retrying once with a buffer of the size it asked for.
 * @param bytes The whole vox file.
 * @return The encoded model.
 * @throws std::invalid_argument, std::out_of_range or std::runtime_error When
 * the parser rejects the file.
 */
[[nodiscard]] std::vector<std::uint8_t>
parse_vox(std::span<const std::byte> bytes) {
    std::vector<std::uint8_t> encoded(bytes.size() + initial_output_slack);
    std::string message(message_capacity, '\0');
    VoxelVoxBuffer output{encoded.data(), encoded.size(), 0};
    VoxelVoxBuffer error{reinterpret_cast<std::uint8_t*>(message.data()),
                         message.size(), 0};
    const auto* input = reinterpret_cast<const std::uint8_t*>(bytes.data());
    std::int32_t status = voxel_vox_parse(input, bytes.size(), &output, &error);
    if (status == voxel_vox_buffer_too_small) {
        encoded.assign(output.length, 0);
        output = VoxelVoxBuffer{encoded.data(), encoded.size(), 0};
        status = voxel_vox_parse(input, bytes.size(), &output, &error);
    }
    if (status == voxel_vox_ok) {
        encoded.resize(output.length);
        return encoded;
    }
    message.resize(std::min(error.length, message.size()));
    throw_status(status, message);
}

/**
 * @brief Applies the parser's colours and material patches to a palette.
 * @param reader Encoded model, positioned at the palette.
 * @param palette Palette holding the band defaults.
 * @throws std::runtime_error When the data ends or a patch is out of range.
 */
void read_palette(BlobReader& reader,
                  std::array<Material, VoxelGrid::palette_size>& palette) {
    const std::uint32_t colors = reader.u32();
    if (colors + 1U > palette.size()) {
        throw std::runtime_error{"vox parser returned too many colours"};
    }
    for (std::uint32_t entry = 0; entry < colors; ++entry) {
        const float red = reader.f32();
        const float green = reader.f32();
        const float blue = reader.f32();
        palette[entry + 1].color = Color{red, green, blue};
    }
    const std::uint32_t patches = reader.u32();
    for (std::uint32_t patch = 0; patch < patches; ++patch) {
        const std::uint32_t index = reader.u32();
        const std::uint32_t mask = reader.u32();
        const float metallic = reader.f32();
        const float roughness = reader.f32();
        const float transmission = reader.f32();
        const float emissive = reader.f32();
        if (index >= palette.size()) {
            throw std::runtime_error{"vox parser returned a bad palette index"};
        }
        Material& material = palette[index];
        if ((mask & patch_metallic) != 0) {
            material.metallic = metallic;
        }
        if ((mask & patch_roughness) != 0) {
            material.roughness = roughness;
        }
        if ((mask & patch_transmission) != 0) {
            material.transmission = transmission;
        }
        if ((mask & patch_emissive) != 0) {
            material.emissive = emissive;
        }
    }
}

/**
 * @brief Reads the objects of the encoded model.
 * @param reader Encoded model, positioned at the objects.
 * @return The objects in order.
 * @throws std::runtime_error When the data ends.
 */
[[nodiscard]] std::vector<VoxObject> read_objects(BlobReader& reader) {
    const std::uint32_t count = reader.u32();
    std::vector<VoxObject> objects;
    for (std::uint32_t index = 0; index < count; ++index) {
        VoxObject object{};
        object.name = reader.text();
        object.dims.x = reader.u32();
        object.dims.y = reader.u32();
        object.dims.z = reader.u32();
        object.cells = reader.cells(static_cast<std::size_t>(object.dims.x) *
                                    object.dims.y * object.dims.z);
        objects.push_back(std::move(object));
    }
    return objects;
}

/**
 * @brief Reads the placements of the encoded model.
 * @param reader Encoded model, positioned at the placements.
 * @return The placements in order.
 * @throws std::runtime_error When the data ends.
 */
[[nodiscard]] std::vector<VoxPlacement> read_placements(BlobReader& reader) {
    const std::uint32_t count = reader.u32();
    std::vector<VoxPlacement> placements;
    for (std::uint32_t index = 0; index < count; ++index) {
        VoxPlacement placement{};
        placement.name = reader.text();
        placement.transform.basis.x = reader.vec3();
        placement.transform.basis.y = reader.vec3();
        placement.transform.basis.z = reader.vec3();
        placement.transform.origin = reader.vec3();
        placement.parent = reader.i32();
        placement.object = reader.i32();
        placements.push_back(std::move(placement));
    }
    return placements;
}

} // namespace

const VoxObject* VoxModel::find_object(std::string_view name) const noexcept {
    for (const VoxObject& object : objects_) {
        if (object.name == name) {
            return &object;
        }
    }
    return nullptr;
}

VoxModel read_vox_model(std::span<const std::byte> bytes) {
    const std::vector<std::uint8_t> encoded = parse_vox(bytes);
    BlobReader reader{encoded};

    VoxModel model;
    for (std::size_t id = 0; id < model.palette_.size(); ++id) {
        model.palette_[id] = default_material(static_cast<MaterialId>(id));
    }
    read_palette(reader, model.palette_);
    model.objects_ = read_objects(reader);
    model.placements_ = read_placements(reader);
    return model;
}

VoxModel load_vox_model(const std::filesystem::path& path) {
    std::ifstream file{path, std::ios::binary};
    if (!file) {
        throw std::runtime_error{"could not open vox file " + path.string()};
    }
    std::vector<std::byte> bytes;
    file.seekg(0, std::ios::end);
    const std::streamoff size = file.tellg();
    if (size < 0) {
        throw std::runtime_error{"could not size vox file " + path.string()};
    }
    bytes.resize(static_cast<std::size_t>(size));
    file.seekg(0, std::ios::beg);
    if (!bytes.empty()) {
        file.read(reinterpret_cast<char*>(bytes.data()),
                  static_cast<std::streamsize>(bytes.size()));
    }
    if (!file) {
        throw std::runtime_error{"could not read vox file " + path.string()};
    }
    return read_vox_model(bytes);
}

} // namespace voxel
