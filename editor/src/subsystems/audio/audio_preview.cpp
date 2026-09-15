#include "subsystems/audio/audio_preview.hpp"

#include "app/console_log.hpp"
#include "app/editor_context.hpp"

#include <exception>
#include <utility>
#include <voxel/asset_library.hpp>
#include <voxel/scene_audio.hpp>

namespace voxel::editor {

AudioPreview::AudioPreview() = default;

AudioPreview::~AudioPreview() = default;

AudioWorld* AudioPreview::world() {
    if (world_ == nullptr) {
        AudioWorldConfig config;
        config.backend = AudioBackendKind::Device;
        config.voice_budget = 8;
        world_ = std::make_unique<AudioWorld>(config);
        diagnostic_ = world_->diagnostic();
        source_handle_ = world_->create_source();
        world_->source(source_handle_).set_spatial(false);
        static_cast<void>(world_->create_listener());
    }
    return world_.get();
}

void AudioPreview::play(EditorContext& context, std::string_view relative) {
    const Guid asset = context.assets.index().id_for(relative);
    if (!asset.valid()) {
        context.console.error("No .meta sidecar for " + std::string{relative});
        return;
    }
    play(context, AssetReference{asset, std::string{relative}});
}

void AudioPreview::play(EditorContext& context,
                        const AssetReference& reference) {
    AudioWorld* audio = world();
    if (audio == nullptr) {
        return;
    }
    stop();
    try {
        const AudioResourceHandle resource =
            audio_resource_handle(*audio, context.assets, reference);
        if (!resource.valid()) {
            context.console.error("Nothing to preview in " +
                                  reference.last_known_path);
            return;
        }
        AudioSource& source = audio->source(source_handle_);
        source.set_resource(resource);
        source.set_gain(1.0F);
        playback_ = audio->play(source_handle_);
        relative_ = context.assets.resolve(reference);
    } catch (const std::exception& problem) {
        context.console.error(problem.what());
        relative_.clear();
        playback_ = AudioPlaybackHandle{};
        return;
    }
    if (!reported_ && audio->backend() != AudioBackendKind::Device) {
        reported_ = true;
        context.console.warning("Audio preview is silent: " +
                                audio->diagnostic());
    }
}

void AudioPreview::stop() {
    if (world_ == nullptr) {
        return;
    }
    world_->stop_all();
    world_->update(0.0F);
    playback_ = AudioPlaybackHandle{};
    relative_.clear();
}

void AudioPreview::forget() {
    stop();
    world_.reset();
    source_handle_ = AudioSourceHandle{};
    reported_ = false;
}

bool AudioPreview::playing() const noexcept {
    if (world_ == nullptr || !playback_.valid()) {
        return false;
    }
    return world_->status(playback_).state == AudioPlaybackState::Playing;
}

const std::string& AudioPreview::source() const noexcept {
    return relative_;
}

const std::string& AudioPreview::diagnostic() const noexcept {
    return diagnostic_;
}

void AudioPreview::set_muted(bool muted) noexcept {
    muted_ = muted;
}

bool AudioPreview::muted() const noexcept {
    return muted_;
}

void AudioPreview::set_ducked(bool ducked) noexcept {
    ducked_ = ducked;
}

bool AudioPreview::ducked() const noexcept {
    return ducked_;
}

void AudioPreview::update(float delta_seconds) {
    if (world_ == nullptr) {
        return;
    }
    world_->set_master_gain(muted_ ? 0.0F : (ducked_ ? 0.1F : 1.0F));
    world_->update(delta_seconds);
    if (playback_.valid() &&
        world_->status(playback_).state != AudioPlaybackState::Playing &&
        world_->status(playback_).state != AudioPlaybackState::Paused) {
        playback_ = AudioPlaybackHandle{};
        relative_.clear();
    }
}

AudioPreview& audio_preview() {
    static AudioPreview preview;
    return preview;
}

} // namespace voxel::editor
