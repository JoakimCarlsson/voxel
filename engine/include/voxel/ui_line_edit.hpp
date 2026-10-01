#pragma once

#include <cstddef>
#include <functional>
#include <string>
#include <voxel/ui_control.hpp>

namespace voxel::ui {

/**
 * @brief A focusable single-line text field with caret, selection and
 * scrolling.
 */
class LineEdit final : public Control {
  public:
    /** @brief Creates an editable, clickable text field. */
    LineEdit();

    /**
     * @brief Appends LineEdit to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /** @brief Returns the smallest size LineEdit needs to show its content. */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws LineEdit at the canvas offset.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;
    /**
     * @brief Handles an input event for LineEdit.
     * @param event Event with positions local to this control.
     * @return True when the event was consumed.
     */
    bool gui_input(const Event& event) override;
    /** @brief Scrolls the caret into view when LineEdit gains focus. */
    void focus_entered() override;
    /** @brief Clears the selection and any drag when LineEdit loses focus. */
    void focus_exited() override;
    /** @brief Scrolls the caret into view after LineEdit resizes. */
    void resized() override;

    /** @brief Replaces the text and moves the caret to the end. */
    void set_text(std::string text);
    /** @brief Returns the text. */
    [[nodiscard]] const std::string& text() const noexcept;
    /** @brief Sets the hint shown while the text is empty. */
    void set_placeholder(std::string placeholder);
    /** @brief Returns the placeholder. */
    [[nodiscard]] const std::string& placeholder() const noexcept;
    /** @brief Allows or forbids editing. */
    void set_editable(bool editable);
    /** @brief Reports whether editing is allowed. */
    [[nodiscard]] bool editable() const noexcept;
    /** @brief Masks the text with asterisks. */
    void set_secret(bool secret);
    /** @brief Reports whether the text is masked. */
    [[nodiscard]] bool secret() const noexcept;
    /** @brief Limits the text length in bytes; zero means unlimited. */
    void set_max_length(std::size_t length);

    /**
     * @brief Moves the caret, clamped to the text length, and scrolls it into
     * view.
     */
    void set_caret(std::size_t caret);
    /** @brief Returns the caret byte index. */
    [[nodiscard]] std::size_t caret() const noexcept;
    /** @brief Selects the whole text. */
    void select_all();
    /** @brief Clears the selection. */
    void deselect();
    /** @brief Reports whether a non-empty selection exists. */
    [[nodiscard]] bool has_selection() const noexcept;

    std::function<void(const std::string&)> on_text_changed;
    std::function<void(const std::string&)> on_text_submitted;

  private:
    /** @brief Returns the text as shown, masked when secret. */
    [[nodiscard]] std::string displayed() const;
    /**
     * @brief Returns the byte index of the preceding UTF-8 character boundary.
     */
    [[nodiscard]] std::size_t previous_index(std::size_t index) const;
    /**
     * @brief Returns the byte index of the following UTF-8 character boundary.
     */
    [[nodiscard]] std::size_t next_index(std::size_t index) const;
    /**
     * @brief Returns the character boundary nearest to an x coordinate in
     * control space.
     */
    [[nodiscard]] std::size_t index_at(float x) const;
    /** @brief Returns the lower byte index of the selection. */
    [[nodiscard]] std::size_t selection_begin() const noexcept;
    /** @brief Returns the upper byte index of the selection. */
    [[nodiscard]] std::size_t selection_end() const noexcept;
    /**
     * @brief Replaces the selection with text at the caret, truncated to the
     * maximum length.
     */
    void insert(std::string_view value);
    /** @brief Deletes the selected text and places the caret at its start. */
    void erase_selection();
    /** @brief Scrolls the caret into view and fires on_text_changed. */
    void changed();
    /** @brief Adjusts the horizontal scroll so the caret stays visible. */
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
