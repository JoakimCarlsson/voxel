#include <memory>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <voxel/asset_library.hpp>
#include <voxel/document_file.hpp>

namespace voxel {

namespace {

/**
 * @brief Converts an asset path into a cache key relative to the root.
 * @param path Asset path; backslashes become slashes and leading slashes are
 * removed.
 * @return The normalised key.
 * @throws std::invalid_argument If the path is empty or contains "..".
 */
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

/**
 * Holds the asset index and one cache of loaded assets per asset kind, keyed by
 * normalised path.
 */
struct AssetLibrary::Impl {
    AssetIndex index;
    std::unordered_map<std::string, std::unique_ptr<VoxModel>> vox_models;
    std::unordered_map<std::string, std::unique_ptr<PrefabAsset>> prefabs;
    std::unordered_map<std::string, std::unique_ptr<AudioClip>> audio_clips;
    std::unordered_map<std::string, std::unique_ptr<AudioResourceAsset>>
        audio_resources;
    std::unordered_map<std::string, std::unique_ptr<AnimationClipAsset>>
        animation_clips;
    std::unordered_map<std::string, std::unique_ptr<ParticleEffectAsset>>
        particle_effects;
    std::unordered_map<std::string, AudioClipInfo> audio_infos;
    std::unordered_set<std::string> loading;
};

AssetLibrary::AssetLibrary(std::filesystem::path root)
    : impl_{std::make_unique<Impl>()} {
    impl_->index.set_root(std::move(root));
    impl_->index.scan();
}

AssetLibrary::~AssetLibrary() = default;

AssetLibrary::AssetLibrary(AssetLibrary&&) noexcept = default;

AssetLibrary& AssetLibrary::operator=(AssetLibrary&&) noexcept = default;

const std::filesystem::path& AssetLibrary::root() const noexcept {
    return impl_->index.root();
}

AssetIndex& AssetLibrary::index() noexcept {
    return impl_->index;
}

const AssetIndex& AssetLibrary::index() const noexcept {
    return impl_->index;
}

void AssetLibrary::rescan() {
    impl_->index.scan();
}

void AssetLibrary::forget(std::string_view path) {
    std::string key;
    try {
        key = normalized(path);
    } catch (const std::invalid_argument&) {
        return;
    }
    impl_->vox_models.erase(key);
    impl_->prefabs.erase(key);
    impl_->audio_clips.erase(key);
    impl_->audio_resources.erase(key);
    impl_->animation_clips.erase(key);
    impl_->particle_effects.erase(key);
    impl_->audio_infos.erase(key);
}

std::string AssetLibrary::resolve(const AssetReference& reference) const {
    if (!reference.asset.valid()) {
        throw std::runtime_error{"asset reference " +
                                 (reference.last_known_path.empty()
                                      ? std::string{"(empty)"}
                                      : reference.last_known_path) +
                                 " has no asset identifier"};
    }
    std::string path = impl_->index.path_for(reference.asset);
    if (path.empty()) {
        throw std::runtime_error{
            "no asset with identifier " + to_string(reference.asset) +
            (reference.last_known_path.empty()
                 ? std::string{}
                 : " (last known as " + reference.last_known_path + ")")};
    }
    return path;
}

const VoxModel& AssetLibrary::vox_model(std::string_view path) {
    const std::string key = normalized(path);
    const auto known = impl_->vox_models.find(key);
    if (known != impl_->vox_models.end()) {
        return *known->second;
    }
    auto loaded = std::make_unique<VoxModel>(load_vox_model(root() / key));
    const VoxModel& result = *loaded;
    impl_->vox_models.emplace(key, std::move(loaded));
    return result;
}

const VoxModel& AssetLibrary::vox_model(const AssetReference& reference) {
    return vox_model(resolve(reference));
}

const PrefabAsset& AssetLibrary::prefab(std::string_view path) {
    const std::string key = normalized(path);
    const auto known = impl_->prefabs.find(key);
    if (known != impl_->prefabs.end()) {
        return *known->second;
    }
    if (!impl_->loading.insert(key).second) {
        throw std::runtime_error{"prefab " + key + " instances itself"};
    }
    try {
        auto loaded = std::make_unique<PrefabAsset>();
        if (key.ends_with(".ui")) {
            UiAsset document = load_ui(root() / key);
            loaded->id = document.id;
            loaded->content = std::move(document.content);
        } else {
            *loaded = load_prefab(root() / key);
        }
        for (const PrefabInstanceRecord& instance : loaded->content.instances) {
            static_cast<void>(prefab(instance.prefab));
        }
        const PrefabAsset& result = *loaded;
        impl_->prefabs.emplace(key, std::move(loaded));
        impl_->loading.erase(key);
        return result;
    } catch (...) {
        impl_->loading.erase(key);
        throw;
    }
}

const PrefabAsset& AssetLibrary::prefab(const AssetReference& reference) {
    return prefab(resolve(reference));
}

const AudioClip& AssetLibrary::audio_clip(std::string_view path) {
    const std::string key = normalized(path);
    const auto known = impl_->audio_clips.find(key);
    if (known != impl_->audio_clips.end()) {
        return *known->second;
    }
    auto loaded = std::make_unique<AudioClip>(load_audio_clip(root() / key));
    const AudioClip& result = *loaded;
    impl_->audio_clips.emplace(key, std::move(loaded));
    return result;
}

const AudioClip& AssetLibrary::audio_clip(const AssetReference& reference) {
    return audio_clip(resolve(reference));
}

const AudioClipInfo& AssetLibrary::audio_clip_info(std::string_view path) {
    const std::string key = normalized(path);
    const auto known = impl_->audio_infos.find(key);
    if (known != impl_->audio_infos.end()) {
        return known->second;
    }
    const auto cached = impl_->audio_clips.find(key);
    const AudioClipInfo info = cached != impl_->audio_clips.end()
                                   ? cached->second->info()
                                   : read_audio_clip_info(root() / key);
    return impl_->audio_infos.emplace(key, info).first->second;
}

const AudioClipInfo&
AssetLibrary::audio_clip_info(const AssetReference& reference) {
    return audio_clip_info(resolve(reference));
}

const AudioResourceAsset& AssetLibrary::audio_resource(std::string_view path) {
    const std::string key = normalized(path);
    const auto known = impl_->audio_resources.find(key);
    if (known != impl_->audio_resources.end()) {
        return *known->second;
    }
    auto loaded =
        std::make_unique<AudioResourceAsset>(load_audio_resource(root() / key));
    const AudioResourceAsset& result = *loaded;
    impl_->audio_resources.emplace(key, std::move(loaded));
    return result;
}

const AudioResourceAsset&
AssetLibrary::audio_resource(const AssetReference& reference) {
    return audio_resource(resolve(reference));
}

const AnimationClipAsset& AssetLibrary::animation_clip(std::string_view path) {
    const std::string key = normalized(path);
    const auto known = impl_->animation_clips.find(key);
    if (known != impl_->animation_clips.end()) {
        return *known->second;
    }
    auto loaded =
        std::make_unique<AnimationClipAsset>(load_animation_clip(root() / key));
    const AnimationClipAsset& result = *loaded;
    impl_->animation_clips.emplace(key, std::move(loaded));
    return result;
}

const AnimationClipAsset&
AssetLibrary::animation_clip(const AssetReference& reference) {
    return animation_clip(resolve(reference));
}

const ParticleEffectAsset&
AssetLibrary::particle_effect(std::string_view path) {
    const std::string key = normalized(path);
    const auto known = impl_->particle_effects.find(key);
    if (known != impl_->particle_effects.end()) {
        return *known->second;
    }
    auto loaded = std::make_unique<ParticleEffectAsset>(
        load_particle_effect(root() / key));
    const ParticleEffectAsset& result = *loaded;
    impl_->particle_effects.emplace(key, std::move(loaded));
    return result;
}

const ParticleEffectAsset&
AssetLibrary::particle_effect(const AssetReference& reference) {
    return particle_effect(resolve(reference));
}

void AssetLibrary::add_vox_model(std::string_view path, VoxModel model) {
    const std::string key = normalized(path);
    impl_->vox_models.insert_or_assign(
        key, std::make_unique<VoxModel>(std::move(model)));
}

void AssetLibrary::add_prefab(std::string_view path, PrefabAsset value) {
    const std::string key = normalized(path);
    if (value.id.valid()) {
        impl_->index.add(value.id, key);
    }
    impl_->prefabs.insert_or_assign(
        key, std::make_unique<PrefabAsset>(std::move(value)));
}

void AssetLibrary::add_audio_clip(std::string_view path, AudioClip value) {
    const std::string key = normalized(path);
    impl_->audio_infos.insert_or_assign(key, value.info());
    impl_->audio_clips.insert_or_assign(
        key, std::make_unique<AudioClip>(std::move(value)));
}

void AssetLibrary::add_audio_resource(std::string_view path,
                                      AudioResourceAsset value) {
    const std::string key = normalized(path);
    if (value.id.valid()) {
        impl_->index.add(value.id, key);
    }
    impl_->audio_resources.insert_or_assign(
        key, std::make_unique<AudioResourceAsset>(std::move(value)));
}

void AssetLibrary::add_animation_clip(std::string_view path,
                                      AnimationClipAsset value) {
    const std::string key = normalized(path);
    if (value.id.valid()) {
        impl_->index.add(value.id, key);
    }
    impl_->animation_clips.insert_or_assign(
        key, std::make_unique<AnimationClipAsset>(std::move(value)));
}

void AssetLibrary::add_particle_effect(std::string_view path,
                                       ParticleEffectAsset value) {
    const std::string key = normalized(path);
    if (value.id.valid()) {
        impl_->index.add(value.id, key);
    }
    impl_->particle_effects.insert_or_assign(
        key, std::make_unique<ParticleEffectAsset>(std::move(value)));
}

void AssetLibrary::clear() noexcept {
    impl_->vox_models.clear();
    impl_->prefabs.clear();
    impl_->audio_clips.clear();
    impl_->audio_resources.clear();
    impl_->animation_clips.clear();
    impl_->particle_effects.clear();
    impl_->audio_infos.clear();
    impl_->loading.clear();
}

} // namespace voxel
