#include <stdexcept>
#include <utility>
#include <voxel/prefab.hpp>

namespace voxel {

std::int32_t Prefab::find(std::string_view name) const noexcept {
    for (std::size_t index = 0; index < nodes_.size(); ++index) {
        if (nodes_[index].name == name) {
            return static_cast<std::int32_t>(index);
        }
    }
    return -1;
}

std::int32_t Prefab::add_node(PrefabNode node) {
    const auto count = static_cast<std::int32_t>(nodes_.size());
    if (node.parent < -1 || node.parent >= count) {
        throw std::out_of_range{
            "prefab node parent must be -1 or an already added node"};
    }
    nodes_.push_back(std::move(node));
    return count;
}

void Prefab::set_node(std::int32_t index, PrefabNode node) {
    const auto count = static_cast<std::int32_t>(nodes_.size());
    if (index < 0 || index >= count) {
        throw std::out_of_range{"prefab node index is out of range"};
    }
    if (node.parent < -1 || node.parent >= index) {
        throw std::out_of_range{
            "prefab node parent must be -1 or precede the node"};
    }
    nodes_[static_cast<std::size_t>(index)] = std::move(node);
}

void Prefab::clear() noexcept {
    nodes_.clear();
}

Prefab prefab_from_vox(const VoxModel& model, std::string_view file) {
    Prefab prefab;
    PrefabNode root{};
    root.name = "root";
    root.kind = PrefabNodeKind::Group;
    const std::int32_t parent = prefab.add_node(std::move(root));

    const std::span<const VoxObject> objects = model.objects();
    for (const VoxPlacement& placement : model.placements()) {
        if (placement.object < 0 ||
            static_cast<std::size_t>(placement.object) >= objects.size()) {
            continue;
        }
        PrefabNode node{};
        node.name = objects[static_cast<std::size_t>(placement.object)].name;
        node.transform = placement.transform;
        node.parent = parent;
        node.kind = PrefabNodeKind::Vox;
        node.vox.file = std::string{file};
        node.vox.object = node.name;
        node.vox.body = PrefabBodyKind::Static;
        static_cast<void>(prefab.add_node(std::move(node)));
    }
    return prefab;
}

} // namespace voxel
