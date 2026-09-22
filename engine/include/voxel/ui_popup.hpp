#pragma once

#include <cstddef>
#include <functional>
#include <string>
#include <vector>
#include <voxel/ui_container.hpp>

namespace voxel::ui {

class Popup : public Container {
  public:
    Popup();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    [[nodiscard]] bool top_level() const noexcept override;
    void draw(Canvas& canvas) const override;

    void popup_at(Vec2 position);
    void close();
    [[nodiscard]] bool open() const noexcept;

    void set_close_on_outside_click(bool close);
    [[nodiscard]] bool close_on_outside_click() const noexcept;

    std::function<void()> on_closed;

  protected:
    void sort_children() override;

  private:
    friend class Ui;

    bool open_{};
    bool close_on_outside_{true};
};

struct PopupItem {
    std::string label;
    std::string shortcut;
    bool separator{};
    bool disabled{};
    bool checked{};
    bool checkable{};
};

class PopupMenu final : public Popup {
  public:
    PopupMenu();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;
    bool gui_input(const Event& event) override;
    void mouse_exited() override;

    void add_item(std::string label, std::string shortcut = {});
    void add_check_item(std::string label, bool checked = false);
    void add_separator();
    void clear_items();
    void set_item_disabled(std::size_t index, bool disabled);
    void set_item_checked(std::size_t index, bool checked);
    [[nodiscard]] bool item_checked(std::size_t index) const;
    [[nodiscard]] std::size_t item_count() const noexcept;

    std::function<void(std::size_t)> on_item_selected;

  private:
    [[nodiscard]] float item_height(const PopupItem& item) const;
    [[nodiscard]] std::size_t item_at(Vec2 local) const;

    std::vector<PopupItem> items_;
    std::size_t hovered_item_{static_cast<std::size_t>(-1)};
};

} // namespace voxel::ui
