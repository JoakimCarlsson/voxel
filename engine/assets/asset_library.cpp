#include <memory>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <voxel/asset_library.hpp>
#include <voxel/prefab_file.hpp>

namespace voxel {

namespace {

[[nodiscard]] std::string normalized(std::string_view path) {
    std::string result;
    result.reserve(path.size());
    for (const char character : path) {
        result.push_back(character == '\\' ? '/' : character);
    }
    while (!result.empty() && result.front() == '/') {
        result.erase(result.begin());
    }
    if (result.empty()) {
        throw std::invalid_argument{"asset path is empty"};
    }
    if (result.find("..") != std::string::npos) {
        throw std::invalid_argument{"asset path must stay inside the root"};
    }
    return result;
}

} // namespace

struct AssetLibrary::Impl {
    std::filesystem::path root;
    std::unordered_map<std::string, std::unique_ptr<VoxModel>> vox_models;
    std::unordered_map<std::string, std::unique_ptr<Prefab>> prefabs;
    std::unordered_set<std::string> loading;
};

AssetLibrary::AssetLibrary(std::filesystem::path root)
    : impl_{std::make_unique<Impl>()} {
    impl_->root = std::move(root);
}

AssetLibrary::~AssetLibrary() = default;

AssetLibrary::AssetLibrary(AssetLibrary&&) noexcept = default;

AssetLibrary& AssetLibrary::operator=(AssetLibrary&&) noexcept = default;

const std::filesystem::path& AssetLibrary::root() const noexcept {
    return impl_->root;
}

const VoxModel& AssetLibrary::vox_model(std::string_view path) {
    const std::string key = normalized(path);
    const auto known = impl_->vox_models.find(key);
    if (known != impl_->vox_models.end()) {
        return *known->second;
    }
    auto loaded = std::make_unique<VoxModel>(load_vox_model(impl_->root / key));
    const VoxModel& result = *loaded;
    impl_->vox_models.emplace(key, std::move(loaded));
    return result;
}

const Prefab& AssetLibrary::prefab(std::string_view path) {
    const std::string key = normalized(path);
    const auto known = impl_->prefabs.find(key);
    if (known != impl_->prefabs.end()) {
        return *known->second;
    }
    if (!impl_->loading.insert(key).second) {
        throw std::runtime_error{"prefab " + key + " instances itself"};
    }
    try {
        auto loaded = std::make_unique<Prefab>(load_prefab(impl_->root / key));
        for (const PrefabNode& node : loaded->nodes()) {
            if (node.kind == PrefabNodeKind::Instance &&
                !node.instance.empty()) {
                static_cast<void>(prefab(node.instance));
            }
        }
        const Prefab& result = *loaded;
        impl_->prefabs.emplace(key, std::move(loaded));
        impl_->loading.erase(key);
        return result;
    } catch (...) {
        impl_->loading.erase(key);
        throw;
    }
}

void AssetLibrary::add_vox_model(std::string_view path, VoxModel model) {
    const std::string key = normalized(path);
    impl_->vox_models.insert_or_assign(
        key, std::make_unique<VoxModel>(std::move(model)));
}

void AssetLibrary::add_prefab(std::string_view path, Prefab value) {
    const std::string key = normalized(path);
    impl_->prefabs.insert_or_assign(key,
                                    std::make_unique<Prefab>(std::move(value)));
}

void AssetLibrary::clear() noexcept {
    impl_->vox_models.clear();
    impl_->prefabs.clear();
    impl_->loading.clear();
}

} // namespace voxel
