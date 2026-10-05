#include "core/profiler.hpp"
#include "core/profiling.hpp"
#include "scene/runtime_bridge.hpp"
#include "scene/scene_internal.hpp"

#include <algorithm>
#include <limits>
#include <optional>
#include <stdexcept>
#include <unordered_map>
#include <utility>
#include <voxel/app.hpp>
#include <voxel/asset_library.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_realization.hpp>
#include <voxel/scene_runtime.hpp>

namespace voxel {
namespace {

/** Event channels a behaviour can subscribe to; mirrors the Rust runtime. */
enum class Channel : std::uint8_t { Contacts, Destruction, Animation };

/** Runtime flags kept in Rust; mirrors the Rust runtime. */
enum class Flag : std::uint8_t { Loaded, Animating, PlayingParticles };

/** Spawn states exchanged with Rust; mirrors the Rust runtime. */
enum class SpawnWire : std::uint8_t { Pending, Succeeded, Failed };

/** Capacity of the buffer that receives a spawn failure message. */
constexpr std::size_t spawn_message_capacity = 256;

/** One live behaviour with the component it was created from. Its order,
 * lifecycle state and subscriptions live in the Rust runtime under its id. */
struct BehaviorSlot {
    std::uint64_t id{};
    std::unique_ptr<Behavior> behavior;
    Guid component{};
    EntityHandle entity{};
    std::string type;
    std::uint32_t profile_name{};
};

/** Pairs a profiler name with the profiler zone accumulating that behaviour
 * type's time. */
using BehaviorZone = std::pair<std::uint32_t, std::int32_t>;

/**
 * @brief Converts a handle to its C layout.
 * @param handle Handle to convert.
 */
[[nodiscard]] VoxelRuntimeHandle to_c(EntityHandle handle) noexcept {
    return VoxelRuntimeHandle{handle.index, handle.generation};
}

/**
 * @brief Converts a handle from its C layout.
 * @param handle Handle to convert.
 */
[[nodiscard]] EntityHandle from_c(VoxelRuntimeHandle handle) noexcept {
    return EntityHandle{handle.index, handle.generation};
}

/**
 * @brief Reads a list of ids that Rust writes into a caller buffer, growing it
 * when the list is longer than the capacity first offered.
 * @param capacity Capacity to offer first.
 * @param read Function taking a pointer and a capacity and returning the full
 * count.
 * @return The ids.
 */
template <typename Read>
[[nodiscard]] std::vector<std::uint64_t> read_ids(std::size_t capacity,
                                                  Read&& read) {
    std::vector<std::uint64_t> ids(capacity);
    const std::size_t count = read(ids.data(), ids.size());
    if (count > ids.size()) {
        ids.resize(count);
        read(ids.data(), ids.size());
    }
    ids.resize(count);
    return ids;
}

/**
 * @brief Finds the slot with an id among slots ordered by id.
 * @param slots Slots in execution order.
 * @param id Id to find.
 * @return The slot, or null when none has the id.
 */
[[nodiscard]] BehaviorSlot* slot_of(std::vector<BehaviorSlot>& slots,
                                    std::uint64_t id) noexcept {
    const auto found =
        std::ranges::lower_bound(slots, id, {}, &BehaviorSlot::id);
    if (found == slots.end() || found->id != id) {
        return nullptr;
    }
    return &*found;
}

/**
 * @brief Calls a function on the runnable behaviours, accumulating profiler
 * time per behaviour type.
 * @param slots Behaviours in execution order.
 * @param zones Scratch list of profiler zones, reused between calls.
 * @param runnable Ids of the behaviours to call, in execution order.
 * @param call Function invoked with each selected behaviour.
 */
template <typename Call>
void run_behaviors(std::vector<BehaviorSlot>& slots,
                   std::vector<BehaviorZone>& zones,
                   std::span<const std::uint64_t> runnable, Call&& call) {
    if (!profiling()) {
        for (const std::uint64_t id : runnable) {
            if (BehaviorSlot* slot = slot_of(slots, id)) {
                call(*slot->behavior);
            }
        }
        return;
    }
    zones.clear();
    for (const std::uint64_t id : runnable) {
        BehaviorSlot* slot = slot_of(slots, id);
        if (slot == nullptr) {
            continue;
        }
        const auto found =
            std::ranges::find(zones, slot->profile_name, &BehaviorZone::first);
        std::int32_t zone = -1;
        if (found == zones.end()) {
            zone = profile_zone_begin(slot->profile_name);
            profile_zone_end(zone);
            zones.emplace_back(slot->profile_name, zone);
        } else {
            zone = found->second;
        }
        profile_zone_resume(zone);
        const double begin = profile_now_ms();
        call(*slot->behavior);
        profile_zone_suspend(zone, profile_now_ms() - begin);
    }
}

} // namespace

/** State of a scene runtime: the loaded realization, the behaviours, event
 * queues and spawn payloads. Order, activity, subscriptions, spawn tokens and
 * flags live in the Rust runtime named by `token`. */
struct SceneRuntime::Impl {
    Scene& scene;
    AssetLibrary& assets;
    const ComponentRegistry& registry;
    std::uint64_t token{};
    std::uint64_t world{};

    Realization realization;
    std::string error;
    std::vector<std::string> diagnostics;
    std::vector<BehaviorSlot> behaviors;
    std::vector<ContactEvent> contacts;
    std::vector<VoxelDestructionEvent> destructions;
    std::vector<AnimationEvent> animation_events;
    std::vector<AnimationStatusEvent> animation_status_events;
    std::unordered_map<std::uint64_t, SpawnRequest> spawn_requests;
    std::vector<Realization> spawned;
    std::optional<SceneAsset> pending_scene;
    std::vector<BehaviorZone> behavior_zones;

    /**
     * @brief Creates the state for a scene.
     * @param scene_in Scene the runtime drives.
     * @param assets_in Library assets are loaded from.
     * @param registry_in Registry of component types and behaviour factories.
     * @throws std::runtime_error If the Rust runtime cannot be created.
     */
    Impl(Scene& scene_in, AssetLibrary& assets_in,
         const ComponentRegistry& registry_in)
        : scene{scene_in}, assets{assets_in}, registry{registry_in},
          token{voxel_runtime_create()}, world{entity_world_token(scene_in)} {
        if (token == 0) {
            throw std::runtime_error{"could not create the scene runtime"};
        }
    }

    ~Impl() {
        voxel_runtime_destroy(token);
    }

    Impl(const Impl&) = delete;
    Impl& operator=(const Impl&) = delete;

    /**
     * @brief Reads a flag of the Rust runtime.
     * @param flag Flag to read.
     */
    [[nodiscard]] bool flag(Flag flag) const noexcept {
        return voxel_runtime_flag(token, static_cast<std::uint32_t>(flag)) != 0;
    }

    /**
     * @brief Sets a flag of the Rust runtime.
     * @param which Flag to set.
     * @param value New value.
     */
    void set_flag(Flag which, bool value) const noexcept {
        voxel_runtime_set_flag(token, static_cast<std::uint32_t>(which),
                               value ? 1U : 0U);
    }

    /** @return Ids of the initialized, active behaviours in execution order. */
    [[nodiscard]] std::vector<std::uint64_t> runnable() const {
        return read_ids(behaviors.size(), [this](std::uint64_t* output,
                                                 std::size_t capacity) {
            return voxel_runtime_runnable(token, output, capacity);
        });
    }

    /**
     * @brief Resolves an entity reference against a local realization first,
     * then the loaded scene.
     * @param local Realization the reference was authored in.
     * @param context Prefab instance path of the referencing record.
     * @param reference Reference to resolve.
     * @return The entity, or an invalid handle if unresolved.
     */
    [[nodiscard]] EntityHandle resolve(const Realization& local,
                                       std::span<const Guid> context,
                                       const EntityReference& reference) const {
        const EntityHandle handle =
            resolve_entity_reference(local, context, reference);
        if (handle.valid()) {
            return handle;
        }
        return resolve_entity_reference(realization, context, reference);
    }

    /**
     * @brief Disables, destroys and unsubscribes a behaviour.
     * @param slot Slot of the behaviour; the slot itself stays in the list.
     */
    void teardown(BehaviorSlot& slot) const {
        Behavior& behavior = *slot.behavior;
        if (behavior.active_) {
            behavior.active_ = false;
            behavior.disable();
        }
        behavior.destroy();
        voxel_runtime_forget(token, slot.id);
    }

    /** @brief Tears down every behaviour in reverse creation order and clears
     * the behaviours and subscribers. */
    void teardown_all() {
        for (auto slot = behaviors.rbegin(); slot != behaviors.rend(); ++slot) {
            teardown(*slot);
        }
        behaviors.clear();
        voxel_runtime_clear(token);
    }

    /**
     * @brief Constructs the behaviours of a realization, applies their authored
     * properties and validates them. Missing factories and unresolved
     * references are recorded as diagnostics.
     * @param local Realization whose behaviours are constructed.
     * @param owner Runtime that the behaviours report as theirs.
     * @return Id of the first behaviour added, or the largest id when none was.
     * @throws std::runtime_error If a behaviour rejects its authored data.
     */
    [[nodiscard]] std::uint64_t construct(const Realization& local,
                                          SceneRuntime& owner) {
        std::vector<std::unique_ptr<Behavior>> created_behaviors;
        std::vector<const RealizedBehavior*> sources;
        std::vector<VoxelRuntimeEntry> entries;
        for (const RealizedBehavior& created : local.behaviors) {
            const BehaviorFactory* factory =
                registry.behavior_factory(created.record.type);
            if (factory == nullptr) {
                diagnostics.push_back("no factory for behaviour " +
                                      created.record.type);
                continue;
            }
            std::unique_ptr<Behavior> behavior = (*factory)();
            if (behavior == nullptr) {
                diagnostics.push_back("behaviour " + created.record.type +
                                      " could not be constructed");
                continue;
            }
            behavior->scene_ = &scene;
            behavior->runtime_ = &owner;
            behavior->entity_ = created.handle;
            behavior->component_ = created.record.id;
            behavior->enabled_ = created.record.enabled;
            created_behaviors.push_back(std::move(behavior));
            sources.push_back(&created);
            entries.push_back(VoxelRuntimeEntry{
                to_c(created.handle), created.record.id.high,
                created.record.id.low, created.record.type.data(),
                created.record.type.size(), created.record.enabled ? 1U : 0U,
                0U});
        }
        std::vector<std::uint64_t> ids(entries.size());
        voxel_runtime_add(token, entries.data(), entries.size(), ids.data());

        std::vector<std::size_t> order(ids.size());
        for (std::size_t index = 0; index < order.size(); ++index) {
            order[index] = index;
        }
        std::ranges::sort(order, {},
                          [&ids](std::size_t index) { return ids[index]; });
        const std::size_t first = behaviors.size();
        for (const std::size_t index : order) {
            created_behaviors[index]->slot_ = ids[index];
            behaviors.push_back(
                BehaviorSlot{ids[index], std::move(created_behaviors[index]),
                             sources[index]->record.id, sources[index]->handle,
                             sources[index]->record.type,
                             intern_profile_name(sources[index]->record.type)});
        }

        for (std::size_t index = first; index < behaviors.size(); ++index) {
            BehaviorSlot& slot = behaviors[index];
            const RealizedBehavior* source = nullptr;
            for (const RealizedBehavior& created : local.behaviors) {
                if (created.record.id == slot.component) {
                    source = &created;
                }
            }
            if (source == nullptr) {
                continue;
            }
            for (const PropertyEntry& entry : source->record.properties) {
                if (entry.value.type == PropertyType::EntityRef) {
                    const EntityHandle target =
                        resolve(local, source->instances, entry.value.entity);
                    if (!target.valid() && entry.value.entity.valid()) {
                        diagnostics.push_back("unresolved entity reference " +
                                              entry.key + " on " + slot.type);
                    }
                    slot.behavior->apply_entity(entry.key, target);
                    continue;
                }
                if (entry.value.type == PropertyType::ComponentRef) {
                    const EntityHandle target =
                        resolve(local, source->instances, entry.value.entity);
                    if (!target.valid() && entry.value.entity.valid()) {
                        diagnostics.push_back(
                            "unresolved component reference " + entry.key +
                            " on " + slot.type);
                    }
                    slot.behavior->apply_component(entry.key, target,
                                                   entry.value.component);
                    continue;
                }
                slot.behavior->apply_property(entry.key, entry.value);
            }
        }

        std::string failure;
        for (std::size_t index = first; index < behaviors.size(); ++index) {
            if (!behaviors[index].behavior->validate(failure)) {
                throw std::runtime_error{
                    behaviors[index].type +
                    " rejected its authored data: " + failure};
            }
        }
        return first < behaviors.size()
                   ? behaviors[first].id
                   : std::numeric_limits<std::uint64_t>::max();
    }

    /**
     * @brief Initializes the behaviours from an id onward, then refreshes
     * activation.
     * @param first Id of the first behaviour to initialize.
     */
    void initialize_from(std::uint64_t first) {
        voxel_runtime_initialize_from(token, first);
        for (BehaviorSlot& slot : behaviors) {
            if (slot.id >= first) {
                slot.behavior->initialized_ = true;
                slot.behavior->initialize();
            }
        }
        refresh_activation();
    }

    /**
     * @brief Tears down and removes the behaviours from an id onward.
     * @param first Id of the first behaviour to discard.
     */
    void discard_from(std::uint64_t first) {
        while (!behaviors.empty() && behaviors.back().id >= first) {
            teardown(behaviors.back());
            voxel_runtime_release(token, behaviors.back().id);
            behaviors.pop_back();
        }
    }

    /** @brief Enables or disables each initialized behaviour to match its
     * enabled flag and its entity's activity in the hierarchy. */
    void refresh_activation() {
        std::size_t cursor = 0;
        std::uint64_t id = 0;
        std::uint32_t active = 0;
        while (voxel_runtime_next_activation(token, world, &cursor, &id,
                                             &active) != 0) {
            BehaviorSlot* slot = slot_of(behaviors, id);
            if (slot == nullptr) {
                continue;
            }
            Behavior& behavior = *slot->behavior;
            behavior.active_ = active != 0;
            if (active != 0) {
                behavior.enable();
            } else {
                behavior.disable();
            }
        }
    }

    /**
     * @brief Finds the entity that owns a physics body.
     * @param rigid Rigid body handle, possibly invalid.
     * @param fixed Static body handle, possibly invalid.
     * @return The owning entity, or an invalid handle if neither body is live.
     */
    [[nodiscard]] EntityHandle entity_of(RigidBodyHandle rigid,
                                         StaticBodyHandle fixed) const {
        if (rigid.valid() && scene.has_rigid_body(rigid)) {
            return scene.rigid_body_entity(rigid);
        }
        if (fixed.valid() && scene.has_static_body(fixed)) {
            return scene.static_body_entity(fixed);
        }
        return {};
    }

    /** @brief Gathers this step's physics contacts and voxel body splits into
     * entity-level events. */
    void collect_events() {
        contacts.clear();
        for (const PhysicsContactEvent& source :
             scene.physics().contact_events()) {
            ContactEvent event{};
            event.phase = source.phase;
            event.first = entity_of(source.rigid_a, source.static_a);
            event.second = entity_of(source.rigid_b, source.static_b);
            event.point = source.point;
            event.normal = source.normal;
            event.impulse = source.impulse;
            event.closing_speed = source.closing_speed;
            contacts.push_back(event);
        }
        destructions.clear();
        for (const VoxelBodySplit& split : scene.voxel_body_splits()) {
            destructions.push_back(VoxelDestructionEvent{
                split.source, split.piece, split.body, split.retained_source});
        }
    }

    /**
     * @brief Lists the active subscribers of a channel.
     * @param channel Channel to list.
     * @return Ids of the subscribers in the order they subscribed.
     */
    [[nodiscard]] std::vector<std::uint64_t> listening(Channel channel) const {
        return read_ids(behaviors.size(), [this,
                                           channel](std::uint64_t* output,
                                                    std::size_t capacity) {
            return voxel_runtime_listening(
                token, static_cast<std::uint32_t>(channel), output, capacity);
        });
    }

    /** @brief Delivers the collected animation events to the active animation
     * subscribers. */
    void dispatch_animation_events() {
        for (const std::uint64_t id : listening(Channel::Animation)) {
            BehaviorSlot* slot = slot_of(behaviors, id);
            if (slot == nullptr) {
                continue;
            }
            for (const AnimationEvent& event : animation_events) {
                slot->behavior->animation_event(event);
            }
            for (const AnimationStatusEvent& event : animation_status_events) {
                slot->behavior->animation_status(event);
            }
        }
    }

    /** @brief Delivers the collected contact and destruction events to the
     * active subscribers. */
    void dispatch_events() {
        for (const std::uint64_t id : listening(Channel::Contacts)) {
            BehaviorSlot* slot = slot_of(behaviors, id);
            if (slot == nullptr) {
                continue;
            }
            for (const ContactEvent& event : contacts) {
                slot->behavior->contact(event);
            }
        }
        for (const std::uint64_t id : listening(Channel::Destruction)) {
            BehaviorSlot* slot = slot_of(behaviors, id);
            if (slot == nullptr) {
                continue;
            }
            for (const VoxelDestructionEvent& event : destructions) {
                slot->behavior->voxel_destruction(event);
            }
        }
    }

    /** @brief Tears down and removes the behaviours whose entities are, or
     * descend from, entities queued for destruction. */
    void drop_destroyed() {
        const std::vector<std::uint64_t> doomed =
            read_ids(behaviors.size(), [this](std::uint64_t* output,
                                              std::size_t capacity) {
                return voxel_runtime_doomed(token, world, output, capacity);
            });
        for (const std::uint64_t id : doomed) {
            BehaviorSlot* slot = slot_of(behaviors, id);
            if (slot == nullptr) {
                continue;
            }
            teardown(*slot);
            slot->behavior.reset();
        }
        for (const std::uint64_t id : doomed) {
            voxel_runtime_release(token, id);
        }
        std::erase_if(behaviors, [](const BehaviorSlot& slot) {
            return slot.behavior == nullptr;
        });
    }

    /**
     * @brief Records what became of a spawn request.
     * @param spawn Token of the request.
     * @param state Outcome state.
     * @param root Spawned root, when it succeeded.
     * @param message Failure message.
     */
    void resolve_spawn(std::uint64_t spawn, SpawnWire state, EntityHandle root,
                       std::string_view message) const {
        voxel_runtime_resolve_spawn(token, spawn,
                                    static_cast<std::uint32_t>(state),
                                    to_c(root), message.data(), message.size());
    }
};

SceneRuntime::SceneRuntime(Scene& scene, AssetLibrary& assets,
                           const ComponentRegistry& registry)
    : impl_{std::make_unique<Impl>(scene, assets, registry)} {}

SceneRuntime::~SceneRuntime() {
    impl_->teardown_all();
}

Scene& SceneRuntime::scene() const noexcept {
    return impl_->scene;
}

AssetLibrary& SceneRuntime::assets() const noexcept {
    return impl_->assets;
}

const ComponentRegistry& SceneRuntime::registry() const noexcept {
    return impl_->registry;
}

void SceneRuntime::load(const SceneAsset& asset) {
    unload();
    const std::vector<DocumentDiagnostic> problems =
        validate_document(asset.content, impl_->registry);
    for (const DocumentDiagnostic& problem : problems) {
        impl_->diagnostics.push_back(problem.message);
    }
    if (has_errors(problems)) {
        impl_->error = "the scene did not validate";
        return;
    }
    try {
        const RealizeInput input{impl_->scene, impl_->assets, impl_->registry};
        impl_->realization = realize_scene(input, asset);
        for (const std::string& note : impl_->realization.diagnostics) {
            impl_->diagnostics.push_back(note);
        }
        const std::uint64_t first = impl_->construct(impl_->realization, *this);
        impl_->initialize_from(first);
        impl_->set_flag(Flag::Loaded, true);
        impl_->error.clear();
    } catch (const std::exception& failure) {
        impl_->teardown_all();
        destroy_realization(impl_->scene, impl_->realization);
        impl_->realization = Realization{};
        impl_->set_flag(Flag::Loaded, false);
        impl_->error = failure.what();
    }
}

void SceneRuntime::queue_scene(SceneAsset asset) {
    const std::vector<DocumentDiagnostic> problems =
        validate_document(asset.content, impl_->registry);
    if (has_errors(problems)) {
        impl_->error = "the queued scene did not validate";
        for (const DocumentDiagnostic& problem : problems) {
            impl_->diagnostics.push_back(problem.message);
        }
        return;
    }
    impl_->pending_scene = std::move(asset);
}

void SceneRuntime::unload() {
    impl_->teardown_all();
    for (const Realization& spawned : impl_->spawned) {
        destroy_realization(impl_->scene, spawned);
    }
    impl_->spawned.clear();
    destroy_realization(impl_->scene, impl_->realization);
    impl_->realization = Realization{};
    impl_->set_flag(Flag::Loaded, false);
    impl_->diagnostics.clear();
    impl_->error.clear();
    impl_->contacts.clear();
    impl_->destructions.clear();
    impl_->animation_events.clear();
    impl_->animation_status_events.clear();
    impl_->spawn_requests.clear();
    voxel_runtime_clear_spawns(impl_->token);
}

bool SceneRuntime::loaded() const noexcept {
    return impl_->flag(Flag::Loaded);
}

const std::string& SceneRuntime::error() const noexcept {
    return impl_->error;
}

std::span<const std::string> SceneRuntime::diagnostics() const noexcept {
    return impl_->diagnostics;
}

SpawnToken SceneRuntime::spawn(SpawnRequest request) {
    const std::uint64_t token = voxel_runtime_spawn(impl_->token);
    impl_->spawn_requests.emplace(token, std::move(request));
    return SpawnToken{token};
}

SpawnResult SceneRuntime::spawn_result(SpawnToken token) const {
    std::uint32_t state = 0;
    VoxelRuntimeHandle root{};
    std::string message(spawn_message_capacity, '\0');
    VoxelRuntimeBuffer buffer{reinterpret_cast<std::uint8_t*>(message.data()),
                              message.size(), 0};
    voxel_runtime_spawn_result(impl_->token, token.id, &state, &root, &buffer);
    if (buffer.length > message.size()) {
        message.resize(buffer.length);
        buffer = VoxelRuntimeBuffer{
            reinterpret_cast<std::uint8_t*>(message.data()), message.size(), 0};
        voxel_runtime_spawn_result(impl_->token, token.id, &state, &root,
                                   &buffer);
    }
    message.resize(buffer.length);
    return SpawnResult{static_cast<SpawnState>(state), from_c(root),
                       std::move(message)};
}

void SceneRuntime::queue_destroy(EntityHandle entity) {
    impl_->scene.queue_destroy_entity(entity);
}

void SceneRuntime::fixed_update(const FixedFrameInfo& frame) {
    VOXEL_PROFILE_ZONE("behaviour fixed update");
    const std::vector<std::uint64_t> runnable = impl_->runnable();
    run_behaviors(
        impl_->behaviors, impl_->behavior_zones, runnable,
        [&frame](Behavior& behavior) { behavior.fixed_update(frame); });
}

void SceneRuntime::after_physics_step() {
    impl_->collect_events();
    impl_->dispatch_events();
}

void SceneRuntime::update(const FrameInfo& frame) {
    impl_->refresh_activation();
    impl_->animation_events.clear();
    impl_->animation_status_events.clear();
    if (impl_->flag(Flag::Animating)) {
        impl_->scene.advance_animations(frame.delta_seconds);
        const std::span<const AnimationEvent> fired =
            impl_->scene.animation_events();
        impl_->animation_events.assign(fired.begin(), fired.end());
        const std::span<const AnimationStatusEvent> changes =
            impl_->scene.animation_status_events();
        impl_->animation_status_events.assign(changes.begin(), changes.end());
        impl_->dispatch_animation_events();
    }
    {
        VOXEL_PROFILE_ZONE("behaviour update");
        if (profiling()) {
            profile_counter("scene/behaviours",
                            static_cast<double>(impl_->behaviors.size()));
        }
        const std::vector<std::uint64_t> runnable = impl_->runnable();
        run_behaviors(impl_->behaviors, impl_->behavior_zones, runnable,
                      [&frame](Behavior& behavior) { behavior.update(frame); });
    }
    if (impl_->flag(Flag::PlayingParticles)) {
        impl_->scene.advance_particles(frame.delta_seconds);
    }
}

void SceneRuntime::structural_boundary() {
    std::vector<std::uint64_t> tokens(
        voxel_runtime_pending_spawns(impl_->token));
    tokens.resize(
        voxel_runtime_take_spawns(impl_->token, tokens.data(), tokens.size()));
    std::optional<SceneAsset> replacement;
    replacement.swap(impl_->pending_scene);
    if (profiling()) {
        profile_counter("scene/spawns", static_cast<double>(tokens.size()));
    }

    impl_->drop_destroyed();
    impl_->scene.flush_destroy_queue();

    if (replacement.has_value()) {
        for (const std::uint64_t token : tokens) {
            impl_->resolve_spawn(token, SpawnWire::Failed, {},
                                 "the scene was replaced");
            impl_->spawn_requests.erase(token);
        }
        load(*replacement);
        return;
    }

    for (const std::uint64_t token : tokens) {
        const auto found = impl_->spawn_requests.find(token);
        if (found == impl_->spawn_requests.end()) {
            impl_->resolve_spawn(token, SpawnWire::Failed, {},
                                 "unknown spawn request");
            continue;
        }
        SpawnRequest request = std::move(found->second);
        impl_->spawn_requests.erase(found);
        if (request.parent.valid() &&
            !impl_->scene.has_entity(request.parent)) {
            impl_->resolve_spawn(token, SpawnWire::Failed, {},
                                 "the spawn parent no longer exists");
            continue;
        }
        try {
            PrefabInstanceRecord instance{};
            instance.id = generate_guid();
            instance.name = request.name;
            instance.transform = request.transform;
            instance.prefab = request.prefab;
            instance.overrides = request.overrides;

            RealizeConfig config;
            config.parent = request.parent;
            config.create_root = false;
            const RealizeInput input{impl_->scene, impl_->assets,
                                     impl_->registry};
            EntityDocument holder;
            holder.instances.push_back(instance);
            Realization realized = realize_document(input, holder, config);
            const std::uint64_t first = impl_->construct(realized, *this);
            try {
                impl_->initialize_from(first);
            } catch (...) {
                impl_->discard_from(first);
                throw;
            }
            impl_->resolve_spawn(token, SpawnWire::Succeeded,
                                 realized_entity(realized, {}, instance.id),
                                 {});
            impl_->spawned.push_back(std::move(realized));
        } catch (const std::exception& failure) {
            impl_->resolve_spawn(token, SpawnWire::Failed, {}, failure.what());
        }
    }
    impl_->refresh_activation();
}

Behavior* SceneRuntime::find_behavior(Guid component) const noexcept {
    const std::uint64_t id = voxel_runtime_find_component(
        impl_->token, component.high, component.low);
    const BehaviorSlot* slot = slot_of(impl_->behaviors, id);
    return slot == nullptr ? nullptr : slot->behavior.get();
}

std::vector<Behavior*>
SceneRuntime::find_behaviors(EntityHandle entity, std::string_view type) const {
    const std::vector<std::uint64_t> ids = read_ids(
        impl_->behaviors.size(),
        [this, entity, type](std::uint64_t* output, std::size_t capacity) {
            return voxel_runtime_find(impl_->token, to_c(entity), type.data(),
                                      type.size(), output, capacity);
        });
    std::vector<Behavior*> found;
    for (const std::uint64_t id : ids) {
        if (const BehaviorSlot* slot = slot_of(impl_->behaviors, id)) {
            found.push_back(slot->behavior.get());
        }
    }
    return found;
}

Behavior* SceneRuntime::find_behavior(EntityHandle entity,
                                      std::string_view type) const {
    const std::vector<Behavior*> found = find_behaviors(entity, type);
    if (found.size() > 1) {
        throw std::runtime_error{
            "several " + std::string{type} +
            " behaviours are on this entity; use find_behaviors"};
    }
    return found.empty() ? nullptr : found.front();
}

void SceneRuntime::subscribe_contacts(Behavior& behavior) {
    voxel_runtime_subscribe(impl_->token,
                            static_cast<std::uint32_t>(Channel::Contacts),
                            behavior.slot_);
}

void SceneRuntime::subscribe_voxel_destruction(Behavior& behavior) {
    voxel_runtime_subscribe(impl_->token,
                            static_cast<std::uint32_t>(Channel::Destruction),
                            behavior.slot_);
}

void SceneRuntime::subscribe_animation_events(Behavior& behavior) {
    voxel_runtime_subscribe(impl_->token,
                            static_cast<std::uint32_t>(Channel::Animation),
                            behavior.slot_);
}

void SceneRuntime::set_slot_enabled(std::uint64_t slot, bool enabled) noexcept {
    voxel_runtime_set_enabled(impl_->token, slot, enabled ? 1U : 0U);
}

void SceneRuntime::set_animating(bool animating) noexcept {
    impl_->set_flag(Flag::Animating, animating);
}

bool SceneRuntime::animating() const noexcept {
    return impl_->flag(Flag::Animating);
}

void SceneRuntime::set_playing_particles(bool playing) noexcept {
    impl_->set_flag(Flag::PlayingParticles, playing);
}

bool SceneRuntime::playing_particles() const noexcept {
    return impl_->flag(Flag::PlayingParticles);
}

std::span<const AnimationEvent>
SceneRuntime::animation_events() const noexcept {
    return impl_->animation_events;
}

std::span<const AnimationStatusEvent>
SceneRuntime::animation_status_events() const noexcept {
    return impl_->animation_status_events;
}

std::span<const ContactEvent> SceneRuntime::contacts() const noexcept {
    return impl_->contacts;
}

std::span<const VoxelDestructionEvent>
SceneRuntime::destructions() const noexcept {
    return impl_->destructions;
}

} // namespace voxel
