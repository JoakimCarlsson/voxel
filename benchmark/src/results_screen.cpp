#include "results_screen.hpp"

#include <algorithm>
#include <cctype>
#include <cmath>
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

/** Formats points as a whole number, or "-" when there are none. */
std::string points_text(double points) {
    if (points <= 0.0) {
        return "-";
    }
    char text[32];
    std::snprintf(text, sizeof text, "%.0f", points);
    return text;
}

/** Formats the change from the baseline, or nothing without one. */
std::string change_text(const ScoreEntry& entry) {
    if (!entry.has_change) {
        return "";
    }
    char text[32];
    std::snprintf(text, sizeof text, "%+.1f%%", entry.change_percent);
    return text;
}

/**
 * Picks green, red or the caption color for a change beyond or within the
 * noise.
 */
ui::Color4 change_color(const ScoreEntry& entry) {
    const double noise = std::max(3.0, 0.5 * entry.spread_percent);
    if (!entry.has_change || std::abs(entry.change_percent) <= noise) {
        return caption_color;
    }
    return entry.change_percent > 0.0 ? ui::Color4{0.45F, 0.9F, 0.5F, 1.0F}
                                      : ui::Color4{1.0F, 0.45F, 0.4F, 1.0F};
}

/** Adds the optional Run again button and the Exit button. */
void add_buttons(ui::Control& column, std::function<void()> on_again,
                 std::function<void()> on_exit) {
    auto& row = column.add<ui::HBoxContainer>();
    row.set_h_size_flags(ui::SizeFlags::ShrinkCenter);
    row.add_constant_override("separation", 14.0F);
    if (on_again) {
        auto& again = row.add<ui::Button>("Run again");
        again.set_custom_minimum_size({160.0F, 40.0F});
        again.on_pressed = std::move(on_again);
    }
    auto& exit = row.add<ui::Button>("Exit");
    exit.set_custom_minimum_size({160.0F, 40.0F});
    exit.on_pressed = std::move(on_exit);
}

/** Adds a label with a font size and color. */
ui::Label& add_label(ui::Control& parent, std::string text, float size,
                     ui::Color4 color) {
    auto& label = parent.add<ui::Label>(std::move(text));
    label.add_font_size_override("font_size", size);
    label.add_color_override("font_color", color);
    return label;
}

/** Adds a captioned score to a row. */
void add_score_block(ui::Control& row, const std::string& caption,
                     double points, float size) {
    auto& column = row.add<ui::VBoxContainer>();
    column.set_h_size_flags(ui::SizeFlags::ExpandFill);
    auto& heading = add_label(column, caption, 18.0F, caption_color);
    heading.set_horizontal_alignment(ui::HorizontalAlignment::Center);
    auto& value = add_label(column, points_text(points), size, accent_color);
    value.set_horizontal_alignment(ui::HorizontalAlignment::Center);
}

/**
 * Adds a grid row per scenario with its bar, points, bottleneck and change.
 */
void add_scenario_rows(ui::Control& parent,
                       const std::vector<ScoreEntry>& entries) {
    auto& grid = parent.add<ui::GridContainer>();
    grid.set_columns(5);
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
        add_label(grid, entry.bottleneck, 15.0F, caption_color);
        add_label(grid, change_text(entry), 16.0F, change_color(entry));
    }
}

} // namespace

void build_results_screen(ui::Ui& ui, const std::vector<ScoreEntry>& entries,
                          const ResultsHeading& heading,
                          std::function<void()> on_again,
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
    add_buttons(column, std::move(on_again), std::move(on_exit));
}

void build_sweep_screen(ui::Ui& ui, const SweepTable& table,
                        const ResultsHeading& heading,
                        std::function<void()> on_again,
                        std::function<void()> on_exit) {
    auto& center = ui.add<ui::CenterContainer>();
    center.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
    auto& panel = center.add<ui::PanelContainer>();
    panel.add_stylebox_override(
        "panel", ui::flat_style({0.05F, 0.07F, 0.11F, 0.88F}, 14.0F,
                                {40.0F, 32.0F, 40.0F, 32.0F}));
    auto& column = panel.add<ui::VBoxContainer>();
    column.add_constant_override("separation", 14.0F);
    std::string heading_text = table.title;
    std::ranges::transform(heading_text, heading_text.begin(), [](char c) {
        return static_cast<char>(std::toupper(static_cast<unsigned char>(c)));
    });
    auto& title = add_label(column, heading_text, 34.0F, title_color);
    title.set_horizontal_alignment(ui::HorizontalAlignment::Center);

    auto& grid = column.add<ui::GridContainer>();
    grid.set_columns(static_cast<std::uint32_t>(table.columns.size()) + 2);
    grid.add_constant_override("h_separation", 22.0F);
    grid.add_constant_override("v_separation", 8.0F);
    add_label(grid, "scenario", 18.0F, caption_color);
    for (const std::string& name : table.columns) {
        auto& head = add_label(grid, name, 16.0F, caption_color);
        head.set_horizontal_alignment(ui::HorizontalAlignment::Right);
    }
    auto& ratio_head =
        add_label(grid, table.ratio_header, 18.0F, caption_color);
    ratio_head.set_horizontal_alignment(ui::HorizontalAlignment::Right);
    for (const SweepRow& row : table.rows) {
        add_label(grid, row.scenario, 20.0F, title_color);
        for (const double units : row.units) {
            char text[32];
            std::snprintf(text, sizeof text, "%.1f", units);
            auto& cell = add_label(grid, text, 20.0F, title_color);
            cell.set_horizontal_alignment(ui::HorizontalAlignment::Right);
        }
        const double first = row.units.empty() ? 0.0 : row.units.front();
        const double last = row.units.empty() ? 0.0 : row.units.back();
        char ratio[32];
        std::snprintf(ratio, sizeof ratio, "%.2fx",
                      first > 0.0 ? last / first : 0.0);
        auto& cell = add_label(grid, ratio, 22.0F, accent_color);
        cell.set_horizontal_alignment(ui::HorizontalAlignment::Right);
    }

    auto& settings = add_label(column, heading.settings, 16.0F, caption_color);
    settings.set_horizontal_alignment(ui::HorizontalAlignment::Center);
    add_buttons(column, std::move(on_again), std::move(on_exit));
}

} // namespace voxel::bench
