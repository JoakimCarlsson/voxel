#include "core/profiler.hpp"
#include "core/profiling.hpp"

#include <algorithm>
#include <optional>
#include <stdexcept>
#include <utility>
#include <voxel/app.hpp>
#include <voxel/asset_library.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_realization.hpp>
#include <voxel/scene_runtime.hpp>

namespace voxel {
namespace {

/** One live behaviour with the component it was created from and its lifecycle
 * state. */
struct BehaviorSlot {
    std::unique_ptr<Behavior> behavior;
    Guid component{};
    EntityHandle entity{};
    std::string type;
    bool initialized{false};
    std::uint32_t profile_name{};
};

/** Pairs a profiler name with the profiler zone accumulating that behaviour
 * type's time. */
using BehaviorZone = std::pair<std::uint32_t, std::int32_t>;

template <typename Active, typename Call>
/**
 * @brief Calls a function on every initialized behaviour that passes a filter,
 * accumulating profiler time per behaviour type.
 * @param slots Behaviours in execution order.
 * @param zones Scratch list of profiler zones, reused between calls.
 * @param active Predicate that selects the behaviours to call.
 * @param call Function invoked with each selected behaviour.
 */
void run_behaviors(std::vector<BehaviorSlot>& slots,
                   std::vector<BehaviorZone>& zones, Active&& active,
                   Call&& call) {
    FrameProfiler* profiler = recording_profiler();
    if (profiler == nullptr) {
        for (BehaviorSlot& slot : slots) {
            if (slot.initialized && active(*slot.behavior)) {
                call(*slot.behavior);
            }
        }
        return;
    }
    zones.clear();
    for (BehaviorSlot& slot : slots) {
        if (!slot.initialized || !active(*slot.behavior)) {
            continue;
        }
        const auto found =
            std::ranges::find(zones, slot.profile_name, &BehaviorZone::first);
        std::int32_t zone = -1;
        if (found == zones.end()) {
            zone = profiler->begin_zone(slot.profile_name);
            profiler->end_zone(zone);
            zones.emplace_back(slot.profile_name, zone);
        } else {
            zone = found->second;
        }
        profiler->resume_zone(zone);
        const double begin = profiler->now_ms();
        call(*slot.behavior);
        profiler->suspend_zone(zone, profiler->now_ms() - begin);
    }
}

/**
 * @brief Orders behaviour slots by entity index, entity generation and
 * component id.
 * @param a First slot.
 * @param b Second slot.
 */
[[nodiscard]] bool before(const BehaviorSlot& a, const BehaviorSlot& b) {
    if (a.entity.index != b.entity.index) {
        return a.entity.index < b.entity.index;
    }
    if (a.entity.generation != b.entity.generation) {
        return a.entity.generation < b.entity.generation;
    }
    return a.component < b.component;
}

} // namespace

/** State of a scene runtime: the loaded realization, behaviours, event queues
 * and pending structural changes. */
struct SceneRuntime::Impl {
    Scene& scene;
    AssetLibrary& assets;
    const ComponentRegistry& registry;

    Realization realization;
    bool loaded{false};
    std::string error;
    std::vector<std::string> diagnostics;
    std::vector<BehaviorSlot> behaviors;
    std::vector<Behavior*> contact_subscribers;
    std::vector<Behavior*> destruction_subscribers;
    std::vector<Behavior*> animation_subscribers;
    std::vector<ContactEvent> contacts;
    std::vector<VoxelDestructionEvent> destructions;
    std::vector<AnimationEvent> animation_events;
    std::vector<AnimationStatusEvent> animation_status_events;
    bool animating{true};
    bool playing_particles{true};
    std::vector<std::pair<std::uint64_t, SpawnRequest>> pending_spawns;
    std::vector<std::pair<std::uint64_t, SpawnResult>> spawn_results;
    std::vector<Realization> spawned;
    std::optional<SceneAsset> pending_scene;
    std::uint64_t next_token{1};
    std::vector<BehaviorZone> behavior_zones;

    /**
     * @brief Creates the state for a scene.
     * @param scene_in Scene the runtime drives.
     * @param assets_in Library assets are loaded from.
     * @param registry_in Registry of component types and behaviour factories.
     */
    Impl(Scene& scene_in, AssetLibrary& assets_in,
         const ComponentRegistry& registry_in)
        : scene{scene_in}, assets{assets_in}, registry{registry_in} {}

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
     * @brief Removes a behaviour from every event subscriber list.
     * @param behavior Behaviour to remove.
     */
    void forget(Behavior* behavior) {
        std::erase(contact_subscribers, behavior);
        std::erase(destruction_subscribers, behavior);
        std::erase(animation_subscribers, behavior);
    }

    /**
     * @brief Disables, destroys and unsubscribes a behaviour.
     * @param slot Slot of the behaviour; the slot itself stays in the list.
     */
    void teardown(BehaviorSlot& slot) {
        Behavior& behavior = *slot.behavior;
        if (behavior.active_) {
            behavior.active_ = false;
            behavior.disable();
        }
        behavior.destroy();
        forget(&behavior);
    }

    /** @brief Tears down every behaviour in reverse creation order and clears
     * the behaviours and subscribers. */
    void teardown_all() {
        for (auto slot = behaviors.rbegin(); slot != behaviors.rend(); ++slot) {
            teardown(*slot);
        }
        behaviors.clear();
        contact_subscribers.clear();
        destruction_subscribers.clear();
        animation_subscribers.clear();
    }

    /**
     * @brief Constructs the behaviours of a realization, applies their authored
     * properties and validates them. Missing factories and unresolved
     * references are recorded as diagnostics.
     * @param local Realization whose behaviours are constructed.
     * @param owner Runtime that the behaviours report as theirs.
     * @return Index in the behaviour list of the first behaviour added.
     * @throws std::runtime_error If a behaviour rejects its authored data.
     */
    [[nodiscard]] std::size_t construct(const Realization& local,
                                        SceneRuntime& owner) {
        const std::size_t first = behaviors.size();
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
            behaviors.push_back(
                BehaviorSlot{std::move(behavior), created.record.id,
                             created.handle, created.record.type, false,
                             intern_profile_name(created.record.type)});
        }
        std::sort(behaviors.begin() + static_cast<std::ptrdiff_t>(first),
                  behaviors.end(), before);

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
        return first;
    }

    /**
     * @brief Initializes the behaviours from an index onward, then refreshes
     * activation.
     * @param first Index of the first behaviour to initialize.
     */
    void initialize_from(std::size_t first) {
        for (std::size_t index = first; index < behaviors.size(); ++index) {
            behaviors[index].behavior->initialized_ = true;
            behaviors[index].initialized = true;
            behaviors[index].behavior->initialize();
        }
        refresh_activation();
    }

    /**
     * @brief Tears down and removes the behaviours from an index onward.
     * @param first Index of the first behaviour to discard.
     */
    void discard_from(std::size_t first) {
        while (behaviors.size() > first) {
            teardown(behaviors.back());
            behaviors.pop_back();
        }
    }

    /** @brief Enables or disables each initialized behaviour to match its
     * enabled flag and its entity's activity in the hierarchy. */
    void refresh_activation() {
        for (BehaviorSlot& slot : behaviors) {
            if (!slot.initialized) {
                continue;
            }
            Behavior& behavior = *slot.behavior;
            const bool wanted =
                behavior.enabled_ && scene.has_entity(slot.entity) &&
                scene.is_entity_active_in_hierarchy(slot.entity);
            if (wanted == behavior.active_) {
                continue;
            }
            behavior.active_ = wanted;
            if (wanted) {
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

    /** @brief Delivers the collected animation events to the active animation
     * subscribers. */
    void dispatch_animation_events() {
        const std::vector<Behavior*> targets = animation_subscribers;
        for (Behavior* behavior : targets) {
            if (!behavior->active_) {
                continue;
            }
            for (const AnimationEvent& event : animation_events) {
                behavior->animation_event(event);
            }
            for (const AnimationStatusEvent& event : animation_status_events) {
                behavior->animation_status(event);
            }
        }
    }

    /** @brief Delivers the collected contact and destruction events to the
     * active subscribers. */
    void dispatch_events() {
        const std::vector<Behavior*> contact_targets = contact_subscribers;
        for (Behavior* behavior : contact_targets) {
            if (!behavior->active_) {
                continue;
            }
            for (const ContactEvent& event : contacts) {
                behavior->contact(event);
            }
        }
        const std::vector<Behavior*> destruction_targets =
            destruction_subscribers;
        for (Behavior* behavior : destruction_targets) {
            if (!behavior->active_) {
                continue;
            }
            for (const VoxelDestructionEvent& event : destructions) {
                behavior->voxel_destruction(event);
            }
        }
    }

    /** @brief Tears down and removes the behaviours whose entities are, or
     * descend from, entities queued for destruction. */
    void drop_destroyed() {
        const std::span<const EntityHandle> queued =
            scene.queued_destroy_entities();
        std::vector<EntityHandle> doomed;
        for (const EntityHandle entity : queued) {
            for (const EntityHandle member : scene.entities()) {
                if (member == entity) {
                    doomed.push_back(member);
                }
            }
        }
        for (auto slot = behaviors.rbegin(); slot != behaviors.rend(); ++slot) {
            const bool dying =
                !scene.has_entity(slot->entity) ||
                std::ranges::any_of(doomed, [&slot, this](EntityHandle root) {
                    EntityHandle current = slot->entity;
                    while (current.valid() && scene.has_entity(current)) {
                        if (current == root) {
                            return true;
                        }
                        current = scene.entity(current).parent();
                    }
                    return false;
                });
            if (dying) {
                teardown(*slot);
                slot->behavior.reset();
            }
        }
        std::erase_if(behaviors, [](const BehaviorSlot& slot) {
            return slot.behavior == nullptr;
        });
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
        const std::size_t first = impl_->construct(impl_->realization, *this);
        impl_->initialize_from(first);
        impl_->loaded = true;
        impl_->error.clear();
    } catch (const std::exception& failure) {
        impl_->teardown_all();
        destroy_realization(impl_->scene, impl_->realization);
        impl_->realization = Realization{};
        impl_->loaded = false;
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
    impl_->loaded = false;
    impl_->diagnostics.clear();
    impl_->error.clear();
    impl_->contacts.clear();
    impl_->destructions.clear();
    impl_->animation_events.clear();
    impl_->animation_status_events.clear();
    impl_->pending_spawns.clear();
    impl_->spawn_results.clear();
}

bool SceneRuntime::loaded() const noexcept {
    return impl_->loaded;
}

const std::string& SceneRuntime::error() const noexcept {
    return impl_->error;
}

std::span<const std::string> SceneRuntime::diagnostics() const noexcept {
    return impl_->diagnostics;
}

SpawnToken SceneRuntime::spawn(SpawnRequest request) {
    const std::uint64_t token = impl_->next_token++;
    impl_->pending_spawns.emplace_back(token, std::move(request));
    impl_->spawn_results.emplace_back(token, SpawnResult{});
    return SpawnToken{token};
}

SpawnResult SceneRuntime::spawn_result(SpawnToken token) const {
    for (const std::pair<std::uint64_t, SpawnResult>& result :
         impl_->spawn_results) {
        if (result.first == token.id) {
            return result.second;
        }
    }
    return SpawnResult{SpawnState::Failed, {}, "unknown spawn request"};
}

void SceneRuntime::queue_destroy(EntityHandle entity) {
    impl_->scene.queue_destroy_entity(entity);
}

void SceneRuntime::fixed_update(const FixedFrameInfo& frame) {
    VOXEL_PROFILE_ZONE("behaviour fixed update");
    run_behaviors(
        impl_->behaviors, impl_->behavior_zones,
        [](const Behavior& behavior) { return behavior.active_; },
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
    if (impl_->animating) {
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
        run_behaviors(
            impl_->behaviors, impl_->behavior_zones,
            [](const Behavior& behavior) { return behavior.active_; },
            [&frame](Behavior& behavior) { behavior.update(frame); });
    }
    if (impl_->playing_particles) {
        impl_->scene.advance_particles(frame.delta_seconds);
    }
}

void SceneRuntime::structural_boundary() {
    std::vector<std::pair<std::uint64_t, SpawnRequest>> requests;
    requests.swap(impl_->pending_spawns);
    std::optional<SceneAsset> replacement;
    replacement.swap(impl_->pending_scene);
    if (profiling()) {
        profile_counter("scene/spawns", static_cast<double>(requests.size()));
    }

    impl_->drop_destroyed();
    impl_->scene.flush_destroy_queue();

    if (replacement.has_value()) {
        for (const std::pair<std::uint64_t, SpawnRequest>& request : requests) {
            for (std::pair<std::uint64_t, SpawnResult>& result :
                 impl_->spawn_results) {
                if (result.first == request.first) {
                    result.second = SpawnResult{
                        SpawnState::Failed, {}, "the scene was replaced"};
                }
            }
        }
        load(*replacement);
        return;
    }

    for (std::pair<std::uint64_t, SpawnRequest>& request : requests) {
        SpawnResult outcome{};
        if (request.second.parent.valid() &&
            !impl_->scene.has_entity(request.second.parent)) {
            outcome = SpawnResult{
                SpawnState::Failed, {}, "the spawn parent no longer exists"};
        } else {
            try {
                PrefabInstanceRecord instance{};
                instance.id = generate_guid();
                instance.name = request.second.name;
                instance.transform = request.second.transform;
                instance.prefab = request.second.prefab;
                instance.overrides = request.second.overrides;

                RealizeConfig config;
                config.parent = request.second.parent;
                config.create_root = false;
                const RealizeInput input{impl_->scene, impl_->assets,
                                         impl_->registry};
                EntityDocument holder;
                holder.instances.push_back(instance);
                Realization realized = realize_document(input, holder, config);
                const std::size_t first = impl_->construct(realized, *this);
                try {
                    impl_->initialize_from(first);
                } catch (...) {
                    impl_->discard_from(first);
                    throw;
                }
                outcome =
                    SpawnResult{SpawnState::Succeeded,
                                realized_entity(realized, {}, instance.id),
                                {}};
                impl_->spawned.push_back(std::move(realized));
            } catch (const std::exception& failure) {
                outcome = SpawnResult{SpawnState::Failed, {}, failure.what()};
            }
        }
        for (std::pair<std::uint64_t, SpawnResult>& result :
             impl_->spawn_results) {
            if (result.first == request.first) {
                result.second = outcome;
            }
        }
    }
    impl_->refresh_activation();
}

Behavior* SceneRuntime::find_behavior(Guid component) const noexcept {
    for (const BehaviorSlot& slot : impl_->behaviors) {
        if (slot.component == component) {
            return slot.behavior.get();
        }
    }
    return nullptr;
}

Behavior* SceneRuntime::find_behavior(EntityHandle entity,
                                      std::string_view type) const {
    Behavior* found = nullptr;
    for (const BehaviorSlot& slot : impl_->behaviors) {
        if (slot.entity != entity || slot.type != type) {
            continue;
        }
        if (found != nullptr) {
            throw std::runtime_error{
                "several " + std::string{type} +
                " behaviours are on this entity; use find_behaviors"};
        }
        found = slot.behavior.get();
    }
    return found;
}

std::vector<Behavior*>
SceneRuntime::find_behaviors(EntityHandle entity, std::string_view type) const {
    std::vector<Behavior*> found;
    for (const BehaviorSlot& slot : impl_->behaviors) {
        if (slot.entity == entity && slot.type == type) {
            found.push_back(slot.behavior.get());
        }
    }
    return found;
}

void SceneRuntime::subscribe_contacts(Behavior& behavior) {
    if (std::ranges::find(impl_->contact_subscribers, &behavior) ==
        impl_->contact_subscribers.end()) {
        impl_->contact_subscribers.push_back(&behavior);
    }
}

void SceneRuntime::subscribe_voxel_destruction(Behavior& behavior) {
    if (std::ranges::find(impl_->destruction_subscribers, &behavior) ==
        impl_->destruction_subscribers.end()) {
        impl_->destruction_subscribers.push_back(&behavior);
    }
}

void SceneRuntime::subscribe_animation_events(Behavior& behavior) {
    if (std::ranges::find(impl_->animation_subscribers, &behavior) ==
        impl_->animation_subscribers.end()) {
        impl_->animation_subscribers.push_back(&behavior);
    }
}

void SceneRuntime::set_animating(bool animating) noexcept {
    impl_->animating = animating;
}

bool SceneRuntime::animating() const noexcept {
    return impl_->animating;
}

void SceneRuntime::set_playing_particles(bool playing) noexcept {
    impl_->playing_particles = playing;
}

bool SceneRuntime::playing_particles() const noexcept {
    return impl_->playing_particles;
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
