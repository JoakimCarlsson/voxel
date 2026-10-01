#pragma once

#include <memory>
#include <string>
#include <string_view>
#include <voxel/audio_world.hpp>

namespace voxel::editor {

struct EditorContext;

/** The editor's own audio mixer for auditioning clips and resources, separate
 * from any scene audio. It opens an output device lazily. */
class AudioPreview final {
  public:
    /** @brief Constructs an idle preview; no audio world exists until first
     * needed. */
    AudioPreview();
    /** @brief Destroys the preview and its audio world. */
    ~AudioPreview();

    AudioPreview(const AudioPreview&) = delete;
    AudioPreview& operator=(const AudioPreview&) = delete;

    /**
     * @brief Plays the asset at a project-relative path.
     * @param context Editor state providing assets and the console.
     * @param relative Project-relative asset path; logs an error when it has no
     * `.meta` sidecar.
     */
    void play(EditorContext& context, std::string_view relative);
    /**
     * @brief Stops any current preview and plays the clip or resource a
     * reference names.
     * @param context Editor state providing assets and the console.
     * @param reference Asset to play; failures are logged to the console.
     */
    void play(EditorContext& context, const AssetReference& reference);
    /** @brief Stops all preview playback. */
    void stop();
    /** @brief Stops playback and destroys the audio world so the device is
     * released. */
    void forget();

    /** @brief Tells whether a preview voice is currently playing. */
    [[nodiscard]] bool playing() const noexcept;
    /** @brief Returns the project-relative path of the playing asset, or empty.
     */
    [[nodiscard]] const std::string& source() const noexcept;
    /** @brief Returns the audio backend's message from when the world was
     * created. */
    [[nodiscard]] const std::string& diagnostic() const noexcept;

    /** @brief Mutes or unmutes the preview. */
    void set_muted(bool muted) noexcept;
    /** @brief Tells whether the preview is muted. */
    [[nodiscard]] bool muted() const noexcept;
    /** @brief Lowers the preview volume, as while the game is running. */
    void set_ducked(bool ducked) noexcept;
    /** @brief Tells whether the preview is ducked. */
    [[nodiscard]] bool ducked() const noexcept;

    /**
     * @brief Applies mute and duck gain, advances the mixer and drops finished
     * playback.
     * @param delta_seconds Time since the last update.
     */
    void update(float delta_seconds);

  private:
    /** @brief Returns the audio world, creating it with a listener and one
     * non-spatial source on first use. */
    [[nodiscard]] AudioWorld* world();

    std::unique_ptr<AudioWorld> world_;
    AudioSourceHandle source_handle_{};
    AudioPlaybackHandle playback_{};
    std::string relative_;
    std::string diagnostic_;
    bool muted_{};
    bool ducked_{};
    bool reported_{};
};

/** @brief Returns the process-wide audio preview. */
[[nodiscard]] AudioPreview& audio_preview();

} // namespace voxel::editor
