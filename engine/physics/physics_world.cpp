#include "core/profiling.hpp"
#include "physics/physics_bridge.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <memory>
#include <optional>
#include <span>
#include <stdexcept>
#include <string>
#include <vector>
#include <voxel/physics_world.hpp>
#include <voxel/profiler.hpp>

namespace voxel {

namespace {

constexpr std::size_t profile_zone_depth = 4;

/** The zones a thread has open on behalf of the physics world. */
struct ProfileZones {
    std::array<std::optional<ProfileScope>, profile_zone_depth> scopes;
    std::size_t depth{};
};

thread_local ProfileZones profile_zones;

/**
 * @brief Returns the interned name of a zone the physics world reports.
 * @param zone Zone id, in the order worker job, update pairs, collide boxes,
 * prepare contacts, solve contacts, continuous collision and contact events.
 */
[[nodiscard]] const ProfileName& profile_zone_name(std::uint32_t zone) {
    static const std::array<ProfileName, 7> names{
        ProfileName{"worker job"},     ProfileName{"update pairs"},
        ProfileName{"collide boxes"},  ProfileName{"prepare contacts"},
        ProfileName{"solve contacts"}, ProfileName{"continuous collision"},
        ProfileName{"contact events"}};
    return names[std::min<std::size_t>(zone, names.size() - 1)];
}

extern "C" {

/**
 * @brief Names the profile stream of a physics worker thread.
 * @param index Index the worker runs jobs under.
 */
void profile_worker_started(void* /*user*/, std::uint32_t index) {
    profile_thread_name("physics worker " + std::to_string(index));
}

/**
 * @brief Opens a profile zone on the calling thread.
 * @param zone Zone id.
 */
void profile_zone_begin(void* /*user*/, std::uint32_t zone) {
    ProfileZones& zones = profile_zones;
    if (zones.depth < zones.scopes.size()) {
        zones.scopes[zones.depth].emplace(profile_zone_name(zone));
    }
    ++zones.depth;
}

/** @brief Closes the innermost profile zone the calling thread opened. */
void profile_zone_end(void* /*user*/) {
    ProfileZones& zones = profile_zones;
    if (zones.depth == 0) {
        return;
    }
    --zones.depth;
    if (zones.depth < zones.scopes.size()) {
        zones.scopes[zones.depth].reset();
    }
}
}

/**
 * @brief Converts settings to the form a bridge call takes.
 * @param settings Settings to convert.
 * @return The settings with every flag as a 32-bit integer.
 */
[[nodiscard]] PhysicsBridgeSettings
to_bridge(const PhysicsSettings& settings) noexcept {
    return PhysicsBridgeSettings{
        settings.gravity,
        settings.fixed_step_seconds,
        settings.substeps,
        settings.max_steps_per_frame,
        settings.contact_hertz,
        settings.contact_damping_ratio,
        settings.contact_push_out_speed,
        settings.restitution_threshold,
        settings.linear_slop,
        settings.sleep_velocity_threshold,
        settings.sleep_angular_velocity_threshold,
        settings.time_to_sleep,
        static_cast<std::uint32_t>(settings.sleeping_enabled),
        static_cast<std::uint32_t>(settings.contact_recycling_enabled),
        static_cast<std::uint32_t>(settings.continuous_enabled),
        settings.worker_threads,
        settings.simd_lanes};
}

/**
 * @brief Converts settings read from the world to the public form.
 * @param settings Settings as the bridge returns them.
 * @return The settings with boolean flags.
 */
[[nodiscard]] PhysicsSettings
from_bridge(const PhysicsBridgeSettings& settings) noexcept {
    PhysicsSettings result;
    result.gravity = settings.gravity;
    result.fixed_step_seconds = settings.fixed_step_seconds;
    result.substeps = settings.substeps;
    result.max_steps_per_frame = settings.max_steps_per_frame;
    result.contact_hertz = settings.contact_hertz;
    result.contact_damping_ratio = settings.contact_damping_ratio;
    result.contact_push_out_speed = settings.contact_push_out_speed;
    result.restitution_threshold = settings.restitution_threshold;
    result.linear_slop = settings.linear_slop;
    result.sleep_velocity_threshold = settings.sleep_velocity_threshold;
    result.sleep_angular_velocity_threshold =
        settings.sleep_angular_velocity_threshold;
    result.time_to_sleep = settings.time_to_sleep;
    result.sleeping_enabled = settings.sleeping_enabled != 0;
    result.contact_recycling_enabled = settings.contact_recycling_enabled != 0;
    result.continuous_enabled = settings.continuous_enabled != 0;
    result.worker_threads = settings.worker_threads;
    result.simd_lanes = settings.simd_lanes;
    return result;
}

/**
 * @brief Converts a contact event read from the world to the public form.
 * @param event Event as the bridge returns it.
 * @return The event with its phase as an enumeration.
 */
[[nodiscard]] PhysicsContactEvent
from_bridge(const PhysicsBridgeContactEvent& event) noexcept {
    PhysicsContactEvent result;
    result.phase = static_cast<ContactPhase>(event.phase);
    result.rigid_a = event.rigid_a;
    result.static_a = event.static_a;
    result.rigid_b = event.rigid_b;
    result.static_b = event.static_b;
    result.point = event.point;
    result.normal = event.normal;
    result.impulse = event.impulse;
    result.closing_speed = event.closing_speed;
    return result;
}

/**
 * @brief Reads a list from the world into a vector, calling again with a
 * larger vector when the first one was too small.
 * @param out Receives the list; its size is the count read.
 * @param expected Number of items to make room for on the first call.
 * @param read Callable taking a pointer and a capacity and returning the full
 * count.
 */
template <class T, class Read>
void read_list(std::vector<T>& out, std::size_t expected, Read read) {
    out.resize(expected);
    std::size_t count = read(out.data(), out.size());
    if (count > out.size()) {
        out.resize(count);
        count = read(out.data(), out.size());
    }
    out.resize(count);
}

/** Mirrors of the bodies of one kind, addressed by handle. */
template <class Body, class Handle> class BodyMirrors final {
  public:
    /**
     * @brief Adds a mirror at the end of the live list.
     * @param handle Handle of the body.
     * @param body Mirror to keep; its address stays valid until it is erased.
     * @return The mirror.
     */
    Body& insert(Handle handle, std::unique_ptr<Body> body) {
        if (slots_.size() <= handle.index) {
            slots_.resize(static_cast<std::size_t>(handle.index) + 1);
        }
        slots_[handle.index] = std::move(body);
        live_.push_back(handle);
        return *slots_[handle.index];
    }

    /**
     * @brief Looks up a mirror.
     * @param handle Handle to resolve.
     * @return The mirror, or null when the handle is not live.
     */
    [[nodiscard]] Body* find(Handle handle) const noexcept {
        if (handle.index >= slots_.size()) {
            return nullptr;
        }
        Body* body = slots_[handle.index].get();
        if (body == nullptr || PhysicsBodyAccess::handle_of(*body) != handle) {
            return nullptr;
        }
        return body;
    }

    /**
     * @brief Looks up a mirror that must exist.
     * @param handle Handle to resolve.
     * @return The mirror.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] Body& at(Handle handle) const {
        Body* body = find(handle);
        if (body == nullptr) {
            throw std::out_of_range{"Handle does not refer to a live object"};
        }
        return *body;
    }

    /**
     * @brief Destroys a mirror; the last live handle takes its place in the
     * live list.
     * @param handle Handle of the mirror.
     */
    void erase(Handle handle) noexcept {
        slots_[handle.index].reset();
        const auto position = std::ranges::find(live_, handle);
        if (position != live_.end()) {
            *position = live_.back();
            live_.pop_back();
        }
    }

    /** @return The live handles in insertion-swap order. */
    [[nodiscard]] std::span<const Handle> live() const noexcept {
        return live_;
    }

  private:
    std::vector<std::unique_ptr<Body>> slots_;
    std::vector<Handle> live_;
};

} // namespace

struct PhysicsWorld::Impl {
    /**
     * @brief Creates the Rust world and reads the settings it starts with.
     * @throws std::runtime_error When the world cannot be created.
     */
    Impl() : token{voxel_physics_world_create()} {
        if (token == 0) {
            throw std::runtime_error{"Could not create the physics world"};
        }
        const PhysicsProfileHook hook{nullptr, &profile_worker_started,
                                      &profile_zone_begin, &profile_zone_end};
        PhysicsBodyAccess::throw_if_failed(
            voxel_physics_set_profile_hook(token, &hook));
        PhysicsBridgeSettings kept{};
        PhysicsBodyAccess::throw_if_failed(
            voxel_physics_settings(token, &kept));
        settings = from_bridge(kept);
    }
    /** @brief Destroys the Rust world. */
    ~Impl() {
        voxel_physics_world_destroy(token);
    }
    Impl(const Impl&) = delete;
    Impl& operator=(const Impl&) = delete;

    /**
     * @brief Reads the bodies the world changed since the last call and
     * refreshes their mirrors.
     */
    void refresh_changed() {
        std::size_t rigid_count{};
        std::size_t static_count{};
        PhysicsBodyAccess::throw_if_failed(
            voxel_physics_collect_changed(token, &rigid_count, &static_count));
        if (rigid_count > 0) {
            changed_rigid.resize(rigid_count);
            changed_rigid_states.resize(rigid_count);
            voxel_physics_read_changed_rigid(token, changed_rigid.data(),
                                             changed_rigid_states.data(),
                                             rigid_count);
            for (std::size_t i = 0; i < rigid_count; ++i) {
                if (RigidBody* body = rigids.find(changed_rigid[i])) {
                    PhysicsBodyAccess::load(*body, changed_rigid_states[i]);
                }
            }
        }
        if (static_count > 0) {
            changed_static.resize(static_count);
            changed_static_states.resize(static_count);
            voxel_physics_read_changed_static(token, changed_static.data(),
                                              changed_static_states.data(),
                                              static_count);
            for (std::size_t i = 0; i < static_count; ++i) {
                if (StaticBody* body = statics.find(changed_static[i])) {
                    PhysicsBodyAccess::load(*body, changed_static_states[i]);
                }
            }
        }
    }

    /**
     * @brief Reads what a step produced: contact events, impact samples, the
     * counters and the step index.
     */
    void read_step_results() {
        read_list(event_buffer, events.size() + events.size() / 4 + 16,
                  [&](PhysicsBridgeContactEvent* data, std::size_t capacity) {
                      return voxel_physics_read_contact_events(token, data,
                                                               capacity);
                  });
        events.clear();
        for (const PhysicsBridgeContactEvent& event : event_buffer) {
            events.push_back(from_bridge(event));
        }
        read_list(impacts, impacts.size() + impacts.size() / 4 + 16,
                  [&](ImpactSample* data, std::size_t capacity) {
                      return voxel_physics_read_impacts(token, data, capacity);
                  });
        PhysicsBodyAccess::throw_if_failed(voxel_physics_stats(token, &stats));
        step_index = voxel_physics_step_index(token);
    }

    std::uint64_t token{};
    PhysicsSettings settings{};
    PhysicsDebug debug{};
    PhysicsStats stats{};
    std::uint64_t step_index{};
    BodyMirrors<RigidBody, RigidBodyHandle> rigids;
    BodyMirrors<StaticBody, StaticBodyHandle> statics;
    std::vector<PhysicsContactEvent> events;
    std::vector<ImpactSample> impacts;
    std::vector<PhysicsBridgeContactEvent> event_buffer;
    std::vector<RigidBodyHandle> changed_rigid;
    std::vector<PhysicsRigidState> changed_rigid_states;
    std::vector<StaticBodyHandle> changed_static;
    std::vector<PhysicsStaticState> changed_static_states;
};

void PhysicsBodyAccess::throw_if_failed(std::int32_t status) {
    switch (status) {
    case 0:
        return;
    case 0x0101:
        throw std::out_of_range{"Handle does not refer to a live object"};
    case 0x0102:
        throw std::out_of_range{"Shape index is outside the body"};
    case 0x0201:
        throw std::invalid_argument{"Rigid body mass must be positive"};
    default:
        throw std::runtime_error{"The physics world failed"};
    }
}

std::unique_ptr<RigidBody>
PhysicsBodyAccess::make(std::uint64_t world, RigidBodyHandle handle,
                        const PhysicsRigidState& state) {
    std::unique_ptr<RigidBody> body{new RigidBody{world, handle}};
    load(*body, state);
    return body;
}

std::unique_ptr<StaticBody>
PhysicsBodyAccess::make(std::uint64_t world, StaticBodyHandle handle,
                        const PhysicsStaticState& state) {
    std::unique_ptr<StaticBody> body{new StaticBody{world, handle}};
    load(*body, state);
    return body;
}

std::span<const ImpactSample>
PhysicsWorldInternal::impacts(const PhysicsWorld& world) noexcept {
    return world.impl_->impacts;
}

PhysicsWorld::PhysicsWorld() : impl_{std::make_unique<Impl>()} {}

PhysicsWorld::~PhysicsWorld() = default;

PhysicsWorld::PhysicsWorld(PhysicsWorld&&) noexcept = default;

PhysicsWorld& PhysicsWorld::operator=(PhysicsWorld&&) noexcept = default;

RigidBodyHandle PhysicsWorld::create_rigid_body() {
    RigidBodyHandle handle{};
    PhysicsRigidState state{};
    PhysicsBodyAccess::throw_if_failed(
        voxel_physics_create_rigid(impl_->token, &handle, &state));
    impl_->rigids.insert(handle,
                         PhysicsBodyAccess::make(impl_->token, handle, state));
    return handle;
}

RigidBody& PhysicsWorld::rigid_body(RigidBodyHandle handle) {
    return impl_->rigids.at(handle);
}

const RigidBody& PhysicsWorld::rigid_body(RigidBodyHandle handle) const {
    return impl_->rigids.at(handle);
}

bool PhysicsWorld::has_rigid_body(RigidBodyHandle handle) const noexcept {
    return impl_->rigids.find(handle) != nullptr;
}

void PhysicsWorld::destroy_rigid_body(RigidBodyHandle handle) {
    static_cast<void>(impl_->rigids.at(handle));
    PhysicsBodyAccess::throw_if_failed(
        voxel_physics_destroy_rigid(impl_->token, handle));
    impl_->rigids.erase(handle);
    impl_->refresh_changed();
}

std::span<const RigidBodyHandle> PhysicsWorld::rigid_bodies() const noexcept {
    return impl_->rigids.live();
}

StaticBodyHandle PhysicsWorld::create_static_body() {
    StaticBodyHandle handle{};
    PhysicsStaticState state{};
    PhysicsBodyAccess::throw_if_failed(
        voxel_physics_create_static(impl_->token, &handle, &state));
    impl_->statics.insert(handle,
                          PhysicsBodyAccess::make(impl_->token, handle, state));
    return handle;
}

StaticBody& PhysicsWorld::static_body(StaticBodyHandle handle) {
    return impl_->statics.at(handle);
}

const StaticBody& PhysicsWorld::static_body(StaticBodyHandle handle) const {
    return impl_->statics.at(handle);
}

bool PhysicsWorld::has_static_body(StaticBodyHandle handle) const noexcept {
    return impl_->statics.find(handle) != nullptr;
}

void PhysicsWorld::destroy_static_body(StaticBodyHandle handle) {
    static_cast<void>(impl_->statics.at(handle));
    PhysicsBodyAccess::throw_if_failed(
        voxel_physics_destroy_static(impl_->token, handle));
    impl_->statics.erase(handle);
    impl_->refresh_changed();
}

std::span<const StaticBodyHandle> PhysicsWorld::static_bodies() const noexcept {
    return impl_->statics.live();
}

void PhysicsWorld::set_settings(const PhysicsSettings& settings) noexcept {
    const PhysicsBridgeSettings wanted = to_bridge(settings);
    PhysicsBridgeSettings kept{};
    PhysicsBodyAccess::require_success(
        voxel_physics_set_settings(impl_->token, &wanted, &kept));
    impl_->settings = from_bridge(kept);
}

const PhysicsSettings& PhysicsWorld::settings() const noexcept {
    return impl_->settings;
}

void PhysicsWorld::set_gravity(Vec3 gravity) noexcept {
    PhysicsBodyAccess::require_success(
        voxel_physics_set_gravity(impl_->token, &gravity));
    impl_->settings.gravity = gravity;
}

Vec3 PhysicsWorld::gravity() const noexcept {
    return impl_->settings.gravity;
}

PhysicsDebug& PhysicsWorld::debug() noexcept {
    return impl_->debug;
}

const PhysicsDebug& PhysicsWorld::debug() const noexcept {
    return impl_->debug;
}

std::optional<RayCastHit> PhysicsWorld::ray_cast(const RayCastQuery& query) {
    RayCastHit hit{};
    const bool found = voxel_physics_ray_cast(impl_->token, &query, &hit) != 0;
    impl_->refresh_changed();
    return found ? std::optional<RayCastHit>{hit} : std::nullopt;
}

std::optional<ShapeCastHit>
PhysicsWorld::shape_cast(const ShapeCastQuery& query) {
    PhysicsBridgeShapeCastHit hit{};
    const bool found =
        voxel_physics_shape_cast(impl_->token, &query, &hit) != 0;
    impl_->refresh_changed();
    if (!found) {
        return std::nullopt;
    }
    ShapeCastHit result;
    result.rigid_body = hit.rigid_body;
    result.static_body = hit.static_body;
    result.shape = hit.shape;
    result.position = hit.position;
    result.normal = hit.normal;
    result.fraction = hit.fraction;
    result.initial_overlap = hit.initial_overlap != 0;
    return result;
}

std::size_t PhysicsWorld::shape_overlap(const ShapeOverlapQuery& query,
                                        std::span<ShapeOverlapContact> out) {
    const std::size_t count = voxel_physics_shape_overlap(
        impl_->token, &query, out.data(), out.size());
    impl_->refresh_changed();
    return count;
}

void PhysicsWorld::step() {
    VOXEL_PROFILE_ZONE("rigid body step");
    PhysicsBodyAccess::throw_if_failed(voxel_physics_step(impl_->token));
    impl_->refresh_changed();
    impl_->read_step_results();
}

std::span<const PhysicsContactEvent>
PhysicsWorld::contact_events() const noexcept {
    return impl_->events;
}

const PhysicsStats& PhysicsWorld::stats() const noexcept {
    return impl_->stats;
}

std::uint64_t PhysicsWorld::step_index() const noexcept {
    return impl_->step_index;
}

} // namespace voxel
