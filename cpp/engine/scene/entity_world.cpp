#include "scene/entity_world.hpp"

#include "scene/entity_bridge.hpp"

#include <algorithm>
#include <array>
#include <bit>
#include <cstddef>
#include <stdexcept>
#include <utility>

namespace voxel {
namespace {

/** Bytes of the buffer that receives a failure message. */
constexpr std::size_t message_capacity = 128;
/** Bytes of the first buffer that receives a record or the group index. */
constexpr std::size_t initial_record_capacity = 512;
/** Exception class of a status: out_of_range. */
constexpr std::int32_t class_out_of_range = 1;
/** Exception class of a status: invalid_argument. */
constexpr std::int32_t class_invalid_argument = 2;
/** Result of voxel_entities_read_entity: the buffer was too small. */
constexpr std::int32_t read_too_small = 2;

static_assert(sizeof(Transform) == sizeof(VoxelEntityTransform));
static_assert(std::is_trivially_copyable_v<Transform>);
static_assert(sizeof(ResolvedTransform) == sizeof(VoxelEntityResolved));
static_assert(offsetof(ResolvedTransform, global) ==
              offsetof(VoxelEntityResolved, global));
static_assert(std::is_trivially_copyable_v<ResolvedTransform>);

/**
 * @brief Converts a handle to its boundary layout.
 * @param handle Handle to convert.
 * @return The converted handle.
 */
[[nodiscard]] VoxelEntityHandle to_c(EntityHandle handle) noexcept {
    return VoxelEntityHandle{handle.index, handle.generation};
}

/**
 * @brief Converts a handle from its boundary layout.
 * @param handle Handle to convert.
 * @return The converted handle.
 */
[[nodiscard]] EntityHandle from_c(VoxelEntityHandle handle) noexcept {
    return EntityHandle{handle.index, handle.generation};
}

/**
 * @brief Converts a transform to its boundary layout.
 * @param transform Transform to convert.
 * @return The converted transform.
 */
[[nodiscard]] VoxelEntityTransform to_c(const Transform& transform) noexcept {
    return std::bit_cast<VoxelEntityTransform>(transform);
}

/**
 * @brief Converts a transform from its boundary layout.
 * @param transform Transform to convert.
 * @return The converted transform.
 */
[[nodiscard]] Transform from_c(const VoxelEntityTransform& transform) noexcept {
    return std::bit_cast<Transform>(transform);
}

/** Reads the little-endian values of a record. */
class RecordReader final {
  public:
    /**
     * @brief Starts reading at the first byte.
     * @param bytes Record bytes; must outlive the reader.
     */
    explicit RecordReader(std::span<const std::uint8_t> bytes) noexcept
        : bytes_{bytes} {}

    /**
     * @brief Reads a 32-bit unsigned integer.
     * @throws std::runtime_error When the record is truncated.
     */
    [[nodiscard]] std::uint32_t u32() {
        const std::span<const std::uint8_t> raw = take(4);
        return static_cast<std::uint32_t>(raw[0]) |
               (static_cast<std::uint32_t>(raw[1]) << 8U) |
               (static_cast<std::uint32_t>(raw[2]) << 16U) |
               (static_cast<std::uint32_t>(raw[3]) << 24U);
    }
    /**
     * @brief Reads a 64-bit unsigned integer.
     * @throws std::runtime_error When the record is truncated.
     */
    [[nodiscard]] std::uint64_t u64() {
        const std::uint64_t low = u32();
        return low | (static_cast<std::uint64_t>(u32()) << 32U);
    }
    /**
     * @brief Reads a 32-bit float.
     * @throws std::runtime_error When the record is truncated.
     */
    [[nodiscard]] float f32() {
        return std::bit_cast<float>(u32());
    }
    /**
     * @brief Reads a boolean.
     * @throws std::runtime_error When the record is truncated.
     */
    [[nodiscard]] bool boolean() {
        return take(1)[0] != 0;
    }
    /**
     * @brief Reads an element count.
     * @throws std::runtime_error When the record is truncated.
     */
    [[nodiscard]] std::size_t count() {
        const std::size_t value = u32();
        if (value > bytes_.size() - position_) {
            throw std::runtime_error{"entity record is truncated"};
        }
        return value;
    }
    /**
     * @brief Reads a length-prefixed string.
     * @throws std::runtime_error When the record is truncated.
     */
    [[nodiscard]] std::string string() {
        const std::size_t length = count();
        const std::span<const std::uint8_t> raw = take(length);
        return std::string{reinterpret_cast<const char*>(raw.data()),
                           raw.size()};
    }
    /**
     * @brief Reads a handle.
     * @throws std::runtime_error When the record is truncated.
     */
    [[nodiscard]] EntityHandle handle() {
        const std::uint32_t index = u32();
        return EntityHandle{index, u32()};
    }
    /**
     * @brief Reads a transform.
     * @throws std::runtime_error When the record is truncated.
     */
    [[nodiscard]] Transform transform() {
        std::array<float, 12> values{};
        for (float& value : values) {
            value = f32();
        }
        return std::bit_cast<Transform>(values);
    }

  private:
    [[nodiscard]] std::span<const std::uint8_t> take(std::size_t count) {
        if (count > bytes_.size() - position_) {
            throw std::runtime_error{"entity record is truncated"};
        }
        const std::span<const std::uint8_t> taken =
            bytes_.subspan(position_, count);
        position_ += count;
        return taken;
    }

    std::span<const std::uint8_t> bytes_;
    std::size_t position_{};
};

/**
 * @brief Runs a call that writes a variable-sized answer, growing the buffer
 * until the answer fits.
 * @param scratch Buffer reused between calls.
 * @param call Function taking the buffer and returning a status.
 * @return The status and the answer length.
 */
template <typename Call>
[[nodiscard]] std::pair<std::int32_t, std::size_t>
read_answer(std::vector<std::uint8_t>& scratch, Call&& call) {
    scratch.resize(std::max(scratch.size(), initial_record_capacity));
    VoxelEntityBuffer buffer{scratch.data(), scratch.size(), 0};
    std::int32_t status = call(&buffer);
    if (status == read_too_small) {
        scratch.resize(buffer.length);
        buffer = VoxelEntityBuffer{scratch.data(), scratch.size(), 0};
        status = call(&buffer);
    }
    return {status, buffer.length};
}

} // namespace

EntityWorld::EntityWorld() : world_{voxel_entities_world_create()} {
    if (world_ == 0) {
        throw std::runtime_error{"could not create the entity world"};
    }
}

std::uint64_t EntityWorld::token() const noexcept {
    return world_;
}

EntityWorld::~EntityWorld() {
    if (world_ != 0) {
        voxel_entities_world_destroy(world_);
    }
}

EntityWorld::EntityWorld(EntityWorld&& other) noexcept
    : world_{std::exchange(other.world_, 0)}, slots_{std::move(other.slots_)},
      live_{std::move(other.live_)}, changes_{std::move(other.changes_)},
      resolved_{std::move(other.resolved_)},
      scratch_{std::move(other.scratch_)},
      group_names_{std::move(other.group_names_)},
      group_members_{std::move(other.group_members_)},
      queue_{std::move(other.queue_)}, groups_stale_{other.groups_stale_},
      queue_stale_{other.queue_stale_}, group_revision_{other.group_revision_},
      queue_revision_{other.queue_revision_} {}

EntityWorld& EntityWorld::operator=(EntityWorld&& other) noexcept {
    if (this != &other) {
        if (world_ != 0) {
            voxel_entities_world_destroy(world_);
        }
        world_ = std::exchange(other.world_, 0);
        slots_ = std::move(other.slots_);
        live_ = std::move(other.live_);
        changes_ = std::move(other.changes_);
        resolved_ = std::move(other.resolved_);
        scratch_ = std::move(other.scratch_);
        group_names_ = std::move(other.group_names_);
        group_members_ = std::move(other.group_members_);
        queue_ = std::move(other.queue_);
        groups_stale_ = other.groups_stale_;
        queue_stale_ = other.queue_stale_;
        group_revision_ = other.group_revision_;
        queue_revision_ = other.queue_revision_;
    }
    return *this;
}

void EntityWorld::raise(std::int32_t status) const {
    std::string message(message_capacity, '\0');
    VoxelEntityBuffer buffer{reinterpret_cast<std::uint8_t*>(message.data()),
                             message.size(), 0};
    voxel_entities_describe(status, &buffer);
    message.resize(std::min(buffer.length, message.size()));
    const std::int32_t kind = status >> 8;
    if (kind == class_out_of_range) {
        throw std::out_of_range{message};
    }
    if (kind == class_invalid_argument) {
        throw std::invalid_argument{message};
    }
    throw std::runtime_error{message};
}

void EntityWorld::check(std::int32_t status) const {
    if (status != 0) {
        raise(status);
    }
}

bool EntityWorld::contains(EntityHandle handle) const noexcept {
    return find(handle) != nullptr;
}

Entity* EntityWorld::find(EntityHandle handle) noexcept {
    if (handle.index >= slots_.size()) {
        return nullptr;
    }
    Slot& slot = slots_[handle.index];
    if (slot.generation != handle.generation || !slot.entity.has_value()) {
        return nullptr;
    }
    return &*slot.entity;
}

const Entity* EntityWorld::find(EntityHandle handle) const noexcept {
    if (handle.index >= slots_.size()) {
        return nullptr;
    }
    const Slot& slot = slots_[handle.index];
    if (slot.generation != handle.generation || !slot.entity.has_value()) {
        return nullptr;
    }
    return &*slot.entity;
}

Entity& EntityWorld::at(EntityHandle handle) {
    Entity* entity = find(handle);
    if (entity == nullptr) {
        throw std::out_of_range{"Handle does not refer to a live object"};
    }
    return *entity;
}

const Entity& EntityWorld::at(EntityHandle handle) const {
    const Entity* entity = find(handle);
    if (entity == nullptr) {
        throw std::out_of_range{"Handle does not refer to a live object"};
    }
    return *entity;
}

std::span<const EntityHandle> EntityWorld::handles() const noexcept {
    return live_;
}

std::vector<EntityHandle> EntityWorld::roots() const {
    std::vector<EntityHandle> result;
    for (const EntityHandle handle : live_) {
        if (!at(handle).parent_.valid()) {
            result.push_back(handle);
        }
    }
    return result;
}

void EntityWorld::refresh(EntityHandle handle) {
    const auto [status, length] =
        read_answer(scratch_, [this, handle](VoxelEntityBuffer* buffer) {
            return voxel_entities_read_entity(world_, to_c(handle), buffer);
        });
    if (status != 0) {
        return;
    }
    if (slots_.size() <= handle.index) {
        slots_.resize(handle.index + 1);
    }
    Slot& slot = slots_[handle.index];
    if (slot.generation != handle.generation || !slot.entity.has_value()) {
        slot.generation = handle.generation;
        slot.entity.emplace(EntityConfig{"entity"});
    }
    Entity& entity = *slot.entity;
    RecordReader reader{std::span<const std::uint8_t>{scratch_}.first(length)};
    entity.name_ = reader.string();
    entity.transform_ = reader.transform();
    entity.parent_ = reader.handle();
    const std::size_t children = reader.count();
    entity.children_.clear();
    for (std::size_t index = 0; index < children; ++index) {
        entity.children_.push_back(reader.handle());
    }
    const std::size_t groups = reader.count();
    entity.groups_.clear();
    for (std::size_t index = 0; index < groups; ++index) {
        entity.groups_.push_back(reader.string());
    }
    entity.active_ = reader.boolean();
    entity.active_in_hierarchy_ = reader.boolean();
}

void EntityWorld::sync() {
    VoxelEntityCollected collected{};
    voxel_entities_collect(world_, &collected);
    if (collected.touched_count != 0) {
        std::vector<VoxelEntityHandle> touched(collected.touched_count);
        touched.resize(voxel_entities_read_touched(world_, touched.data(),
                                                   touched.size()));
        for (const VoxelEntityHandle handle : touched) {
            refresh(from_c(handle));
        }
    }
    if (collected.effect_count != 0) {
        std::vector<VoxelEntityEffect> effects(collected.effect_count);
        effects.resize(voxel_entities_read_effects(world_, effects.data(),
                                                   effects.size()));
        for (const VoxelEntityEffect& effect : effects) {
            changes_.push_back(
                ActivityChange{from_c(effect.entity), effect.active != 0});
        }
    }
    if (collected.group_revision != group_revision_) {
        group_revision_ = collected.group_revision;
        groups_stale_ = true;
    }
    if (collected.queue_revision != queue_revision_) {
        queue_revision_ = collected.queue_revision;
        queue_stale_ = true;
    }
}

EntityHandle EntityWorld::create(EntityConfig config) {
    const VoxelEntityTransform transform = to_c(config.transform);
    VoxelEntityHandle created{};
    check(voxel_entities_create(world_, config.name.data(), config.name.size(),
                                &transform, to_c(config.parent),
                                config.active ? 1U : 0U, &created));
    const EntityHandle handle = from_c(created);
    live_.push_back(handle);
    if (slots_.size() <= handle.index) {
        slots_.resize(handle.index + 1);
    }
    Slot& slot = slots_[handle.index];
    slot.generation = handle.generation;
    const EntityHandle parent = config.parent;
    slot.entity.emplace(std::move(config));
    if (parent.valid()) {
        at(parent).children_.push_back(handle);
    }
    sync();
    return handle;
}

void EntityWorld::remove(EntityHandle handle) {
    check(voxel_entities_remove(world_, to_c(handle)));
    slots_[handle.index].entity.reset();
    const auto position = std::ranges::find(live_, handle);
    if (position != live_.end()) {
        *position = live_.back();
        live_.pop_back();
    }
    sync();
}

void EntityWorld::set_name(EntityHandle handle, std::string_view name) {
    check(voxel_entities_set_name(world_, to_c(handle), name.data(),
                                  name.size()));
    sync();
}

void EntityWorld::set_transform(EntityHandle handle,
                                const Transform& transform) {
    const VoxelEntityTransform raw = to_c(transform);
    check(voxel_entities_set_transform(world_, to_c(handle), &raw));
    at(handle).transform_ = transform;
}

void EntityWorld::set_global_transform(EntityHandle handle,
                                       const Transform& global) {
    const VoxelEntityTransform raw = to_c(global);
    VoxelEntityTransform local{};
    check(voxel_entities_set_global_transform(world_, to_c(handle), &raw,
                                              &local));
    at(handle).transform_ = from_c(local);
}

Transform EntityWorld::global_transform(EntityHandle handle) {
    VoxelEntityTransform global{};
    check(voxel_entities_global_transform(world_, to_c(handle), &global));
    return from_c(global);
}

Transform EntityWorld::resolve_global(EntityHandle handle) const noexcept {
    VoxelEntityTransform global{};
    if (voxel_entities_global_transform(world_, to_c(handle), &global) != 0) {
        return Transform{};
    }
    return from_c(global);
}

void EntityWorld::reparent(EntityHandle handle, EntityHandle parent,
                           bool keep_global) {
    check(voxel_entities_reparent(world_, to_c(handle), to_c(parent),
                                  keep_global ? 1U : 0U));
    sync();
}

void EntityWorld::set_active(EntityHandle handle, bool active) {
    check(voxel_entities_set_active(world_, to_c(handle), active ? 1U : 0U));
    sync();
}

void EntityWorld::join_group(EntityHandle handle, std::string_view group) {
    check(voxel_entities_set_group(world_, to_c(handle), group.data(),
                                   group.size(), 1U));
    sync();
}

void EntityWorld::leave_group(EntityHandle handle, std::string_view group) {
    check(voxel_entities_set_group(world_, to_c(handle), group.data(),
                                   group.size(), 0U));
    sync();
}

void EntityWorld::inherit_state(EntityHandle source, EntityHandle target) {
    check(voxel_entities_inherit_state(world_, to_c(source), to_c(target)));
    sync();
}

EntityHandle EntityWorld::find_path(EntityHandle root, std::string_view path) {
    VoxelEntityHandle found{};
    check(voxel_entities_find(world_, to_c(root), path.data(), path.size(),
                              &found));
    return from_c(found);
}

void EntityWorld::refresh_groups() const {
    auto* self = const_cast<EntityWorld*>(this);
    const auto [status, length] =
        read_answer(self->scratch_, [this](VoxelEntityBuffer* buffer) {
            return voxel_entities_read_groups(world_, buffer);
        });
    group_names_.clear();
    group_members_.clear();
    groups_stale_ = false;
    if (status != 0) {
        return;
    }
    RecordReader reader{
        std::span<const std::uint8_t>{self->scratch_}.first(length)};
    const std::size_t groups = reader.count();
    for (std::size_t index = 0; index < groups; ++index) {
        group_names_.push_back(reader.string());
        std::vector<EntityHandle> members;
        const std::size_t count = reader.count();
        members.reserve(count);
        for (std::size_t member = 0; member < count; ++member) {
            members.push_back(reader.handle());
        }
        group_members_.push_back(std::move(members));
    }
}

std::span<const EntityHandle>
EntityWorld::group_entities(std::string_view group) const {
    if (groups_stale_) {
        refresh_groups();
    }
    const auto position = std::ranges::lower_bound(group_names_, group);
    if (position == group_names_.end() || *position != group) {
        return {};
    }
    return group_members_[static_cast<std::size_t>(
        std::distance(group_names_.begin(), position))];
}

std::span<const std::string> EntityWorld::group_names() const {
    if (groups_stale_) {
        refresh_groups();
    }
    return group_names_;
}

bool EntityWorld::queue_destroy(EntityHandle handle) {
    std::uint32_t newly = 0;
    check(voxel_entities_queue_destroy(world_, to_c(handle), &newly));
    sync();
    return newly != 0;
}

void EntityWorld::refresh_queue() const {
    queue_.clear();
    queue_stale_ = false;
    std::vector<VoxelEntityHandle> raw(
        voxel_entities_read_handles(world_, 0, nullptr, 0));
    raw.resize(voxel_entities_read_handles(world_, 0, raw.data(), raw.size()));
    queue_.reserve(raw.size());
    for (const VoxelEntityHandle handle : raw) {
        queue_.push_back(from_c(handle));
    }
}

std::span<const EntityHandle> EntityWorld::destroy_queue() const {
    if (queue_stale_) {
        refresh_queue();
    }
    return queue_;
}

bool EntityWorld::is_destroy_queued(EntityHandle handle) const {
    if (!handle.valid()) {
        return false;
    }
    const std::span<const EntityHandle> queued = destroy_queue();
    return std::ranges::find(queued, handle) != queued.end();
}

std::vector<EntityHandle> EntityWorld::take_destroy_queue() {
    std::vector<VoxelEntityHandle> raw(
        voxel_entities_take_destroy_queue(world_));
    raw.resize(voxel_entities_read_handles(world_, 1, raw.data(), raw.size()));
    queue_stale_ = true;
    std::vector<EntityHandle> result;
    result.reserve(raw.size());
    for (const VoxelEntityHandle handle : raw) {
        result.push_back(from_c(handle));
    }
    return result;
}

std::vector<ActivityChange> EntityWorld::take_activity_changes() {
    return std::exchange(changes_, {});
}

std::span<const ResolvedTransform>
EntityWorld::read_resolved(std::size_t count) {
    resolved_.resize(count);
    resolved_.resize(voxel_entities_read_resolved(
        world_, reinterpret_cast<VoxelEntityResolved*>(resolved_.data()),
        resolved_.size()));
    return resolved_;
}

std::span<const ResolvedTransform> EntityWorld::resolve_transforms() {
    const std::size_t count = voxel_entities_resolve(world_);
    if (count == 0) {
        resolved_.clear();
        return resolved_;
    }
    return read_resolved(count);
}

std::span<const ResolvedTransform>
EntityWorld::render_subtree(EntityHandle handle, const Transform& global) {
    const VoxelEntityTransform raw = to_c(global);
    return read_resolved(
        voxel_entities_render_subtree(world_, to_c(handle), &raw));
}

std::span<const ResolvedTransform>
EntityWorld::apply_body_pose(EntityHandle handle, const Transform& global) {
    const VoxelEntityTransform raw = to_c(global);
    VoxelEntityTransform local{};
    const std::int64_t count =
        voxel_entities_apply_body_pose(world_, to_c(handle), &raw, &local);
    if (count < 0) {
        raise(static_cast<std::int32_t>(-count));
    }
    at(handle).transform_ = from_c(local);
    return read_resolved(static_cast<std::size_t>(count));
}

TransformWork EntityWorld::take_transform_work() const {
    VoxelEntityStats stats{};
    voxel_entities_publish_stats(world_, &stats);
    return TransformWork{stats.dirty, stats.invalidated, stats.resolved,
                         stats.synchronized};
}

} // namespace voxel
