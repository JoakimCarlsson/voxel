#include "core/profiler.hpp"
#include "scene/runtime_bridge.hpp"
#include "scene/scene_internal.hpp"

#include <algorithm>
#include <exception>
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

#if defined(VOXEL_PROFILER_TRACY)
#include <tracy/Tracy.hpp>
#endif

namespace voxel {
namespace {

/** Event channels a behaviour can subscribe to; mirrors the Rust runtime. */
enum class Channel : std::uint8_t { Contacts, Destruction, Animation };

/** Runtime flags kept in Rust; mirrors the Rust runtime. */
enum class Flag : std::uint8_t { Loaded, Animating, PlayingParticles };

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
};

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

} // namespace

/** State of a scene runtime: the loaded realization, the behaviours, event
 * queues and spawn payloads. Order, activity, subscriptions, spawn tokens and
 * flags live in the Rust runtime named by `token`, which also decides the order
 * of every step and asks this state to perform it. */
struct SceneRuntime::Impl {
    Scene& scene;
    AssetLibrary& assets;
    const ComponentRegistry& registry;
    SceneRuntime& owner;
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

    const SceneAsset* staged{};
    std::optional<SceneAsset> held;
    std::optional<SceneAsset> candidate;
    std::size_t depth{};
    std::optional<SpawnRequest> taking;
    std::optional<Realization> spawn_realized;
    const FrameInfo* frame{};
    const FixedFrameInfo* fixed{};
    std::exception_ptr failure;
    std::string failure_message;
#if defined(VOXEL_PROFILER_TRACY)
    std::optional<tracy::ScopedZone> zone;
#endif

    /**
     * @brief Creates the state for a scene.
     * @param owner_in Runtime that the behaviours report as theirs.
     * @param scene_in Scene the runtime drives.
     * @param assets_in Library assets are loaded from.
     * @param registry_in Registry of component types and behaviour factories.
     * @throws std::runtime_error If the Rust runtime cannot be created.
     */
    Impl(SceneRuntime& owner_in, Scene& scene_in, AssetLibrary& assets_in,
         const ComponentRegistry& registry_in)
        : scene{scene_in}, assets{assets_in}, registry{registry_in},
          owner{owner_in}, token{voxel_runtime_create()},
          world{entity_world_token(scene_in)} {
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

    /** Stages what a driver call works on, and restores what the call that
     * encloses it had staged when it ends: a behaviour may start a driver call
     * of its own from inside a step. */
    struct Stage {
        Impl& impl;
        const SceneAsset* staged;
        const FrameInfo* frame;
        const FixedFrameInfo* fixed;

        /**
         * @brief Stages the asset and frame a driver call works on.
         * @param owner State the call drives.
         * @param asset Scene asset the call loads or queues, if any.
         * @param frame_in Frame the call updates with, if any.
         * @param fixed_in Fixed step the call updates with, if any.
         */
        Stage(Impl& owner, const SceneAsset* asset, const FrameInfo* frame_in,
              const FixedFrameInfo* fixed_in)
            : impl{owner}, staged{owner.staged}, frame{owner.frame},
              fixed{owner.fixed} {
            ++impl.depth;
            impl.staged = asset;
            if (frame_in != nullptr) {
                impl.frame = frame_in;
            }
            if (fixed_in != nullptr) {
                impl.fixed = fixed_in;
            }
        }

        Stage(const Stage&) = delete;
        Stage& operator=(const Stage&) = delete;

        ~Stage() {
            impl.staged = staged;
            impl.frame = frame;
            impl.fixed = fixed;
            if (--impl.depth == 0) {
                impl.held.reset();
                impl.candidate.reset();
                impl.taking.reset();
            }
        }
    };

    /**
     * @brief Runs a step of the Rust behaviour driver against this state and
     * rethrows the exception the host kept when the step failed.
     * @param step Entry point of the driver.
     * @param asset Scene asset the step loads or queues, if any.
     * @param frame_in Frame the step updates with, if any.
     * @param fixed_in Fixed step the step updates with, if any.
     * @throws The exception a behaviour or the scene threw during the step.
     * @throws std::runtime_error If the driver itself failed.
     */
    template <typename Step>
    void drive(Step step, const SceneAsset* asset = nullptr,
               const FrameInfo* frame_in = nullptr,
               const FixedFrameInfo* fixed_in = nullptr) {
        const Stage stage{*this, asset, frame_in, fixed_in};
        const VoxelSceneHost host{this, &Impl::perform_thunk};
        const int status = step(token, world, &host);
        if (status == 0) {
            return;
        }
        if (failure != nullptr) {
            std::rethrow_exception(std::exchange(failure, nullptr));
        }
        throw std::runtime_error{"the scene runtime failed"};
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
     * @brief Disables, when active, and destroys a behaviour.
     * @param slot Slot of the behaviour; the slot itself stays in the list.
     */
    static void teardown(BehaviorSlot& slot) {
        Behavior& behavior = *slot.behavior;
        if (behavior.active_) {
            behavior.active_ = false;
            behavior.disable();
        }
        behavior.destroy();
    }

    /**
     * @brief Constructs the behaviours of a realization, applies their authored
     * properties and validates them. Missing factories and unresolved
     * references are recorded as diagnostics.
     * @param local Realization whose behaviours are constructed.
     * @return Id of the first behaviour added, or the largest id when none was.
     * @throws std::runtime_error If a behaviour rejects its authored data.
     */
    [[nodiscard]] std::uint64_t construct(const Realization& local) {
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
                             sources[index]->record.type});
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

        std::string failure_text;
        for (std::size_t index = first; index < behaviors.size(); ++index) {
            if (!behaviors[index].behavior->validate(failure_text)) {
                throw std::runtime_error{
                    behaviors[index].type +
                    " rejected its authored data: " + failure_text};
            }
        }
        return first < behaviors.size()
                   ? behaviors[first].id
                   : std::numeric_limits<std::uint64_t>::max();
    }

    /**
     * @brief Finds the entity that owns a physics body.
     * @param rigid Rigid body handle, possibly invalid.
     * @param fixed_body Static body handle, possibly invalid.
     * @return The owning entity, or an invalid handle if neither body is live.
     */
    [[nodiscard]] EntityHandle entity_of(RigidBodyHandle rigid,
                                         StaticBodyHandle fixed_body) const {
        if (rigid.valid() && scene.has_rigid_body(rigid)) {
            return scene.rigid_body_entity(rigid);
        }
        if (fixed_body.valid() && scene.has_static_body(fixed_body)) {
            return scene.static_body_entity(fixed_body);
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
     * @brief Realizes the prefab a spawn request names and constructs its
     * behaviours.
     * @param request Request taken from the queue.
     * @param io Receives the first behaviour's id and the spawned root.
     * @throws std::exception When the prefab cannot be realized or a behaviour
     * rejects its data.
     */
    void realize_spawn(const SpawnRequest& request, VoxelSceneIo& io) {
        PrefabInstanceRecord instance{};
        instance.id = generate_guid();
        instance.name = request.name;
        instance.transform = request.transform;
        instance.prefab = request.prefab;
        instance.overrides = request.overrides;

        RealizeConfig config;
        config.parent = request.parent;
        config.create_root = false;
        const RealizeInput input{scene, assets, registry};
        EntityDocument holder;
        holder.instances.push_back(instance);
        Realization realized = realize_document(input, holder, config);
        io.id = construct(realized);
        io.root = to_c(realized_entity(realized, {}, instance.id));
        spawn_realized = std::move(realized);
    }

    /**
     * @brief Records the problems found in a document as diagnostics.
     * @param problems Problems to record.
     */
    void record_problems(const std::vector<DocumentDiagnostic>& problems) {
        for (const DocumentDiagnostic& problem : problems) {
            diagnostics.push_back(problem.message);
        }
    }

    /**
     * @brief Performs a call on the behaviour a slot id names.
     * @param id Slot id of the behaviour.
     * @param call Call to make on the behaviour.
     */
    template <typename Call> void call_behavior(std::uint64_t id, Call call) {
        BehaviorSlot* slot = slot_of(behaviors, id);
        if (slot != nullptr && slot->behavior != nullptr) {
            call(*slot);
        }
    }

    /**
     * @brief Opens the host's own profiler zone around a behaviour step.
     * @param which 0 for the fixed update, 1 for the update.
     */
    void begin_zone([[maybe_unused]] std::uint32_t which) {
#if defined(VOXEL_PROFILER_TRACY)
        static constexpr tracy::SourceLocationData fixed_location{
            "behaviour fixed update", "fixed_update", __FILE__,
            static_cast<std::uint32_t>(__LINE__), 0};
        static constexpr tracy::SourceLocationData update_location{
            "behaviour update", "update", __FILE__,
            static_cast<std::uint32_t>(__LINE__), 0};
        zone.emplace(which == 0 ? &fixed_location : &update_location, -1, true);
#endif
    }

    /** @brief Closes the host's own profiler zone. */
    void end_zone() {
#if defined(VOXEL_PROFILER_TRACY)
        zone.reset();
#endif
    }

    /**
     * @brief Performs one op the Rust driver asks for.
     * @param op Op to perform.
     * @param io What the driver and the host pass each other.
     * @throws The exception the op threw.
     */
    void perform(VoxelSceneOp op, VoxelSceneIo& io) {
        switch (op) {
        case VoxelSceneOp::initialize:
            call_behavior(io.id, [](BehaviorSlot& slot) {
                slot.behavior->initialized_ = true;
                slot.behavior->initialize();
            });
            break;
        case VoxelSceneOp::enable:
            call_behavior(io.id, [](BehaviorSlot& slot) {
                slot.behavior->active_ = true;
                slot.behavior->enable();
            });
            break;
        case VoxelSceneOp::disable:
            call_behavior(io.id, [](BehaviorSlot& slot) {
                slot.behavior->active_ = false;
                slot.behavior->disable();
            });
            break;
        case VoxelSceneOp::teardown:
            call_behavior(io.id, [](BehaviorSlot& slot) { teardown(slot); });
            break;
        case VoxelSceneOp::drop:
            if (BehaviorSlot* slot = slot_of(behaviors, io.id)) {
                slot->behavior.reset();
            }
            break;
        case VoxelSceneOp::fixed_update:
            call_behavior(io.id, [this](BehaviorSlot& slot) {
                slot.behavior->fixed_update(*fixed);
            });
            break;
        case VoxelSceneOp::update:
            call_behavior(io.id, [this](BehaviorSlot& slot) {
                slot.behavior->update(*frame);
            });
            break;
        case VoxelSceneOp::contact:
            call_behavior(io.id, [this, &io](BehaviorSlot& slot) {
                slot.behavior->contact(contacts[io.index]);
            });
            break;
        case VoxelSceneOp::destruction:
            call_behavior(io.id, [this, &io](BehaviorSlot& slot) {
                slot.behavior->voxel_destruction(destructions[io.index]);
            });
            break;
        case VoxelSceneOp::animation_event:
            call_behavior(io.id, [this, &io](BehaviorSlot& slot) {
                slot.behavior->animation_event(animation_events[io.index]);
            });
            break;
        case VoxelSceneOp::animation_status:
            call_behavior(io.id, [this, &io](BehaviorSlot& slot) {
                slot.behavior->animation_status(
                    animation_status_events[io.index]);
            });
            break;
        case VoxelSceneOp::zone_begin:
            begin_zone(io.index);
            break;
        case VoxelSceneOp::zone_end:
            end_zone();
            break;
        case VoxelSceneOp::sweep:
            std::erase_if(behaviors, [](const BehaviorSlot& slot) {
                return slot.behavior == nullptr;
            });
            break;
        case VoxelSceneOp::clear_objects:
            behaviors.clear();
            break;
        case VoxelSceneOp::advance_animations: {
            scene.advance_animations(frame->delta_seconds);
            const std::span<const AnimationEvent> fired =
                scene.animation_events();
            animation_events.assign(fired.begin(), fired.end());
            const std::span<const AnimationStatusEvent> changes =
                scene.animation_status_events();
            animation_status_events.assign(changes.begin(), changes.end());
            io.first = static_cast<std::uint32_t>(animation_events.size());
            io.second =
                static_cast<std::uint32_t>(animation_status_events.size());
            break;
        }
        case VoxelSceneOp::advance_particles:
            scene.advance_particles(frame->delta_seconds);
            break;
        case VoxelSceneOp::collect_events:
            collect_events();
            io.first = static_cast<std::uint32_t>(contacts.size());
            io.second = static_cast<std::uint32_t>(destructions.size());
            break;
        case VoxelSceneOp::clear_animation_events:
            animation_events.clear();
            animation_status_events.clear();
            break;
        case VoxelSceneOp::flush_destroy_queue:
            scene.flush_destroy_queue();
            break;
        case VoxelSceneOp::take_replacement:
            held.reset();
            held.swap(pending_scene);
            staged = held.has_value() ? &*held : nullptr;
            io.flag = held.has_value() ? 1U : 0U;
            break;
        case VoxelSceneOp::forget_spawn:
            spawn_requests.erase(io.id);
            break;
        case VoxelSceneOp::begin_spawn: {
            spawn_realized.reset();
            const auto found = spawn_requests.find(io.id);
            if (found == spawn_requests.end()) {
                io.flag = 0;
                break;
            }
            taking = std::move(found->second);
            spawn_requests.erase(found);
            io.flag =
                taking->parent.valid() && !scene.has_entity(taking->parent)
                    ? 1U
                    : 2U;
            break;
        }
        case VoxelSceneOp::realize_spawn:
            if (taking.has_value()) {
                realize_spawn(*taking, io);
            }
            break;
        case VoxelSceneOp::commit_spawn:
            if (spawn_realized.has_value()) {
                spawned.push_back(std::move(*spawn_realized));
                spawn_realized.reset();
            }
            break;
        case VoxelSceneOp::validate_staged: {
            const std::vector<DocumentDiagnostic> problems =
                validate_document(staged->content, registry);
            const bool failed = has_errors(problems);
            if (io.flag == 0U || failed) {
                record_problems(problems);
            }
            io.flag = failed ? 1U : 0U;
            break;
        }
        case VoxelSceneOp::store_queued:
            pending_scene = std::move(candidate);
            candidate.reset();
            staged = nullptr;
            break;
        case VoxelSceneOp::realize_staged: {
            const RealizeInput input{scene, assets, registry};
            realization = realize_scene(input, *staged);
            for (const std::string& note : realization.diagnostics) {
                diagnostics.push_back(note);
            }
            break;
        }
        case VoxelSceneOp::construct:
            io.id = construct(realization);
            break;
        case VoxelSceneOp::destroy_realization:
            destroy_realization(scene, realization);
            realization = Realization{};
            break;
        case VoxelSceneOp::unload_scene:
            for (const Realization& each : spawned) {
                destroy_realization(scene, each);
            }
            spawned.clear();
            destroy_realization(scene, realization);
            realization = Realization{};
            break;
        case VoxelSceneOp::clear_state:
            diagnostics.clear();
            error.clear();
            contacts.clear();
            destructions.clear();
            animation_events.clear();
            animation_status_events.clear();
            spawn_requests.clear();
            break;
        case VoxelSceneOp::set_error:
            error.assign(io.text, io.text_length);
            break;
        case VoxelSceneOp::handled:
            failure = nullptr;
            break;
        }
    }

    /**
     * @brief Performs an op for the Rust driver, keeping any exception it
     * throws.
     * @param user The state, as the host's user pointer.
     * @param op Op to perform.
     * @param io What the driver and the host pass each other.
     * @return Zero, or one when the op threw.
     */
    static int perform_thunk(void* user, std::uint32_t op,
                             VoxelSceneIo* io) noexcept {
        auto& self = *static_cast<Impl*>(user);
        try {
            self.perform(static_cast<VoxelSceneOp>(op), *io);
            return 0;
        } catch (const std::exception& thrown) {
            self.failure = std::current_exception();
            self.failure_message = thrown.what();
            io->failure = 1;
            io->text = self.failure_message.data();
            io->text_length = self.failure_message.size();
        } catch (...) {
            self.failure = std::current_exception();
            io->failure = 2;
        }
        return 1;
    }
};

SceneRuntime::SceneRuntime(Scene& scene, AssetLibrary& assets,
                           const ComponentRegistry& registry)
    : impl_{std::make_unique<Impl>(*this, scene, assets, registry)} {}

SceneRuntime::~SceneRuntime() {
    try {
        impl_->drive(voxel_scene_teardown);
    } catch (...) {
        impl_->behaviors.clear();
    }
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
    impl_->drive(voxel_scene_load, &asset);
}

void SceneRuntime::queue_scene(SceneAsset asset) {
    impl_->candidate = std::move(asset);
    impl_->drive(voxel_scene_queue, &*impl_->candidate);
}

void SceneRuntime::unload() {
    impl_->drive(voxel_scene_unload);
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
    impl_->drive(voxel_scene_fixed_update, nullptr, nullptr, &frame);
}

void SceneRuntime::after_physics_step() {
    impl_->drive(voxel_scene_after_physics_step);
}

void SceneRuntime::update(const FrameInfo& frame) {
    impl_->drive(voxel_scene_update, nullptr, &frame);
}

void SceneRuntime::structural_boundary() {
    impl_->drive(voxel_scene_structural_boundary);
}

Behavior* SceneRuntime::find_behavior(Guid component) const noexcept {
    const std::uint64_t id = voxel_runtime_find_component(
        impl_->token, component.high, component.low);
    const BehaviorSlot* slot = slot_of(impl_->behaviors, id);
    return slot == nullptr ? nullptr : slot->behavior.get();
}

std::vector<Behavior*>
SceneRuntime::find_behaviors(EntityHandle entity, std::string_view type) const {
    std::vector<std::uint64_t> ids(impl_->behaviors.size());
    const std::size_t count =
        voxel_runtime_find(impl_->token, to_c(entity), type.data(), type.size(),
                           ids.data(), ids.size());
    if (count > ids.size()) {
        ids.resize(count);
        voxel_runtime_find(impl_->token, to_c(entity), type.data(), type.size(),
                           ids.data(), ids.size());
    }
    ids.resize(count);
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
