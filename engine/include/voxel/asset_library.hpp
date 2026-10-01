#pragma once

#include <filesystem>
#include <memory>
#include <string_view>
#include <voxel/animation_clip.hpp>
#include <voxel/asset_meta.hpp>
#include <voxel/audio_clip.hpp>
#include <voxel/audio_resource.hpp>
#include <voxel/particle_effect.hpp>
#include <voxel/property.hpp>
#include <voxel/scene_asset.hpp>
#include <voxel/vox_model.hpp>

namespace voxel {

/** @brief Loads and caches the assets of a project directory. */
class AssetLibrary final {
  public:
    /**
     * @brief Creates a library over an asset root.
     * @param root Asset root directory.
     */
    explicit AssetLibrary(std::filesystem::path root);
    /** @brief Destroys the library. */
    ~AssetLibrary();

    /** @brief Moves a library. */
    AssetLibrary(AssetLibrary&&) noexcept;
    /** @brief Move-assigns a library. */
    AssetLibrary& operator=(AssetLibrary&&) noexcept;
    AssetLibrary(const AssetLibrary&) = delete;
    AssetLibrary& operator=(const AssetLibrary&) = delete;

    /**
     * @brief Returns the asset root.
     * @return Root directory.
     */
    [[nodiscard]] const std::filesystem::path& root() const noexcept;
    /**
     * @brief Returns the asset index for modification.
     * @return The index.
     */
    [[nodiscard]] AssetIndex& index() noexcept;
    /**
     * @brief Returns the asset index.
     * @return The index.
     */
    [[nodiscard]] const AssetIndex& index() const noexcept;
    /** @brief Rescans the root and rebuilds the index. */
    void rescan();

    /**
     * @brief Resolves a reference to a path relative to the root.
     * @param reference Asset reference.
     * @return Relative path; throws when the reference cannot be resolved.
     */
    [[nodiscard]] std::string resolve(const AssetReference& reference) const;

    /**
     * @brief Loads or returns a cached vox model.
     * @param path Path relative to the root.
     * @return The model.
     */
    [[nodiscard]] const VoxModel& vox_model(std::string_view path);
    /**
     * @brief Loads or returns a cached vox model.
     * @param reference Asset reference.
     * @return The model.
     */
    [[nodiscard]] const VoxModel& vox_model(const AssetReference& reference);
    /**
     * @brief Loads or returns a cached prefab.
     * @param path Path relative to the root.
     * @return The prefab.
     */
    [[nodiscard]] const PrefabAsset& prefab(std::string_view path);
    /**
     * @brief Loads or returns a cached prefab.
     * @param reference Asset reference.
     * @return The prefab.
     */
    [[nodiscard]] const PrefabAsset& prefab(const AssetReference& reference);
    /**
     * @brief Loads or returns a cached audio clip.
     * @param path Path relative to the root.
     * @return The clip.
     */
    [[nodiscard]] const AudioClip& audio_clip(std::string_view path);
    /**
     * @brief Loads or returns a cached audio clip.
     * @param reference Asset reference.
     * @return The clip.
     */
    [[nodiscard]] const AudioClip& audio_clip(const AssetReference& reference);
    /**
     * @brief Reads or returns cached audio clip information.
     * @param path Path relative to the root.
     * @return The clip information.
     */
    [[nodiscard]] const AudioClipInfo& audio_clip_info(std::string_view path);
    /**
     * @brief Reads or returns cached audio clip information.
     * @param reference Asset reference.
     * @return The clip information.
     */
    [[nodiscard]] const AudioClipInfo&
    audio_clip_info(const AssetReference& reference);
    /**
     * @brief Loads or returns a cached audio resource.
     * @param path Path relative to the root.
     * @return The resource.
     */
    [[nodiscard]] const AudioResourceAsset&
    audio_resource(std::string_view path);
    /**
     * @brief Loads or returns a cached audio resource.
     * @param reference Asset reference.
     * @return The resource.
     */
    [[nodiscard]] const AudioResourceAsset&
    audio_resource(const AssetReference& reference);
    /**
     * @brief Loads or returns a cached animation clip.
     * @param path Path relative to the root.
     * @return The clip.
     */
    [[nodiscard]] const AnimationClipAsset&
    animation_clip(std::string_view path);
    /**
     * @brief Loads or returns a cached animation clip.
     * @param reference Asset reference.
     * @return The clip.
     */
    [[nodiscard]] const AnimationClipAsset&
    animation_clip(const AssetReference& reference);
    /**
     * @brief Loads or returns a cached particle effect.
     * @param path Path relative to the root.
     * @return The effect.
     */
    [[nodiscard]] const ParticleEffectAsset&
    particle_effect(std::string_view path);
    /**
     * @brief Loads or returns a cached particle effect.
     * @param reference Asset reference.
     * @return The effect.
     */
    [[nodiscard]] const ParticleEffectAsset&
    particle_effect(const AssetReference& reference);

    /**
     * @brief Caches a vox model under a path without reading the disk.
     * @param path Path relative to the root.
     * @param model Model to store.
     */
    void add_vox_model(std::string_view path, VoxModel model);
    /**
     * @brief Caches a prefab under a path.
     * @param path Path relative to the root.
     * @param value Prefab to store.
     */
    void add_prefab(std::string_view path, PrefabAsset value);
    /**
     * @brief Caches an audio clip under a path.
     * @param path Path relative to the root.
     * @param value Clip to store.
     */
    void add_audio_clip(std::string_view path, AudioClip value);
    /**
     * @brief Caches an audio resource under a path.
     * @param path Path relative to the root.
     * @param value Resource to store.
     */
    void add_audio_resource(std::string_view path, AudioResourceAsset value);
    /**
     * @brief Caches an animation clip under a path.
     * @param path Path relative to the root.
     * @param value Clip to store.
     */
    void add_animation_clip(std::string_view path, AnimationClipAsset value);
    /**
     * @brief Caches a particle effect under a path.
     * @param path Path relative to the root.
     * @param value Effect to store.
     */
    void add_particle_effect(std::string_view path, ParticleEffectAsset value);

    /**
     * @brief Drops every cached asset at a path.
     * @param path Path relative to the root.
     */
    void forget(std::string_view path);
    /** @brief Drops every cached asset. */
    void clear() noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
