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

class AssetLibrary final {
  public:
    explicit AssetLibrary(std::filesystem::path root);
    ~AssetLibrary();

    AssetLibrary(AssetLibrary&&) noexcept;
    AssetLibrary& operator=(AssetLibrary&&) noexcept;
    AssetLibrary(const AssetLibrary&) = delete;
    AssetLibrary& operator=(const AssetLibrary&) = delete;

    [[nodiscard]] const std::filesystem::path& root() const noexcept;
    [[nodiscard]] AssetIndex& index() noexcept;
    [[nodiscard]] const AssetIndex& index() const noexcept;
    void rescan();

    [[nodiscard]] std::string resolve(const AssetReference& reference) const;

    [[nodiscard]] const VoxModel& vox_model(std::string_view path);
    [[nodiscard]] const VoxModel& vox_model(const AssetReference& reference);
    [[nodiscard]] const PrefabAsset& prefab(std::string_view path);
    [[nodiscard]] const PrefabAsset& prefab(const AssetReference& reference);
    [[nodiscard]] const AudioClip& audio_clip(std::string_view path);
    [[nodiscard]] const AudioClip& audio_clip(const AssetReference& reference);
    [[nodiscard]] const AudioClipInfo& audio_clip_info(std::string_view path);
    [[nodiscard]] const AudioClipInfo&
    audio_clip_info(const AssetReference& reference);
    [[nodiscard]] const AudioResourceAsset&
    audio_resource(std::string_view path);
    [[nodiscard]] const AudioResourceAsset&
    audio_resource(const AssetReference& reference);
    [[nodiscard]] const AnimationClipAsset&
    animation_clip(std::string_view path);
    [[nodiscard]] const AnimationClipAsset&
    animation_clip(const AssetReference& reference);
    [[nodiscard]] const ParticleEffectAsset&
    particle_effect(std::string_view path);
    [[nodiscard]] const ParticleEffectAsset&
    particle_effect(const AssetReference& reference);

    void add_vox_model(std::string_view path, VoxModel model);
    void add_prefab(std::string_view path, PrefabAsset value);
    void add_audio_clip(std::string_view path, AudioClip value);
    void add_audio_resource(std::string_view path, AudioResourceAsset value);
    void add_animation_clip(std::string_view path, AnimationClipAsset value);
    void add_particle_effect(std::string_view path, ParticleEffectAsset value);

    void forget(std::string_view path);
    void clear() noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
