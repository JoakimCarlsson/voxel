#include "assets/asset_bridge.hpp"

#include <algorithm>
#include <cstdint>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/document_file.hpp>

namespace voxel {

namespace {

/** Bytes of the buffer that receives a failure message. */
constexpr std::size_t message_capacity = 256;

/** Kind codes of the Rust cache; mirror `AssetKind` in `cache.rs`. */
enum class CacheKind : std::uint8_t {
    VoxModel = 0,
    Prefab = 1,
    AudioClip = 2,
    AudioResource = 3,
    AnimationClip = 4,
    ParticleEffect = 5,
    AudioInfo = 6,
};

/** A cache key and the slot that holds its asset, when one does. */
struct SlotLookup {
    std::string key;
    std::optional<std::uint32_t> slot;
};

/** A cache key and the slot that now holds its asset. */
struct SlotClaim {
    std::string key;
    std::uint32_t slot;
};

/**
 * @brief Throws the exception a failed asset call stands for.
 * @param status Failure status.
 * @param message Description buffer the call filled.
 * @param text Storage behind message.
 * @throws std::invalid_argument For an invalid path, std::runtime_error
 * otherwise.
 */
[[noreturn]] void raise(std::int32_t status, const VoxelAssetBuffer& message,
                        std::string text) {
    text.resize(std::min(message.length, text.size()));
    if (status == voxel_asset_invalid_argument) {
        throw std::invalid_argument{text};
    }
    throw std::runtime_error{text.empty() ? "asset cache call failed" : text};
}

/**
 * @brief Calls a slot function of the Rust cache and normalises the path.
 * @param call The voxel_asset_cache_find or voxel_asset_cache_claim function.
 * @param cache Cache token.
 * @param kind Asset kind.
 * @param path Asset path.
 * @return The normalised key and the slot, empty on a miss.
 * @throws std::invalid_argument If the path is empty or contains "..".
 */
template <typename Call>
[[nodiscard]] SlotLookup slot_call(Call call, std::uint64_t cache,
                                   CacheKind kind, std::string_view path) {
    SlotLookup result;
    result.key.assign(path.size(), '\0');
    std::string text(message_capacity, '\0');
    VoxelAssetBuffer key{reinterpret_cast<std::uint8_t*>(result.key.data()),
                         result.key.size(), 0};
    VoxelAssetBuffer error{reinterpret_cast<std::uint8_t*>(text.data()),
                           text.size(), 0};
    std::uint32_t slot = voxel_asset_no_slot;
    const std::int32_t status =
        call(cache, static_cast<std::uint32_t>(kind),
             reinterpret_cast<const std::uint8_t*>(path.data()), path.size(),
             &key, &slot, &error);
    if (status != voxel_asset_ok && status != voxel_asset_missing) {
        raise(status, error, std::move(text));
    }
    result.key.resize(key.length);
    if (status == voxel_asset_ok) {
        result.slot = slot;
    }
    return result;
}

/** Owns a token of the Rust cache and closes it. */
class CacheToken final {
  public:
    /** @brief Creates a cache. */
    CacheToken() : value_{voxel_asset_cache_create()} {}
    /** @brief Closes the cache. */
    ~CacheToken() {
        voxel_asset_cache_close(value_);
    }
    CacheToken(const CacheToken&) = delete;
    CacheToken& operator=(const CacheToken&) = delete;

    /**
     * @brief Returns the token.
     * @return The cache token.
     */
    [[nodiscard]] std::uint64_t value() const noexcept {
        return value_;
    }

  private:
    std::uint64_t value_;
};

/**
 * Holds the values of one asset kind in the slots the Rust cache hands out.
 * Each value lives on the heap, so a reference stays valid while its slot
 * changes hands.
 */
template <typename T> class SlotStore final {
  public:
    /**
     * @brief Returns the value in a slot.
     * @param slot Slot from the Rust cache.
     * @return The value.
     */
    [[nodiscard]] T& at(std::uint32_t slot) const {
        return *values_.at(slot);
    }
    /**
     * @brief Stores a value in a slot, replacing what it held.
     * @param slot Slot from the Rust cache.
     * @param value Value to store.
     * @return The stored value.
     */
    T& put(std::uint32_t slot, T value) {
        if (slot >= values_.size()) {
            values_.resize(static_cast<std::size_t>(slot) + 1);
        }
        values_[slot] = std::make_unique<T>(std::move(value));
        return *values_[slot];
    }
    /**
     * @brief Drops the value in a slot.
     * @param slot Slot from the Rust cache; ignored when out of range.
     */
    void drop(std::uint32_t slot) noexcept {
        if (slot < values_.size()) {
            values_[slot].reset();
        }
    }
    /** @brief Drops every value. */
    void clear() noexcept {
        values_.clear();
    }

  private:
    std::vector<std::unique_ptr<T>> values_;
};

} // namespace

/**
 * Holds the asset index, the Rust cache that tracks which path is cached in
 * which slot, and the loaded assets of each kind in those slots.
 */
struct AssetLibrary::Impl {
    AssetIndex index;
    CacheToken cache;
    SlotStore<VoxModel> vox_models;
    SlotStore<PrefabAsset> prefabs;
    SlotStore<AudioClip> audio_clips;
    SlotStore<AudioResourceAsset> audio_resources;
    SlotStore<AnimationClipAsset> animation_clips;
    SlotStore<ParticleEffectAsset> particle_effects;
    SlotStore<AudioClipInfo> audio_infos;

    /**
     * @brief Looks up a cached asset.
     * @param kind Asset kind.
     * @param path Asset path.
     * @return The key and the slot, empty on a miss.
     */
    [[nodiscard]] SlotLookup find(CacheKind kind, std::string_view path) const {
        return slot_call(voxel_asset_cache_find, cache.value(), kind, path);
    }
    /**
     * @brief Gives an asset a slot.
     * @param kind Asset kind.
     * @param path Asset path.
     * @return The key and the slot.
     */
    [[nodiscard]] SlotClaim claim(CacheKind kind, std::string_view path) const {
        SlotLookup claimed =
            slot_call(voxel_asset_cache_claim, cache.value(), kind, path);
        if (!claimed.slot) {
            throw std::runtime_error{"asset cache gave no slot"};
        }
        return {std::move(claimed.key), *claimed.slot};
    }
    /**
     * @brief Returns a cached asset, loading it on a miss.
     * @param kind Asset kind.
     * @param store Where the kind's assets live.
     * @param path Asset path.
     * @param load Reads the asset from a path under the root.
     * @return The asset.
     */
    template <typename T, typename Load>
    [[nodiscard]] const T& cached(CacheKind kind, SlotStore<T>& store,
                                  std::string_view path, Load load) {
        const SlotLookup known = find(kind, path);
        if (known.slot) {
            return store.at(*known.slot);
        }
        T loaded = load(index.root() / known.key);
        return store.put(claim(kind, known.key).slot, std::move(loaded));
    }
    /**
     * @brief Stores an asset under a path without reading the disk.
     * @param kind Asset kind.
     * @param store Where the kind's assets live.
     * @param path Asset path.
     * @param value Asset to store.
     * @return The key the asset is cached under.
     */
    template <typename T>
    std::string put(CacheKind kind, SlotStore<T>& store, std::string_view path,
                    T value) {
        const SlotClaim claimed = claim(kind, path);
        store.put(claimed.slot, std::move(value));
        return claimed.key;
    }
    /**
     * @brief Marks a key as loading.
     * @param key Normalised key.
     * @return False when it already was.
     */
    [[nodiscard]] bool begin_load(const std::string& key) const {
        return voxel_asset_cache_begin_load(
                   cache.value(),
                   reinterpret_cast<const std::uint8_t*>(key.data()),
                   key.size()) != 0;
    }
    /**
     * @brief Marks a key as no longer loading.
     * @param key Normalised key.
     */
    void end_load(const std::string& key) const {
        voxel_asset_cache_end_load(
            cache.value(), reinterpret_cast<const std::uint8_t*>(key.data()),
            key.size());
    }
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
    std::uint32_t slots[voxel_asset_kind_count];
    std::fill(std::begin(slots), std::end(slots), voxel_asset_no_slot);
    voxel_asset_cache_forget(impl_->cache.value(),
                             reinterpret_cast<const std::uint8_t*>(path.data()),
                             path.size(), slots);
    impl_->vox_models.drop(slots[static_cast<int>(CacheKind::VoxModel)]);
    impl_->prefabs.drop(slots[static_cast<int>(CacheKind::Prefab)]);
    impl_->audio_clips.drop(slots[static_cast<int>(CacheKind::AudioClip)]);
    impl_->audio_resources.drop(
        slots[static_cast<int>(CacheKind::AudioResource)]);
    impl_->animation_clips.drop(
        slots[static_cast<int>(CacheKind::AnimationClip)]);
    impl_->particle_effects.drop(
        slots[static_cast<int>(CacheKind::ParticleEffect)]);
    impl_->audio_infos.drop(slots[static_cast<int>(CacheKind::AudioInfo)]);
}

std::string AssetLibrary::resolve(const AssetReference& reference) const {
    const std::string found = reference.asset.valid()
                                  ? impl_->index.path_for(reference.asset)
                                  : std::string{};
    const auto* last_known =
        reinterpret_cast<const std::uint8_t*>(reference.last_known_path.data());
    const auto* found_bytes =
        reinterpret_cast<const std::uint8_t*>(found.data());
    std::string path(found.size(), '\0');
    std::string text(message_capacity, '\0');
    VoxelAssetBuffer output{reinterpret_cast<std::uint8_t*>(path.data()),
                            path.size(), 0};
    VoxelAssetBuffer error{reinterpret_cast<std::uint8_t*>(text.data()),
                           text.size(), 0};
    const std::int32_t status =
        voxel_asset_resolve(reference.asset.high, reference.asset.low,
                            last_known, reference.last_known_path.size(),
                            found_bytes, found.size(), &output, &error);
    if (status != voxel_asset_ok) {
        raise(status, error, std::move(text));
    }
    path.resize(output.length);
    return path;
}

const VoxModel& AssetLibrary::vox_model(std::string_view path) {
    return impl_->cached(
        CacheKind::VoxModel, impl_->vox_models, path,
        [](const std::filesystem::path& file) { return load_vox_model(file); });
}

const VoxModel& AssetLibrary::vox_model(const AssetReference& reference) {
    return vox_model(resolve(reference));
}

const PrefabAsset& AssetLibrary::prefab(std::string_view path) {
    const SlotLookup known = impl_->find(CacheKind::Prefab, path);
    if (known.slot) {
        return impl_->prefabs.at(*known.slot);
    }
    const std::string& key = known.key;
    if (!impl_->begin_load(key)) {
        throw std::runtime_error{"prefab " + key + " instances itself"};
    }
    try {
        PrefabAsset loaded;
        if (key.ends_with(".ui")) {
            UiAsset document = load_ui(root() / key);
            loaded.id = document.id;
            loaded.content = std::move(document.content);
        } else {
            loaded = load_prefab(root() / key);
        }
        for (const PrefabInstanceRecord& instance : loaded.content.instances) {
            static_cast<void>(prefab(instance.prefab));
        }
        const SlotClaim claimed = impl_->claim(CacheKind::Prefab, key);
        const PrefabAsset& result =
            impl_->prefabs.put(claimed.slot, std::move(loaded));
        impl_->end_load(key);
        return result;
    } catch (...) {
        impl_->end_load(key);
        throw;
    }
}

const PrefabAsset& AssetLibrary::prefab(const AssetReference& reference) {
    return prefab(resolve(reference));
}

const AudioClip& AssetLibrary::audio_clip(std::string_view path) {
    return impl_->cached(CacheKind::AudioClip, impl_->audio_clips, path,
                         [](const std::filesystem::path& file) {
                             return load_audio_clip(file);
                         });
}

const AudioClip& AssetLibrary::audio_clip(const AssetReference& reference) {
    return audio_clip(resolve(reference));
}

const AudioClipInfo& AssetLibrary::audio_clip_info(std::string_view path) {
    const SlotLookup known = impl_->find(CacheKind::AudioInfo, path);
    if (known.slot) {
        return impl_->audio_infos.at(*known.slot);
    }
    const SlotLookup clip = impl_->find(CacheKind::AudioClip, known.key);
    const AudioClipInfo info = clip.slot
                                   ? impl_->audio_clips.at(*clip.slot).info()
                                   : read_audio_clip_info(root() / known.key);
    return impl_->audio_infos.put(
        impl_->claim(CacheKind::AudioInfo, known.key).slot, info);
}

const AudioClipInfo&
AssetLibrary::audio_clip_info(const AssetReference& reference) {
    return audio_clip_info(resolve(reference));
}

const AudioResourceAsset& AssetLibrary::audio_resource(std::string_view path) {
    return impl_->cached(CacheKind::AudioResource, impl_->audio_resources, path,
                         [](const std::filesystem::path& file) {
                             return load_audio_resource(file);
                         });
}

const AudioResourceAsset&
AssetLibrary::audio_resource(const AssetReference& reference) {
    return audio_resource(resolve(reference));
}

const AnimationClipAsset& AssetLibrary::animation_clip(std::string_view path) {
    return impl_->cached(CacheKind::AnimationClip, impl_->animation_clips, path,
                         [](const std::filesystem::path& file) {
                             return load_animation_clip(file);
                         });
}

const AnimationClipAsset&
AssetLibrary::animation_clip(const AssetReference& reference) {
    return animation_clip(resolve(reference));
}

const ParticleEffectAsset&
AssetLibrary::particle_effect(std::string_view path) {
    return impl_->cached(CacheKind::ParticleEffect, impl_->particle_effects,
                         path, [](const std::filesystem::path& file) {
                             return load_particle_effect(file);
                         });
}

const ParticleEffectAsset&
AssetLibrary::particle_effect(const AssetReference& reference) {
    return particle_effect(resolve(reference));
}

void AssetLibrary::add_vox_model(std::string_view path, VoxModel model) {
    impl_->put(CacheKind::VoxModel, impl_->vox_models, path, std::move(model));
}

void AssetLibrary::add_prefab(std::string_view path, PrefabAsset value) {
    const SlotClaim claimed = impl_->claim(CacheKind::Prefab, path);
    if (value.id.valid()) {
        impl_->index.add(value.id, claimed.key);
    }
    impl_->prefabs.put(claimed.slot, std::move(value));
}

void AssetLibrary::add_audio_clip(std::string_view path, AudioClip value) {
    const SlotClaim claimed = impl_->claim(CacheKind::AudioClip, path);
    impl_->audio_infos.put(impl_->claim(CacheKind::AudioInfo, claimed.key).slot,
                           value.info());
    impl_->audio_clips.put(claimed.slot, std::move(value));
}

void AssetLibrary::add_audio_resource(std::string_view path,
                                      AudioResourceAsset value) {
    const SlotClaim claimed = impl_->claim(CacheKind::AudioResource, path);
    if (value.id.valid()) {
        impl_->index.add(value.id, claimed.key);
    }
    impl_->audio_resources.put(claimed.slot, std::move(value));
}

void AssetLibrary::add_animation_clip(std::string_view path,
                                      AnimationClipAsset value) {
    const SlotClaim claimed = impl_->claim(CacheKind::AnimationClip, path);
    if (value.id.valid()) {
        impl_->index.add(value.id, claimed.key);
    }
    impl_->animation_clips.put(claimed.slot, std::move(value));
}

void AssetLibrary::add_particle_effect(std::string_view path,
                                       ParticleEffectAsset value) {
    const SlotClaim claimed = impl_->claim(CacheKind::ParticleEffect, path);
    if (value.id.valid()) {
        impl_->index.add(value.id, claimed.key);
    }
    impl_->particle_effects.put(claimed.slot, std::move(value));
}

void AssetLibrary::clear() noexcept {
    voxel_asset_cache_clear(impl_->cache.value());
    impl_->vox_models.clear();
    impl_->prefabs.clear();
    impl_->audio_clips.clear();
    impl_->audio_resources.clear();
    impl_->animation_clips.clear();
    impl_->particle_effects.clear();
    impl_->audio_infos.clear();
}

} // namespace voxel
