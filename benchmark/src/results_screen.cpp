#include "results_screen.hpp"

#include <algorithm>
#include <cstdio>
#include <voxel/ui_button.hpp>
#include <voxel/ui_container.hpp>
#include <voxel/ui_range.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel::bench {

namespace {

constexpr ui::Color4 title_color{0.93F, 0.95F, 1.0F, 1.0F};
constexpr ui::Color4 caption_color{0.62F, 0.68F, 0.78F, 1.0F};
constexpr ui::Color4 accent_color{1.0F, 0.72F, 0.25F, 1.0F};
constexpr float bar_full_points = 2000.0F;

std::string points_text(double points) {
    char text[32];
    std::snprintf(text, sizeof text, "%.0f", points);
    return text;
}

ui::Label& add_label(ui::Control& parent, std::string text, float size,
                     ui::Color4 color) {
    auto& label = parent.add<ui::Label>(std::move(text));
    label.add_font_size_override("font_size", size);
    label.add_color_override("font_color", color);
    return label;
}

void add_score_block(ui::Control& row, const std::string& caption,
                     double points, float size) {
    auto& column = row.add<ui::VBoxContainer>();
    column.set_h_size_flags(ui::SizeFlags::ExpandFill);
    auto& heading = add_label(column, caption, 18.0F, caption_color);
    heading.set_horizontal_alignment(ui::HorizontalAlignment::Center);
    auto& value = add_label(column, points_text(points), size, accent_color);
    value.set_horizontal_alignment(ui::HorizontalAlignment::Center);
}

void add_scenario_rows(ui::Control& parent,
                       const std::vector<ScoreEntry>& entries) {
    auto& grid = parent.add<ui::GridContainer>();
    grid.set_columns(3);
    grid.add_constant_override("h_separation", 18.0F);
    grid.add_constant_override("v_separation", 6.0F);
    for (const ScoreEntry& entry : entries) {
        auto& name = add_label(grid, entry.scenario, 18.0F, title_color);
        name.set_custom_minimum_size({130.0F, 0.0F});
        auto& bar = grid.add<ui::ProgressBar>();
        bar.set_custom_minimum_size({260.0F, 16.0F});
        bar.set_v_size_flags(ui::SizeFlags::ShrinkCenter);
        bar.set_show_percentage(false);
        bar.set_ratio(std::clamp(entry.points / bar_full_points, 0.0, 1.0));
        auto& points =
            add_label(grid, points_text(entry.points), 18.0F, accent_color);
        points.set_horizontal_alignment(ui::HorizontalAlignment::Right);
        points.set_custom_minimum_size({80.0F, 0.0F});
    }
}

} // namespace

void build_results_screen(ui::Ui& ui, const std::vector<ScoreEntry>& entries,
                          const ResultsHeading& heading,
                          std::function<void()> on_exit) {
    const ScoreSummary summary = summarize_scores(entries);
    auto& center = ui.add<ui::CenterContainer>();
    center.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
    auto& panel = center.add<ui::PanelContainer>();
    panel.add_stylebox_override(
        "panel", ui::flat_style({0.05F, 0.07F, 0.11F, 0.88F}, 14.0F,
                                {40.0F, 32.0F, 40.0F, 32.0F}));
    auto& column = panel.add<ui::VBoxContainer>();
    column.add_constant_override("separation", 12.0F);

    auto& title = add_label(column, "VOXEL BENCHMARK", 34.0F, title_color);
    title.set_horizontal_alignment(ui::HorizontalAlignment::Center);
    auto& overall_caption =
        add_label(column, "OVERALL SCORE", 20.0F, caption_color);
    overall_caption.set_horizontal_alignment(ui::HorizontalAlignment::Center);
    auto& overall =
        add_label(column, points_text(summary.overall), 96.0F, accent_color);
    overall.set_horizontal_alignment(ui::HorizontalAlignment::Center);

    auto& split = column.add<ui::HBoxContainer>();
    add_score_block(split, "PHYSICS", summary.physics, 48.0F);
    add_score_block(split, "RENDERING", summary.rendering, 48.0F);

    add_scenario_rows(column, entries);

    auto& settings = add_label(column, heading.settings, 16.0F, caption_color);
    settings.set_horizontal_alignment(ui::HorizontalAlignment::Center);
    auto& exit = column.add<ui::Button>("Exit");
    exit.set_h_size_flags(ui::SizeFlags::ShrinkCenter);
    exit.set_custom_minimum_size({160.0F, 40.0F});
    exit.on_pressed = std::move(on_exit);
}

void build_sweep_screen(ui::Ui& ui, const std::vector<SweepRow>& rows,
                        const ResultsHeading& heading,
                        std::function<void()> on_exit) {
    auto& center = ui.add<ui::CenterContainer>();
    center.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
    auto& panel = center.add<ui::PanelContainer>();
    panel.add_stylebox_override(
        "panel", ui::flat_style({0.05F, 0.07F, 0.11F, 0.88F}, 14.0F,
                                {40.0F, 32.0F, 40.0F, 32.0F}));
    auto& column = panel.add<ui::VBoxContainer>();
    column.add_constant_override("separation", 14.0F);
    auto& title = add_label(column, "THREAD SCALING", 34.0F, title_color);
    title.set_horizontal_alignment(ui::HorizontalAlignment::Center);

    auto& grid = column.add<ui::GridContainer>();
    grid.set_columns(static_cast<std::uint32_t>(sweep_thread_counts.size()) +
                     2);
    grid.add_constant_override("h_separation", 22.0F);
    grid.add_constant_override("v_separation", 8.0F);
    add_label(grid, "scenario", 18.0F, caption_color);
    for (const std::uint32_t threads : sweep_thread_counts) {
        auto& head = add_label(grid, std::to_string(threads) + " threads",
                               18.0F, caption_color);
        head.set_horizontal_alignment(ui::HorizontalAlignment::Right);
    }
    auto& speed_head = add_label(grid, "speedup", 18.0F, caption_color);
    speed_head.set_horizontal_alignment(ui::HorizontalAlignment::Right);
    for (const SweepRow& row : rows) {
        add_label(grid, row.scenario, 20.0F, title_color);
        for (const double units : row.units) {
            char text[32];
            std::snprintf(text, sizeof text, "%.1f", units);
            auto& cell = add_label(grid, text, 20.0F, title_color);
            cell.set_horizontal_alignment(ui::HorizontalAlignment::Right);
        }
        const double first = row.units.empty() ? 0.0 : row.units.front();
        const double last = row.units.empty() ? 0.0 : row.units.back();
        char speed[32];
        std::snprintf(speed, sizeof speed, "%.2fx",
                      first > 0.0 ? last / first : 0.0);
        auto& cell = add_label(grid, speed, 22.0F, accent_color);
        cell.set_horizontal_alignment(ui::HorizontalAlignment::Right);
    }

    auto& settings = add_label(column, heading.settings, 16.0F, caption_color);
    settings.set_horizontal_alignment(ui::HorizontalAlignment::Center);
    auto& exit = column.add<ui::Button>("Exit");
    exit.set_h_size_flags(ui::SizeFlags::ShrinkCenter);
    exit.set_custom_minimum_size({160.0F, 40.0F});
    exit.on_pressed = std::move(on_exit);
}

} // namespace voxel::bench
