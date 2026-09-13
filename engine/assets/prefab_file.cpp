#include <cstdint>
#include <cstring>
#include <fstream>
#include <stdexcept>
#include <string>
#include <system_error>
#include <unordered_map>
#include <utility>
#include <voxel/prefab_file.hpp>

namespace voxel {

namespace {

constexpr char magic[4] = {'V', 'F', 'A', 'B'};
constexpr std::uint32_t format_version = 1;

class Writer final {
  public:
    void u32(std::uint32_t value) {
        for (std::size_t i = 0; i < 4; ++i) {
            bytes_.push_back(
                static_cast<std::byte>((value >> (8 * i)) & 0xFFU));
        }
    }

    void i32(std::int32_t value) {
        u32(static_cast<std::uint32_t>(value));
    }

    void u8(std::uint8_t value) {
        bytes_.push_back(static_cast<std::byte>(value));
    }

    void f32(float value) {
        std::uint32_t bits{};
        std::memcpy(&bits, &value, 4);
        u32(bits);
    }

    void vec3(Vec3 value) {
        f32(value.x);
        f32(value.y);
        f32(value.z);
    }

    void color(Color value) {
        f32(value.r);
        f32(value.g);
        f32(value.b);
    }

    void raw(const char* data, std::size_t count) {
        for (std::size_t i = 0; i < count; ++i) {
            bytes_.push_back(static_cast<std::byte>(data[i]));
        }
    }

    [[nodiscard]] std::vector<std::byte> take() noexcept {
        return std::move(bytes_);
    }

  private:
    std::vector<std::byte> bytes_;
};

class Reader final {
  public:
    explicit Reader(std::span<const std::byte> bytes) noexcept
        : bytes_{bytes} {}

    [[nodiscard]] std::uint32_t u32() {
        require(4);
        std::uint32_t value{};
        std::memcpy(&value, bytes_.data() + offset_, 4);
        offset_ += 4;
        return value;
    }

    [[nodiscard]] std::int32_t i32() {
        return static_cast<std::int32_t>(u32());
    }

    [[nodiscard]] std::uint8_t u8() {
        require(1);
        const auto value = static_cast<std::uint8_t>(bytes_[offset_]);
        offset_ += 1;
        return value;
    }

    [[nodiscard]] float f32() {
        const std::uint32_t bits = u32();
        float value{};
        std::memcpy(&value, &bits, 4);
        return value;
    }

    [[nodiscard]] Vec3 vec3() {
        const float x = f32();
        const float y = f32();
        const float z = f32();
        return Vec3{x, y, z};
    }

    [[nodiscard]] Color color() {
        const float red = f32();
        const float green = f32();
        const float blue = f32();
        return Color{red, green, blue};
    }

    [[nodiscard]] std::string text(std::uint32_t length) {
        require(length);
        std::string value(length, '\0');
        if (length > 0) {
            std::memcpy(value.data(), bytes_.data() + offset_, length);
        }
        offset_ += length;
        return value;
    }

    void expect(const char* id) {
        require(4);
        if (std::memcmp(bytes_.data() + offset_, id, 4) != 0) {
            throw std::runtime_error{"file is not a voxel prefab"};
        }
        offset_ += 4;
    }

  private:
    void require(std::size_t count) const {
        if (bytes_.size() - offset_ < count) {
            throw std::runtime_error{"prefab file ended unexpectedly"};
        }
    }

    std::span<const std::byte> bytes_;
    std::size_t offset_{};
};

class StringTable final {
  public:
    [[nodiscard]] std::uint32_t intern(const std::string& value) {
        const auto known = indices_.find(value);
        if (known != indices_.end()) {
            return known->second;
        }
        const auto index = static_cast<std::uint32_t>(values_.size());
        values_.push_back(value);
        indices_.emplace(value, index);
        return index;
    }

    [[nodiscard]] const std::vector<std::string>& values() const noexcept {
        return values_;
    }

  private:
    std::vector<std::string> values_;
    std::unordered_map<std::string, std::uint32_t> indices_;
};

[[nodiscard]] const std::string& resolve(const std::vector<std::string>& table,
                                         std::uint32_t index) {
    if (index >= table.size()) {
        throw std::runtime_error{"prefab string index is out of range"};
    }
    return table[index];
}

} // namespace

std::vector<std::byte> write_prefab(const Prefab& prefab) {
    StringTable strings;
    const std::span<const PrefabNode> nodes = prefab.nodes();

    Writer records;
    for (const PrefabNode& node : nodes) {
        records.i32(node.parent);
        records.u32(strings.intern(node.name));
        records.u8(static_cast<std::uint8_t>(node.kind));
        records.vec3(node.transform.basis.x);
        records.vec3(node.transform.basis.y);
        records.vec3(node.transform.basis.z);
        records.vec3(node.transform.origin);
        records.u32(strings.intern(node.vox.file));
        records.u32(strings.intern(node.vox.object));
        records.u8(static_cast<std::uint8_t>(node.vox.body));
        records.i32(node.vox.anchor_below);
        records.u8(static_cast<std::uint8_t>(node.light.kind));
        records.color(node.light.color);
        records.f32(node.light.energy);
        records.f32(node.light.range);
        records.f32(node.light.spot_angle_degrees);
        records.f32(node.light.spot_angle_blend);
        records.f32(node.light.size);
        records.f32(node.light.angular_size);
        records.u8(node.light.shadow ? 1U : 0U);
        records.u8(static_cast<std::uint8_t>(node.camera.mode));
        records.u8(static_cast<std::uint8_t>(node.camera.keep_aspect));
        records.f32(node.camera.fov_degrees);
        records.f32(node.camera.size);
        records.f32(node.camera.z_near);
        records.f32(node.camera.z_far);
        records.f32(node.camera.h_offset);
        records.f32(node.camera.v_offset);
        records.u8(node.camera.current ? 1U : 0U);
        records.u32(strings.intern(node.instance));
    }

    Writer file;
    file.raw(magic, 4);
    file.u32(format_version);
    file.u32(static_cast<std::uint32_t>(nodes.size()));
    file.u32(static_cast<std::uint32_t>(strings.values().size()));
    for (const std::string& value : strings.values()) {
        file.u32(static_cast<std::uint32_t>(value.size()));
        file.raw(value.data(), value.size());
    }
    const std::vector<std::byte> body = records.take();
    std::vector<std::byte> bytes = file.take();
    bytes.insert(bytes.end(), body.begin(), body.end());
    return bytes;
}

Prefab read_prefab(std::span<const std::byte> bytes) {
    Reader reader{bytes};
    reader.expect(magic);
    const std::uint32_t version = reader.u32();
    if (version != format_version) {
        throw std::runtime_error{"prefab file version is not supported"};
    }
    const std::uint32_t node_count = reader.u32();
    const std::uint32_t string_count = reader.u32();

    std::vector<std::string> strings;
    strings.reserve(string_count);
    for (std::uint32_t index = 0; index < string_count; ++index) {
        const std::uint32_t length = reader.u32();
        strings.push_back(reader.text(length));
    }

    Prefab prefab;
    for (std::uint32_t index = 0; index < node_count; ++index) {
        PrefabNode node{};
        node.parent = reader.i32();
        node.name = resolve(strings, reader.u32());
        node.kind = static_cast<PrefabNodeKind>(reader.u8());
        node.transform.basis.x = reader.vec3();
        node.transform.basis.y = reader.vec3();
        node.transform.basis.z = reader.vec3();
        node.transform.origin = reader.vec3();
        node.vox.file = resolve(strings, reader.u32());
        node.vox.object = resolve(strings, reader.u32());
        node.vox.body = static_cast<PrefabBodyKind>(reader.u8());
        node.vox.anchor_below = reader.i32();
        node.light.kind = static_cast<PrefabLightKind>(reader.u8());
        node.light.color = reader.color();
        node.light.energy = reader.f32();
        node.light.range = reader.f32();
        node.light.spot_angle_degrees = reader.f32();
        node.light.spot_angle_blend = reader.f32();
        node.light.size = reader.f32();
        node.light.angular_size = reader.f32();
        node.light.shadow = reader.u8() != 0;
        node.camera.mode = static_cast<ProjectionMode>(reader.u8());
        node.camera.keep_aspect = static_cast<KeepAspect>(reader.u8());
        node.camera.fov_degrees = reader.f32();
        node.camera.size = reader.f32();
        node.camera.z_near = reader.f32();
        node.camera.z_far = reader.f32();
        node.camera.h_offset = reader.f32();
        node.camera.v_offset = reader.f32();
        node.camera.current = reader.u8() != 0;
        node.instance = resolve(strings, reader.u32());
        static_cast<void>(prefab.add_node(std::move(node)));
    }
    return prefab;
}

void save_prefab(const Prefab& prefab, const std::filesystem::path& path) {
    const std::vector<std::byte> bytes = write_prefab(prefab);
    const std::filesystem::path parent = path.parent_path();
    if (!parent.empty()) {
        std::error_code failed;
        std::filesystem::create_directories(parent, failed);
        if (failed) {
            throw std::runtime_error{"could not create prefab directory " +
                                     parent.string()};
        }
    }
    std::ofstream file{path, std::ios::binary | std::ios::trunc};
    if (!file) {
        throw std::runtime_error{"could not open prefab file " + path.string()};
    }
    if (!bytes.empty()) {
        file.write(reinterpret_cast<const char*>(bytes.data()),
                   static_cast<std::streamsize>(bytes.size()));
    }
    if (!file) {
        throw std::runtime_error{"could not write prefab file " +
                                 path.string()};
    }
}

Prefab load_prefab(const std::filesystem::path& path) {
    std::ifstream file{path, std::ios::binary};
    if (!file) {
        throw std::runtime_error{"could not open prefab file " + path.string()};
    }
    file.seekg(0, std::ios::end);
    const std::streamoff size = file.tellg();
    if (size < 0) {
        throw std::runtime_error{"could not size prefab file " + path.string()};
    }
    std::vector<std::byte> bytes(static_cast<std::size_t>(size));
    file.seekg(0, std::ios::beg);
    if (!bytes.empty()) {
        file.read(reinterpret_cast<char*>(bytes.data()),
                  static_cast<std::streamsize>(bytes.size()));
    }
    if (!file) {
        throw std::runtime_error{"could not read prefab file " + path.string()};
    }
    return read_prefab(bytes);
}

} // namespace voxel
