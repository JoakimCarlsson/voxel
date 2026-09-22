#pragma once

#include <cstddef>
#include <functional>
#include <string>
#include <voxel/ui_control.hpp>

namespace voxel::ui {

class LineEdit final : public Control {
  public:
    LineEdit();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;
    bool gui_input(const Event& event) override;
    void focus_entered() override;
    void focus_exited() override;
    void resized() override;

    void set_text(std::string text);
    [[nodiscard]] const std::string& text() const noexcept;
    void set_placeholder(std::string placeholder);
    [[nodiscard]] const std::string& placeholder() const noexcept;
    void set_editable(bool editable);
    [[nodiscard]] bool editable() const noexcept;
    void set_secret(bool secret);
    [[nodiscard]] bool secret() const noexcept;
    void set_max_length(std::size_t length);

    void set_caret(std::size_t caret);
    [[nodiscard]] std::size_t caret() const noexcept;
    void select_all();
    void deselect();
    [[nodiscard]] bool has_selection() const noexcept;

    std::function<void(const std::string&)> on_text_changed;
    std::function<void(const std::string&)> on_text_submitted;

  private:
    [[nodiscard]] std::string displayed() const;
    [[nodiscard]] std::size_t previous_index(std::size_t index) const;
    [[nodiscard]] std::size_t next_index(std::size_t index) const;
    [[nodiscard]] std::size_t index_at(float x) const;
    [[nodiscard]] std::size_t selection_begin() const noexcept;
    [[nodiscard]] std::size_t selection_end() const noexcept;
    void insert(std::string_view value);
    void erase_selection();
    void changed();
    void update_scroll();

    std::string text_;
    std::string placeholder_;
    bool editable_{true};
    bool secret_{};
    std::size_t max_length_{};
    std::size_t caret_{};
    std::size_t selection_anchor_{};
    bool selecting_{};
    bool dragging_{};
    float scroll_{};
};

} // namespace voxel::ui
