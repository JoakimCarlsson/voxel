#include "scene/realize_bridge.hpp"

#include <algorithm>
#include <deque>
#include <exception>
#include <optional>
#include <stdexcept>
#include <utility>
#include <voxel/asset_library.hpp>
#include <voxel/component_adapter.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_realization.hpp>

namespace voxel {
namespace {

/**
 * @brief Converts a handle to its C layout.
 * @param handle Handle to convert.
 */
[[nodiscard]] VoxelRealizeHandle to_c(EntityHandle handle) noexcept {
    return VoxelRealizeHandle{handle.index, handle.generation};
}

/**
 * @brief Converts a handle from its C layout.
 * @param handle Handle to convert.
 */
template <class Handle>
[[nodiscard]] Handle from_c(VoxelRealizeHandle handle) noexcept {
    return Handle{handle.index, handle.generation};
}

/** The documents, adapters and scene a Rust realization walk works on. Rust
 * decides the order of every step and asks this state to perform it. */
struct RealizeHost {
    const RealizeInput& input;
    Realization& out;
    const SceneAsset* asset{};
    std::vector<const EntityDocument*> documents;
    std::deque<PrefabInstanceRecord> instances;
    std::optional<EntityRecord> current;
    std::vector<Guid> nodes;
    std::vector<Guid> path;
    std::exception_ptr failure;

    /**
     * @brief Reads the instances a walk recorded under a path.
     * @param io Io whose items hold the path.
     * @return The path.
     */
    [[nodiscard]] static std::vector<Guid> path_of(const VoxelRealizeIo& io) {
        const auto* items = static_cast<const Guid*>(io.items);
        return std::vector<Guid>(items, items + io.item_count);
    }

    /**
     * @brief Returns the effective record kept by the last entity op.
     * @throws std::logic_error When none is kept.
     */
    [[nodiscard]] const EntityRecord& record() const {
        if (!current.has_value()) {
            throw std::logic_error{"no entity record is kept"};
        }
        return *current;
    }

    /**
     * @brief Performs one op the Rust walk asks for.
     * @param op Op to perform.
     * @param io What Rust and the host pass each other.
     * @throws The exception the op threw.
     */
    void perform(VoxelRealizeOp op, VoxelRealizeIo& io) {
        Scene& scene = input.scene;
        switch (op) {
        case VoxelRealizeOp::entity_nodes:
            nodes.clear();
            for (const NodeRef& node : node_order(*documents[io.document])) {
                if (node.kind == NodeKind::Entity) {
                    nodes.push_back(node.id);
                }
            }
            io.items = nodes.data();
            io.item_count = nodes.size();
            break;
        case VoxelRealizeOp::entity: {
            const EntityRecord& source =
                *find_entity(*documents[io.document], io.id);
            const PrefabInstanceRecord* instance =
                io.has_instance != 0U ? &instances[io.instance] : nullptr;
            current = effective_entity(source, instance);
            io.id = current->id;
            io.parent = current->parent;
            io.text = current->name.data();
            io.text_length = current->name.size();
            io.transform = current->transform;
            io.flag = current->active ? 1U : 0U;
            io.groups = static_cast<std::uint32_t>(current->groups.size());
            io.components =
                static_cast<std::uint32_t>(current->components.size());
            break;
        }
        case VoxelRealizeOp::group: {
            const std::string& group = record().groups[io.index];
            io.text = group.data();
            io.text_length = group.size();
            break;
        }
        case VoxelRealizeOp::component: {
            const ComponentRecord& component = record().components[io.index];
            io.component_class =
                !component.enabled
                    ? 0U
                    : (input.registry.find(component.type) == nullptr
                           ? 1U
                           : (input.registry.adapter(component.type) == nullptr
                                  ? 2U
                                  : 3U));
            io.camera = component.type == component_keys::camera ? 1U : 0U;
            io.current =
                io.camera != 0U && property_bool(component, "current", false)
                    ? 1U
                    : 0U;
            io.text = component.type.data();
            io.text_length = component.type.size();
            break;
        }
        case VoxelRealizeOp::has_instance:
            io.flag = find_instance(*documents[io.document], io.id) != nullptr
                          ? 1U
                          : 0U;
            break;
        case VoxelRealizeOp::instance_count:
            io.index = static_cast<std::uint32_t>(
                documents[io.document]->instances.size());
            break;
        case VoxelRealizeOp::instance: {
            const PrefabInstanceRecord& source =
                documents[io.document]->instances[io.index];
            PrefabInstanceRecord nested = source;
            if (io.has_instance != 0U) {
                const PrefabInstanceRecord& enclosing = instances[io.instance];
                if (const PropertyOverride* value = find_override(
                        enclosing, source.id, Guid{}, "transform")) {
                    nested.transform = value->value.transform;
                }
                if (const PropertyOverride* value =
                        find_override(enclosing, source.id, Guid{}, "active")) {
                    nested.active = value->value.boolean;
                }
            }
            instances.push_back(std::move(nested));
            const PrefabInstanceRecord& kept = instances.back();
            io.instance = static_cast<std::uint32_t>(instances.size() - 1);
            io.id = kept.id;
            io.parent = kept.parent;
            io.text = kept.name.data();
            io.text_length = kept.name.size();
            io.transform = kept.transform;
            io.flag = kept.active ? 1U : 0U;
            break;
        }
        case VoxelRealizeOp::prefab: {
            const PrefabAsset& prefab =
                input.assets.prefab(instances[io.instance].prefab);
            documents.push_back(&prefab.content);
            io.document = static_cast<std::uint32_t>(documents.size() - 1);
            break;
        }
        case VoxelRealizeOp::create_entity: {
            EntityConfig config;
            config.name.assign(io.text, io.text_length);
            config.transform = io.transform;
            config.parent = from_c<EntityHandle>(io.entity);
            config.active = io.flag != 0U;
            io.handle = to_c(scene.create_entity(std::move(config)));
            break;
        }
        case VoxelRealizeOp::add_group:
            scene.add_entity_to_group(
                from_c<EntityHandle>(io.entity),
                std::string_view{io.text, io.text_length});
            break;
        case VoxelRealizeOp::create_component: {
            const ComponentRecord& component = record().components[io.index];
            input.registry.adapter(component.type)
                ->create(ComponentContext{scene, input.assets,
                                          from_c<EntityHandle>(io.entity),
                                          record(), component});
            break;
        }
        case VoxelRealizeOp::find_camera: {
            const CameraHandle camera =
                scene.find_camera(from_c<EntityHandle>(io.entity));
            io.handle = VoxelRealizeHandle{camera.index, camera.generation};
            break;
        }
        case VoxelRealizeOp::has_current_camera:
            io.flag = scene.has_camera(scene.current_camera()) ? 1U : 0U;
            break;
        case VoxelRealizeOp::set_current_camera:
            scene.set_current_camera(from_c<CameraHandle>(io.handle));
            break;
        case VoxelRealizeOp::has_entity:
            io.flag =
                scene.has_entity(from_c<EntityHandle>(io.entity)) ? 1U : 0U;
            break;
        case VoxelRealizeOp::destroy_entity:
            scene.destroy_entity(from_c<EntityHandle>(io.entity));
            break;
        case VoxelRealizeOp::push_entity:
            out.entities.push_back(RealizedEntity{
                path_of(io), io.id, from_c<EntityHandle>(io.handle)});
            break;
        case VoxelRealizeOp::push_behavior:
            out.behaviors.push_back(RealizedBehavior{
                path_of(io), io.id, from_c<EntityHandle>(io.handle),
                record().components[io.index]});
            break;
        case VoxelRealizeOp::push_camera:
            out.cameras.push_back(from_c<CameraHandle>(io.handle));
            break;
        case VoxelRealizeOp::push_diagnostic:
            out.diagnostics.emplace_back(io.text, io.text_length);
            break;
        case VoxelRealizeOp::set_root:
            out.root = from_c<EntityHandle>(io.handle);
            break;
        case VoxelRealizeOp::apply_settings: {
            apply_environment(asset->settings.environment, scene.environment());
            scene.audio().set_default_environment(asset->settings.acoustics);
            scene.audio().reset_environment();
            PhysicsSettings physics = asset->settings.physics;
            physics.worker_threads = scene.physics().settings().worker_threads;
            physics.simd_lanes = scene.physics().settings().simd_lanes;
            physics.contact_recycling_enabled =
                scene.physics().settings().contact_recycling_enabled;
            scene.physics().set_settings(physics);
            scene.destruction_settings() = asset->settings.destruction;
            break;
        }
        case VoxelRealizeOp::starting_camera:
            io.id = asset->settings.starting_camera;
            break;
        }
    }

    /**
     * @brief Performs an op for the Rust walk, keeping any exception it throws.
     * @param user The host.
     * @param op Op to perform.
     * @param io What Rust and the host pass each other.
     * @return Zero, or one when the op threw.
     */
    static int thunk(void* user, std::uint32_t op,
                     VoxelRealizeIo* io) noexcept {
        auto& self = *static_cast<RealizeHost*>(user);
        try {
            self.perform(static_cast<VoxelRealizeOp>(op), *io);
            return 0;
        } catch (...) {
            self.failure = std::current_exception();
        }
        return 1;
    }

    /**
     * @brief Throws the exception a failed walk reports.
     * @param status Status the Rust call returned.
     * @throws The exception the host kept, or std::runtime_error.
     */
    void check(int status) {
        if (status == 0) {
            return;
        }
        if (failure != nullptr) {
            std::rethrow_exception(std::exchange(failure, nullptr));
        }
        if (status == voxel_realize_too_deep) {
            throw std::runtime_error{"prefab instances are nested too deeply"};
        }
        throw std::runtime_error{"the realization failed"};
    }
};

} // namespace

Realization realize_document(const RealizeInput& input,
                             const EntityDocument& document,
                             const RealizeConfig& config) {
    Realization result;
    RealizeHost host{input, result};
    host.documents.push_back(&document);
    const VoxelRealizeHost wire{&host, &RealizeHost::thunk};
    const VoxelRealizeConfig settings{config.name.data(),
                                      config.name.size(),
                                      config.transform,
                                      to_c(config.parent),
                                      config.create_root ? 1U : 0U,
                                      config.activate_camera ? 1U : 0U};
    host.check(voxel_scene_realize_document(&wire, &settings));
    return result;
}

Realization realize_scene(const RealizeInput& input, const SceneAsset& asset) {
    Realization result;
    RealizeHost host{input, result};
    host.asset = &asset;
    host.documents.push_back(&asset.content);
    const VoxelRealizeHost wire{&host, &RealizeHost::thunk};
    host.check(voxel_scene_realize_scene(&wire));
    return result;
}

void destroy_realization(Scene& scene, const Realization& realization) {
    if (realization.root.valid() && scene.has_entity(realization.root)) {
        scene.destroy_entity(realization.root);
        return;
    }
    for (const RealizedEntity& entry : realization.entities) {
        if (entry.instances.empty() && scene.has_entity(entry.handle)) {
            scene.destroy_entity(entry.handle);
        }
    }
}

EntityHandle realized_entity(const Realization& realization,
                             std::span<const Guid> instances,
                             Guid entity) noexcept {
    for (const RealizedEntity& entry : realization.entities) {
        if (entry.entity != entity ||
            entry.instances.size() != instances.size()) {
            continue;
        }
        if (std::equal(entry.instances.begin(), entry.instances.end(),
                       instances.begin())) {
            return entry.handle;
        }
    }
    return {};
}

EntityHandle resolve_entity_reference(const Realization& realization,
                                      std::span<const Guid> context,
                                      const EntityReference& reference) {
    std::vector<Guid> path{context.begin(), context.end()};
    path.insert(path.end(), reference.instances.begin(),
                reference.instances.end());
    return realized_entity(realization, path, reference.entity);
}

void attach_voxel_body(Scene& scene, EntityHandle entity,
                       const VoxelBodyConfig& config) {
    if (scene.find_voxel_body(entity).valid()) {
        return;
    }
    std::vector<MaterialId> cells;
    std::vector<Material> palette;
    const VoxelGridHandle existing = scene.find_voxel_grid(entity);
    if (existing.valid()) {
        const VoxelGrid& grid = scene.voxel_grid(existing);
        cells.assign(grid.materials().begin(), grid.materials().end());
        palette.assign(grid.palette().begin(), grid.palette().end());
        scene.destroy_voxel_grid(existing);
    }
    const VoxelBodyHandle body = scene.create_voxel_body(entity, config);
    if (cells.empty()) {
        return;
    }
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(body));
    grid.set_palette(palette);
    grid.set_cells(cells);
}

void detach_voxel_body(Scene& scene, EntityHandle entity) {
    const VoxelBodyHandle body = scene.find_voxel_body(entity);
    if (!body.valid()) {
        return;
    }
    const VoxelGrid& source = scene.voxel_grid(scene.voxel_body_grid(body));
    const GridDims dims = source.dims();
    const std::vector<MaterialId> cells{source.materials().begin(),
                                        source.materials().end()};
    const std::vector<Material> palette{source.palette().begin(),
                                        source.palette().end()};
    scene.destroy_voxel_body(body);
    const VoxelGridHandle grid = scene.create_voxel_grid(entity, dims);
    VoxelGrid& created = scene.voxel_grid(grid);
    created.set_palette(palette);
    created.set_cells(cells);
}

} // namespace voxel
