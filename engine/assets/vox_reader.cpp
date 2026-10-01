#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>
#include <fstream>
#include <stdexcept>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <voxel/vox_model.hpp>

namespace voxel {

namespace {

/**
 * Vox file format version 150.
 */
constexpr std::uint32_t supported_version_150 = 150;
/**
 * Vox file format version 200.
 */
constexpr std::uint32_t supported_version_200 = 200;
/**
 * Packed vox rotation byte that encodes the identity rotation.
 */
constexpr std::uint8_t identity_rotation_byte = 4;

/**
 * @brief Converts an 8-bit sRGB channel to a linear value.
 * @param channel Channel in 0..255.
 * @return The linear value in 0..1.
 */
[[nodiscard]] float srgb_to_linear(std::uint8_t channel) noexcept {
    const float value = static_cast<float>(channel) / 255.0F;
    if (value <= 0.04045F) {
        return value / 12.92F;
    }
    return std::pow((value + 0.055F) / 1.055F, 2.4F);
}

/**
 * Ordered key and value string pairs, as stored in vox chunks.
 */
using Dict = std::vector<std::pair<std::string, std::string>>;

/**
 * @brief Finds a value in a vox dictionary.
 * @param dict Dictionary to search.
 * @param key Key to find.
 * @return The value, or nullptr when the key is absent.
 */
[[nodiscard]] const std::string* lookup(const Dict& dict,
                                        std::string_view key) noexcept {
    for (const auto& entry : dict) {
        if (entry.first == key) {
            return &entry.second;
        }
    }
    return nullptr;
}

/**
 * A bounds-checked little-endian reader over a byte span.
 */
class ByteReader final {
  public:
    /**
     * @brief Creates a reader at the start of the bytes.
     * @param bytes Data to read; must outlive the reader.
     */
    explicit ByteReader(std::span<const std::byte> bytes) noexcept
        : bytes_{bytes} {}

    /**
     * @brief Returns the number of unread bytes.
     */
    [[nodiscard]] std::size_t remaining() const noexcept {
        return bytes_.size() - offset_;
    }

    /**
     * @brief Reads one byte.
     * @throws std::runtime_error When the data ends.
     */
    [[nodiscard]] std::uint8_t u8() {
        require(1);
        const auto value = static_cast<std::uint8_t>(bytes_[offset_]);
        offset_ += 1;
        return value;
    }

    /**
     * @brief Reads a little-endian 32-bit unsigned integer.
     * @throws std::runtime_error When the data ends.
     */
    [[nodiscard]] std::uint32_t u32() {
        require(4);
        std::uint32_t value{};
        std::memcpy(&value, bytes_.data() + offset_, 4);
        offset_ += 4;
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
     * @brief Reads a length-prefixed string.
     * @throws std::runtime_error When the data ends.
     */
    [[nodiscard]] std::string text() {
        const std::uint32_t length = u32();
        require(length);
        std::string value(length, '\0');
        if (length > 0) {
            std::memcpy(value.data(), bytes_.data() + offset_, length);
        }
        offset_ += length;
        return value;
    }

    /**
     * @brief Reads a count-prefixed dictionary of strings.
     * @throws std::runtime_error When the data ends.
     */
    [[nodiscard]] Dict dict() {
        const std::uint32_t count = u32();
        Dict result;
        result.reserve(count);
        for (std::uint32_t i = 0; i < count; ++i) {
            std::string key = text();
            std::string value = text();
            result.emplace_back(std::move(key), std::move(value));
        }
        return result;
    }

    /**
     * @brief Consumes a block of bytes and returns a view of it.
     * @param count Number of bytes.
     * @return The view into the underlying data.
     * @throws std::runtime_error When fewer bytes remain.
     */
    [[nodiscard]] std::span<const std::byte> take(std::size_t count) {
        require(count);
        const std::span<const std::byte> value = bytes_.subspan(offset_, count);
        offset_ += count;
        return value;
    }

    /**
     * @brief Consumes bytes without reading them.
     * @param count Number of bytes.
     * @throws std::runtime_error When fewer bytes remain.
     */
    void skip(std::size_t count) {
        require(count);
        offset_ += count;
    }

  private:
    /**
     * @brief Checks that enough bytes remain.
     * @param count Bytes needed.
     * @throws std::runtime_error When fewer bytes remain.
     */
    void require(std::size_t count) const {
        if (remaining() < count) {
            throw std::runtime_error{"vox file ended in the middle of a chunk"};
        }
    }

    std::span<const std::byte> bytes_;
    std::size_t offset_{};
};

/**
 * @brief Decodes a packed vox rotation byte into a signed permutation basis.
 * @param packed Rotation byte: two column indices and three sign bits.
 * @return The rotation basis.
 * @throws std::runtime_error When the indices do not form a valid rotation.
 */
[[nodiscard]] Basis rotation_from_byte(std::uint8_t packed) {
    const auto first = static_cast<std::size_t>(packed & 0x3U);
    const auto second = static_cast<std::size_t>((packed >> 2U) & 0x3U);
    if (first > 2 || second > 2 || first == second) {
        throw std::runtime_error{"vox rotation byte is not a valid rotation"};
    }
    const std::size_t third = 3 - first - second;
    const std::array<std::size_t, 3> columns{first, second, third};
    const std::array<float, 3> signs{(packed & 0x10U) != 0 ? -1.0F : 1.0F,
                                     (packed & 0x20U) != 0 ? -1.0F : 1.0F,
                                     (packed & 0x40U) != 0 ? -1.0F : 1.0F};

    std::array<std::array<float, 3>, 3> rows{};
    for (std::size_t row = 0; row < 3; ++row) {
        rows[row][columns[row]] = signs[row];
    }
    return Basis{Vec3{rows[0][0], rows[1][0], rows[2][0]},
                 Vec3{rows[0][1], rows[1][1], rows[2][1]},
                 Vec3{rows[0][2], rows[1][2], rows[2][2]}};
}

/**
 * @brief Returns the basis that maps vox axes (Z up) to engine axes (Y up).
 * @return The change of basis.
 */
[[nodiscard]] Basis vox_to_engine_basis() noexcept {
    return Basis{Vec3{1.0F, 0.0F, 0.0F}, Vec3{0.0F, 0.0F, -1.0F},
                 Vec3{0.0F, 1.0F, 0.0F}};
}

/**
 * @brief Parses a vox translation of three space-separated integers.
 * @param value Attribute text.
 * @return The translation.
 * @throws std::runtime_error When fewer than three integers are present.
 */
[[nodiscard]] Vec3 parse_translation(const std::string& value) {
    Vec3 result{};
    std::array<float, 3> parsed{};
    std::size_t index = 0;
    std::size_t cursor = 0;
    while (index < 3 && cursor <= value.size()) {
        const std::size_t next = value.find(' ', cursor);
        const std::size_t end = next == std::string::npos ? value.size() : next;
        if (end > cursor) {
            parsed[index] = static_cast<float>(
                std::stol(value.substr(cursor, end - cursor)));
            ++index;
        }
        if (next == std::string::npos) {
            break;
        }
        cursor = next + 1;
    }
    if (index != 3) {
        throw std::runtime_error{"vox translation is not three integers"};
    }
    result = Vec3{parsed[0], parsed[1], parsed[2]};
    return result;
}

/**
 * A model as stored in the file, in vox axes and cell order.
 */
struct RawModel {
    GridDims vox_dims{};
    std::vector<MaterialId> vox_cells;
};

/**
 * A vox transform node: name, child node, rotation and translation of the first
 * frame.
 */
struct TransformRecord {
    std::string name;
    std::int32_t child{-1};
    Basis rotation{};
    Vec3 translation{};
};

/**
 * A vox group node and its child transform nodes.
 */
struct GroupRecord {
    std::vector<std::int32_t> children;
};

/**
 * A vox shape node and the models it references.
 */
struct ShapeRecord {
    std::vector<std::int32_t> models;
};

/**
 * The vox scene graph nodes keyed by node id, with the transform order and the
 * set of referenced nodes.
 */
struct SceneGraph {
    std::unordered_map<std::int32_t, TransformRecord> transforms;
    std::unordered_map<std::int32_t, GroupRecord> groups;
    std::unordered_map<std::int32_t, ShapeRecord> shapes;
    std::vector<std::int32_t> transform_order;
    std::unordered_set<std::int32_t> referenced;
};

/**
 * @brief Reads an nTRN chunk into the graph, using the first frame only.
 * @param reader Chunk content.
 * @param graph Graph to add the transform to.
 * @throws std::runtime_error On a transform without frames or an invalid
 * rotation or translation.
 */
void read_transform(ByteReader& reader, SceneGraph& graph) {
    const std::int32_t id = reader.i32();
    const Dict attributes = reader.dict();
    TransformRecord record{};
    if (const std::string* name = lookup(attributes, "_name")) {
        record.name = *name;
    }
    record.child = reader.i32();
    static_cast<void>(reader.i32());
    static_cast<void>(reader.i32());
    const std::int32_t frames = reader.i32();
    if (frames <= 0) {
        throw std::runtime_error{"vox transform node has no frames"};
    }
    for (std::int32_t frame = 0; frame < frames; ++frame) {
        const Dict frame_attributes = reader.dict();
        if (frame != 0) {
            continue;
        }
        const std::string* rotation = lookup(frame_attributes, "_r");
        record.rotation = rotation != nullptr
                              ? rotation_from_byte(static_cast<std::uint8_t>(
                                    std::stoul(*rotation)))
                              : rotation_from_byte(identity_rotation_byte);
        if (const std::string* translation = lookup(frame_attributes, "_t")) {
            record.translation = parse_translation(*translation);
        }
    }
    graph.referenced.insert(record.child);
    graph.transform_order.push_back(id);
    graph.transforms.emplace(id, std::move(record));
}

/**
 * @brief Reads an nGRP chunk into the graph.
 * @param reader Chunk content.
 * @param graph Graph to add the group to.
 * @throws std::runtime_error On a negative child count.
 */
void read_group(ByteReader& reader, SceneGraph& graph) {
    const std::int32_t id = reader.i32();
    static_cast<void>(reader.dict());
    const std::int32_t count = reader.i32();
    if (count < 0) {
        throw std::runtime_error{"vox group node has a negative child count"};
    }
    GroupRecord record{};
    record.children.reserve(static_cast<std::size_t>(count));
    for (std::int32_t child = 0; child < count; ++child) {
        const std::int32_t child_id = reader.i32();
        record.children.push_back(child_id);
        graph.referenced.insert(child_id);
    }
    graph.groups.emplace(id, std::move(record));
}

/**
 * @brief Reads an nSHP chunk into the graph.
 * @param reader Chunk content.
 * @param graph Graph to add the shape to.
 * @throws std::runtime_error When the shape has no models.
 */
void read_shape(ByteReader& reader, SceneGraph& graph) {
    const std::int32_t id = reader.i32();
    static_cast<void>(reader.dict());
    const std::int32_t count = reader.i32();
    if (count <= 0) {
        throw std::runtime_error{"vox shape node has no models"};
    }
    ShapeRecord record{};
    record.models.reserve(static_cast<std::size_t>(count));
    for (std::int32_t model = 0; model < count; ++model) {
        record.models.push_back(reader.i32());
        static_cast<void>(reader.dict());
    }
    graph.shapes.emplace(id, std::move(record));
}

/**
 * @brief Applies a MATL chunk to a palette entry; metal, glass and emissive
 * types are recognised.
 * @param palette Palette to modify.
 * @param id Palette index; out of range ids are ignored.
 * @param properties Material dictionary.
 */
void apply_material(std::array<Material, VoxelGrid::palette_size>& palette,
                    std::int32_t id, const Dict& properties) {
    if (id < 0 || static_cast<std::size_t>(id) >= palette.size()) {
        return;
    }
    const std::string* type = lookup(properties, "_type");
    if (type == nullptr) {
        return;
    }
    Material& material = palette[static_cast<std::size_t>(id)];
    if (*type == "_metal") {
        material.metallic = 1.0F;
        if (const std::string* rough = lookup(properties, "_rough")) {
            material.roughness = std::clamp(std::stof(*rough), 0.0F, 1.0F);
        }
        return;
    }
    if (*type == "_glass") {
        material.metallic = 0.0F;
        material.transmission = 0.75F;
        if (const std::string* rough = lookup(properties, "_rough")) {
            material.roughness = std::clamp(std::stof(*rough), 0.0F, 1.0F);
        }
        if (const std::string* transparent = lookup(properties, "_trans")) {
            material.transmission =
                1.0F - std::clamp(std::stof(*transparent), 0.0F, 1.0F);
        }
        return;
    }
    if (*type == "_emit") {
        const std::string* flux = lookup(properties, "_flux");
        material.emissive =
            flux != nullptr ? std::max(std::stof(*flux), 0.0F) : 1.0F;
    }
}

/**
 * The name and mirroring requested for an engine object.
 */
struct ObjectRequest {
    std::string name;
    bool mirrored{};
};

/**
 * @brief Converts a raw model into an engine object, swapping vox Y and Z and
 * optionally mirroring X.
 * @param request Name and mirroring of the object.
 * @param model Raw model to convert.
 * @return The object.
 */
[[nodiscard]] VoxObject to_engine_object(const ObjectRequest& request,
                                         const RawModel& model) {
    const GridDims vox = model.vox_dims;
    VoxObject object{};
    object.name = request.name;
    object.dims = GridDims{vox.x, vox.z, vox.y};
    object.cells.assign(model.vox_cells.size(), MaterialId{0});
    for (std::uint32_t z = 0; z < vox.z; ++z) {
        for (std::uint32_t y = 0; y < vox.y; ++y) {
            for (std::uint32_t x = 0; x < vox.x; ++x) {
                const std::size_t source =
                    x + static_cast<std::size_t>(vox.x) *
                            (y + static_cast<std::size_t>(vox.y) * z);
                const std::uint32_t target_x =
                    request.mirrored ? vox.x - 1 - x : x;
                const std::uint32_t target_y = z;
                const std::uint32_t target_z = vox.y - 1 - y;
                const std::size_t target =
                    target_x +
                    static_cast<std::size_t>(object.dims.x) *
                        (target_y +
                         static_cast<std::size_t>(object.dims.y) * target_z);
                object.cells[target] = model.vox_cells[source];
            }
        }
    }
    return object;
}

/**
 * @brief Converts a vox pose into an engine transform in meters.
 * @param rotation Vox rotation.
 * @param translation Vox translation in voxels.
 * @param vox_dims Dimensions of the placed model, or nullptr for a group; a
 * model's origin is shifted from its centre pivot to its corner.
 * @return The engine transform.
 */
[[nodiscard]] Transform placement_transform(const Basis& rotation,
                                            Vec3 translation,
                                            const GridDims* vox_dims) {
    const Basis change = vox_to_engine_basis();
    const Basis inverse_change = transposed(change);
    Transform result{};
    result.basis = change * rotation * inverse_change;
    const float size = VoxelGrid::voxel_size_meters;
    if (vox_dims == nullptr) {
        result.origin = (change * translation) * size;
        return result;
    }
    const std::uint32_t half_x = vox_dims->x / 2;
    const std::uint32_t half_y = vox_dims->y / 2;
    const std::uint32_t half_z = vox_dims->z / 2;
    const Vec3 pivot{static_cast<float>(half_x), static_cast<float>(half_y),
                     static_cast<float>(half_z)};
    const Vec3 anchor =
        Vec3{0.0F, 0.0F, static_cast<float>(vox_dims->y)} + change * pivot;
    result.origin = ((change * translation) - (result.basis * anchor)) * size;
    return result;
}

/**
 * A graph node to visit with its parent placement index and nesting depth.
 */
struct WalkTarget {
    std::int32_t node{-1};
    std::int32_t parent{-1};
    std::size_t depth{};
};

/**
 * An accumulated vox rotation and translation.
 */
struct WalkPose {
    Basis rotation{};
    Vec3 translation{};
};

/**
 * Walks the vox scene graph and emits objects and placements in depth-first
 * order.
 */
class GraphWalker final {
  public:
    /**
     * @brief Creates a walker that appends to the given outputs.
     * @param graph Graph to walk.
     * @param models Raw models referenced by shapes.
     * @param objects Receives the engine objects.
     * @param placements Receives the placements.
     */
    GraphWalker(const SceneGraph& graph, const std::vector<RawModel>& models,
                std::vector<VoxObject>& objects,
                std::vector<VoxPlacement>& placements) noexcept
        : graph_{graph}, models_{models}, objects_{objects},
          placements_{placements} {}

    /**
     * @brief Visits a transform node, emitting a placement for a shape or group
     * and recursing into group children.
     * @param target Node, parent placement and depth.
     * @param pose Accumulated pose of the parent.
     * @throws std::runtime_error When nesting exceeds the depth limit or a
     * shape references a missing model.
     */
    void walk(const WalkTarget& target, const WalkPose& pose) {
        if (target.depth > max_depth) {
            throw std::runtime_error{"vox scene graph is nested too deeply"};
        }
        const auto transform = graph_.transforms.find(target.node);
        if (transform == graph_.transforms.end()) {
            return;
        }
        const TransformRecord& record = transform->second;
        const WalkPose world{pose.rotation * record.rotation,
                             pose.translation +
                                 (pose.rotation * record.translation)};

        const auto shape = graph_.shapes.find(record.child);
        if (shape != graph_.shapes.end()) {
            emit_shape(record, shape->second, target.parent, world);
            return;
        }

        const auto group = graph_.groups.find(record.child);
        if (group == graph_.groups.end()) {
            return;
        }
        VoxPlacement placement{};
        placement.name = record.name;
        placement.parent = target.parent;
        placement.object = -1;
        placement.transform =
            placement_transform(world.rotation, world.translation, nullptr);
        const auto index = static_cast<std::int32_t>(placements_.size());
        placements_.push_back(std::move(placement));
        for (const std::int32_t child : group->second.children) {
            walk(WalkTarget{child, index, target.depth + 1}, world);
        }
    }

  private:
    /**
     * Deepest nesting the walker accepts.
     */
    static constexpr std::size_t max_depth = 256;

    /**
     * @brief Emits a placement for a shape node, mirroring the object when the
     * pose has a negative determinant.
     * @param record Transform node holding the shape.
     * @param shape Shape node.
     * @param parent Index of the parent placement.
     * @param pose World pose of the transform.
     * @throws std::runtime_error When the first model index is out of range.
     */
    void emit_shape(const TransformRecord& record, const ShapeRecord& shape,
                    std::int32_t parent, const WalkPose& pose) {
        const std::int32_t model = shape.models.front();
        if (model < 0 || static_cast<std::size_t>(model) >= models_.size()) {
            throw std::runtime_error{
                "vox shape node references a missing model"};
        }
        const RawModel& raw = models_[static_cast<std::size_t>(model)];
        Transform world =
            placement_transform(pose.rotation, pose.translation, &raw.vox_dims);
        const bool mirrored = determinant(world.basis) < 0.0F;
        if (mirrored) {
            const float span = static_cast<float>(raw.vox_dims.x) *
                               VoxelGrid::voxel_size_meters;
            world.origin = world.origin + (world.basis.x * span);
            world.basis.x = -world.basis.x;
        }
        VoxPlacement placement{};
        placement.name = record.name;
        placement.parent = parent;
        placement.object =
            object_for(model, ObjectRequest{record.name, mirrored}, raw);
        placement.transform = world;
        placements_.push_back(std::move(placement));
    }

    /**
     * @brief Returns the object for a model and mirroring, creating it on first
     * use.
     * @param model Model index.
     * @param request Name and mirroring of the object.
     * @param raw Raw model to convert.
     * @return Index into the objects.
     */
    [[nodiscard]] std::int32_t object_for(std::int32_t model,
                                          const ObjectRequest& request,
                                          const RawModel& raw) {
        const std::int32_t key = model * 2 + (request.mirrored ? 1 : 0);
        const auto known = objects_by_model_.find(key);
        if (known != objects_by_model_.end() &&
            objects_[static_cast<std::size_t>(known->second)].name ==
                request.name) {
            return known->second;
        }
        const auto index = static_cast<std::int32_t>(objects_.size());
        objects_.push_back(to_engine_object(request, raw));
        objects_by_model_.emplace(key, index);
        return index;
    }

    const SceneGraph& graph_;
    const std::vector<RawModel>& models_;
    std::vector<VoxObject>& objects_;
    std::vector<VoxPlacement>& placements_;
    std::unordered_map<std::int32_t, std::int32_t> objects_by_model_;
};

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
    ByteReader reader{bytes};
    const std::span<const std::byte> magic = reader.take(4);
    if (std::memcmp(magic.data(), "VOX ", 4) != 0) {
        throw std::runtime_error{"file is not a MagicaVoxel vox file"};
    }
    const std::uint32_t version = reader.u32();
    if (version != supported_version_150 && version != supported_version_200) {
        throw std::runtime_error{"vox file version is neither 150 nor 200"};
    }

    const std::span<const std::byte> main_id = reader.take(4);
    if (std::memcmp(main_id.data(), "MAIN", 4) != 0) {
        throw std::runtime_error{"vox file does not start with a MAIN chunk"};
    }
    reader.skip(reader.u32());
    const std::uint32_t children_bytes = reader.u32();
    ByteReader children{reader.take(children_bytes)};

    std::vector<RawModel> models;
    SceneGraph graph;
    std::array<Material, VoxelGrid::palette_size> palette{};
    for (std::size_t id = 0; id < palette.size(); ++id) {
        palette[id] = default_material(static_cast<MaterialId>(id));
    }
    std::vector<std::pair<std::int32_t, Dict>> materials;
    GridDims pending_dims{};
    bool has_pending_dims = false;

    while (children.remaining() >= 12) {
        const std::span<const std::byte> chunk = children.take(4);
        const std::uint32_t content_bytes = children.u32();
        const std::uint32_t nested_bytes = children.u32();
        ByteReader content{children.take(content_bytes)};
        children.skip(nested_bytes);

        if (std::memcmp(chunk.data(), "SIZE", 4) == 0) {
            const std::uint32_t x = content.u32();
            const std::uint32_t y = content.u32();
            const std::uint32_t z = content.u32();
            const bool valid =
                x > 0 && y > 0 && z > 0 && x <= VoxelGrid::max_dim &&
                y <= VoxelGrid::max_dim && z <= VoxelGrid::max_dim;
            if (!valid) {
                throw std::invalid_argument{"vox model dimensions must be "
                                            "within [1, 256] on every axis"};
            }
            pending_dims = GridDims{x, y, z};
            has_pending_dims = true;
            continue;
        }
        if (std::memcmp(chunk.data(), "XYZI", 4) == 0) {
            if (!has_pending_dims) {
                throw std::runtime_error{"vox XYZI chunk has no SIZE chunk"};
            }
            RawModel model{};
            model.vox_dims = pending_dims;
            model.vox_cells.assign(static_cast<std::size_t>(pending_dims.x) *
                                       pending_dims.y * pending_dims.z,
                                   MaterialId{0});
            const std::uint32_t count = content.u32();
            for (std::uint32_t voxel = 0; voxel < count; ++voxel) {
                const std::uint32_t x = content.u8();
                const std::uint32_t y = content.u8();
                const std::uint32_t z = content.u8();
                const auto material = static_cast<MaterialId>(content.u8());
                if (x >= pending_dims.x || y >= pending_dims.y ||
                    z >= pending_dims.z) {
                    throw std::runtime_error{
                        "vox voxel lies outside the model dimensions"};
                }
                const std::size_t index =
                    x + static_cast<std::size_t>(pending_dims.x) *
                            (y + static_cast<std::size_t>(pending_dims.y) * z);
                model.vox_cells[index] = material;
            }
            models.push_back(std::move(model));
            has_pending_dims = false;
            continue;
        }
        if (std::memcmp(chunk.data(), "TDCZ", 4) == 0) {
            throw std::runtime_error{
                "vox file stores voxels in a compressed TDCZ chunk instead of "
                "XYZI, which is not MagicaVoxel format"};
        }
        if (std::memcmp(chunk.data(), "RGBA", 4) == 0) {
            for (std::size_t entry = 0;
                 entry + 1 < palette.size() && content.remaining() >= 4;
                 ++entry) {
                const std::uint8_t red = content.u8();
                const std::uint8_t green = content.u8();
                const std::uint8_t blue = content.u8();
                static_cast<void>(content.u8());
                palette[entry + 1].color =
                    Color{srgb_to_linear(red), srgb_to_linear(green),
                          srgb_to_linear(blue)};
            }
            continue;
        }
        if (std::memcmp(chunk.data(), "MATL", 4) == 0) {
            const std::int32_t id = content.i32();
            materials.emplace_back(id, content.dict());
            continue;
        }
        if (std::memcmp(chunk.data(), "nTRN", 4) == 0) {
            read_transform(content, graph);
            continue;
        }
        if (std::memcmp(chunk.data(), "nGRP", 4) == 0) {
            read_group(content, graph);
            continue;
        }
        if (std::memcmp(chunk.data(), "nSHP", 4) == 0) {
            read_shape(content, graph);
            continue;
        }
    }

    for (const auto& entry : materials) {
        apply_material(palette, entry.first, entry.second);
    }

    VoxModel model;
    model.palette_ = palette;

    std::int32_t root = -1;
    for (const std::int32_t id : graph.transform_order) {
        if (!graph.referenced.contains(id)) {
            root = id;
            break;
        }
    }
    if (root >= 0) {
        GraphWalker walker{graph, models, model.objects_, model.placements_};
        walker.walk(WalkTarget{root, -1, 0}, WalkPose{});
    }

    if (model.objects_.empty()) {
        for (const RawModel& raw : models) {
            VoxPlacement placement{};
            placement.object = static_cast<std::int32_t>(model.objects_.size());
            placement.transform =
                placement_transform(Basis{}, Vec3{}, &raw.vox_dims);
            model.objects_.push_back(
                to_engine_object(ObjectRequest{std::string{}, false}, raw));
            model.placements_.push_back(std::move(placement));
        }
    }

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
