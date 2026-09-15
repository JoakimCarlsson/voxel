#pragma once

#include <memory>
#include <string>
#include <string_view>
#include <voxel/audio_world.hpp>

namespace voxel::editor {

struct EditorContext;

class AudioPreview final {
  public:
    AudioPreview();
    ~AudioPreview();

    AudioPreview(const AudioPreview&) = delete;
    AudioPreview& operator=(const AudioPreview&) = delete;

    void play(EditorContext& context, std::string_view relative);
    void play(EditorContext& context, const AssetReference& reference);
    void stop();
    void forget();

    [[nodiscard]] bool playing() const noexcept;
    [[nodiscard]] const std::string& source() const noexcept;
    [[nodiscard]] const std::string& diagnostic() const noexcept;

    void set_muted(bool muted) noexcept;
    [[nodiscard]] bool muted() const noexcept;
    void set_ducked(bool ducked) noexcept;
    [[nodiscard]] bool ducked() const noexcept;

    void update(float delta_seconds);

  private:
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

[[nodiscard]] AudioPreview& audio_preview();

} // namespace voxel::editor
