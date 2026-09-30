#include "launcher_screen.hpp"

#include "scoring.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <utility>
#include <voxel/ui_button.hpp>
#include <voxel/ui_container.hpp>
#include <voxel/ui_line_edit.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel::bench {

namespace {

constexpr ui::Color4 title_color{0.93F, 0.95F, 1.0F, 1.0F};
constexpr ui::Color4 caption_color{0.62F, 0.68F, 0.78F, 1.0F};
constexpr ui::Color4 accent_color{1.0F, 0.72F, 0.25F, 1.0F};
constexpr float label_width = 170.0F;

using Refresh = std::shared_ptr<std::function<void()>>;

ui::Label& add_label(ui::Control& parent, std::string text, float size,
                     ui::Color4 color) {
    auto& label = parent.add<ui::Label>(std::move(text));
    label.add_font_size_override("font_size", size);
    label.add_color_override("font_color", color);
    return label;
}

ui::HBoxContainer& add_row(ui::Control& parent, const std::string& caption) {
    auto& row = parent.add<ui::HBoxContainer>();
    row.add_constant_override("separation", 6.0F);
    auto& label = add_label(row, caption, 16.0F, caption_color);
    label.set_custom_minimum_size({label_width, 0.0F});
    return row;
}

template <typename T>
void add_choice(ui::Control& parent, const std::string& caption,
                std::vector<std::pair<std::string, T>> options,
                const std::function<bool(const T&)>& is_selected,
                const std::function<void(const T&)>& select,
                const Refresh& refresh) {
    auto& row = add_row(parent, caption);
    auto buttons = std::make_shared<std::vector<ui::Button*>>();
    auto values = std::make_shared<std::vector<T>>();
    auto updating = std::make_shared<bool>(false);
    for (auto& [text, value] : options) {
        auto& button = row.add<ui::Button>(text);
        button.set_toggle_mode(true);
        button.set_pressed(is_selected(value));
        buttons->push_back(&button);
        values->push_back(value);
    }
    for (std::size_t index = 0; index < buttons->size(); ++index) {
        (*buttons)[index]->on_toggled = [=](bool on) {
            if (*updating) {
                return;
            }
            *updating = true;
            for (std::size_t other = 0; other < buttons->size(); ++other) {
                (*buttons)[other]->set_pressed(other == index);
            }
            *updating = false;
            static_cast<void>(on);
            select((*values)[index]);
            (*refresh)();
        };
    }
}

ui::CheckBox& add_check(ui::Control& parent, const std::string& text,
                        bool initial, std::function<void(bool)> changed,
                        const Refresh& refresh) {
    auto& box = parent.add<ui::CheckBox>(text);
    box.set_toggle_mode(true);
    box.set_pressed(initial);
    box.on_toggled = [changed = std::move(changed), refresh](bool on) {
        changed(on);
        (*refresh)();
    };
    return box;
}

template <typename T>
void toggle_member(std::vector<T>& list, const T& value, bool on,
                   const std::function<bool(const T&, const T&)>& same) {
    const auto found = std::ranges::find_if(
        list, [&](const T& item) { return same(item, value); });
    if (on && found == list.end()) {
        list.push_back(value);
    } else if (!on && found != list.end()) {
        list.erase(found);
    }
}

std::string resolution_name(DisplaySize size) {
    return std::to_string(size.width) + "x" + std::to_string(size.height);
}

void build_scenario_column(
    ui::Control& parent, BenchmarkSettings& settings, bool rendering,
    const Refresh& refresh,
    std::vector<std::pair<std::string, ui::CheckBox*>>& boxes) {
    auto& column = parent.add<ui::VBoxContainer>();
    column.add_constant_override("separation", 2.0F);
    column.set_custom_minimum_size({180.0F, 0.0F});
    add_label(column, rendering ? "RENDERING" : "PHYSICS", 15.0F, accent_color);
    for (const std::string& name : all_scenarios()) {
        if (is_rendering_scenario(name) != rendering) {
            continue;
        }
        const bool selected = std::ranges::find(settings.scenarios, name) !=
                              settings.scenarios.end();
        auto& box = add_check(
            column, name, selected,
            [&settings, name](bool on) {
                const std::vector<std::string> all = all_scenarios();
                std::vector<std::string> chosen;
                for (const std::string& candidate : all) {
                    const bool was =
                        std::ranges::find(settings.scenarios, candidate) !=
                        settings.scenarios.end();
                    if (candidate == name ? on : was) {
                        chosen.push_back(candidate);
                    }
                }
                settings.scenarios = chosen;
            },
            refresh);
        boxes.emplace_back(name, &box);
    }
}

void select_scenarios(BenchmarkSettings& settings,
                      std::vector<std::pair<std::string, ui::CheckBox*>>& boxes,
                      const std::function<bool(const std::string&)>& wanted) {
    settings.scenarios.clear();
    for (const auto& [name, box] : boxes) {
        const bool on = wanted(name);
        box->set_pressed(on);
        if (on) {
            settings.scenarios.push_back(name);
        }
    }
}

} // namespace

void build_launcher(ui::Ui& ui, BenchmarkSettings& settings,
                    LauncherActions actions) {
    auto& center = ui.add<ui::CenterContainer>();
    center.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
    auto& panel = center.add<ui::PanelContainer>();
    panel.add_stylebox_override(
        "panel", ui::flat_style({0.05F, 0.07F, 0.11F, 0.92F}, 14.0F,
                                {28.0F, 20.0F, 28.0F, 20.0F}));
    auto& column = panel.add<ui::VBoxContainer>();
    column.add_constant_override("separation", 8.0F);
    auto& title = add_label(column, "VOXEL BENCHMARK", 30.0F, title_color);
    title.set_horizontal_alignment(ui::HorizontalAlignment::Center);

    auto status = std::make_shared<ui::Label*>(nullptr);
    auto run_button = std::make_shared<ui::Button*>(nullptr);
    auto refresh = std::make_shared<std::function<void()>>();
    *refresh = [&settings, status, run_button] {
        char text[96];
        std::snprintf(text, sizeof text, "%zu scenarios, %zu runs",
                      settings.scenarios.size(), make_runs(settings).size());
        if (*status != nullptr) {
            (*status)->set_text(text);
        }
        if (*run_button != nullptr) {
            (*run_button)->set_disabled(settings.scenarios.empty());
        }
    };

    auto& body = column.add<ui::HBoxContainer>();
    body.add_constant_override("separation", 36.0F);

    auto& left = body.add<ui::VBoxContainer>();
    left.add_constant_override("separation", 6.0F);
    add_label(left, "SCENARIOS", 18.0F, title_color);
    auto boxes =
        std::make_shared<std::vector<std::pair<std::string, ui::CheckBox*>>>();
    auto& lists = left.add<ui::HBoxContainer>();
    lists.add_constant_override("separation", 20.0F);
    build_scenario_column(lists, settings, false, refresh, *boxes);
    build_scenario_column(lists, settings, true, refresh, *boxes);
    auto& quick = left.add<ui::HBoxContainer>();
    quick.add_constant_override("separation", 6.0F);
    const auto quick_button =
        [&](const std::string& text,
            const std::function<bool(const std::string&)>& wanted) {
            auto& button = quick.add<ui::Button>(text);
            button.on_pressed = [&settings, boxes, refresh, wanted] {
                select_scenarios(settings, *boxes, wanted);
                (*refresh)();
            };
        };
    quick_button("All", [](const std::string&) { return true; });
    quick_button("Physics", [](const std::string& n) {
        return !is_rendering_scenario(n);
    });
    quick_button("Rendering",
                 [](const std::string& n) { return is_rendering_scenario(n); });
    quick_button("None", [](const std::string&) { return false; });

    auto& right = body.add<ui::VBoxContainer>();
    right.add_constant_override("separation", 5.0F);
    add_label(right, "RUN", 18.0F, title_color);
    add_choice<RunMode>(
        right, "Mode",
        {{"Score", RunMode::Score},
         {"Thread scaling", RunMode::ThreadSweep},
         {"Display sweep", RunMode::DisplaySweep}},
        [&](const RunMode& v) { return settings.mode == v; },
        [&](const RunMode& v) { settings.mode = v; }, refresh);
    add_choice<std::uint32_t>(
        right, "Physics threads",
        {{"Auto", 0}, {"1", 1}, {"2", 2}, {"4", 4}, {"8", 8}},
        [&](const std::uint32_t& v) { return settings.threads == v; },
        [&](const std::uint32_t& v) { settings.threads = v; }, refresh);
    add_choice<std::uint32_t>(
        right, "Solver width", {{"Auto", 0}, {"4", 4}, {"8", 8}},
        [&](const std::uint32_t& v) { return settings.lanes == v; },
        [&](const std::uint32_t& v) { settings.lanes = v; }, refresh);
    add_choice<double>(
        right, "Frame budget",
        {{"30 fps", 1000.0 / 30.0},
         {"60 fps", 1000.0 / 60.0},
         {"90 fps", 1000.0 / 90.0},
         {"120 fps", 1000.0 / 120.0},
         {"144 fps", 1000.0 / 144.0}},
        [&](const double& v) {
            return std::abs(settings.budget_ms - v) < 0.01;
        },
        [&](const double& v) { settings.budget_ms = v; }, refresh);
    add_choice<std::uint32_t>(
        right, "Stage length",
        {{"100", 100}, {"200", 200}, {"300", 300}, {"600", 600}},
        [&](const std::uint32_t& v) { return settings.stage_frames == v; },
        [&](const std::uint32_t& v) { settings.stage_frames = v; }, refresh);
    add_choice<std::uint32_t>(
        right, "Repeats", {{"1", 1}, {"2", 2}, {"3", 3}, {"5", 5}},
        [&](const std::uint32_t& v) { return settings.repeats == v; },
        [&](const std::uint32_t& v) { settings.repeats = v; }, refresh);
    auto& toggles = add_row(right, "Physics");
    add_check(
        toggles, "Sleeping", settings.sleeping,
        [&](bool on) { settings.sleeping = on; }, refresh);
    add_check(
        toggles, "Continuous collision", settings.continuous,
        [&](bool on) { settings.continuous = on; }, refresh);

    add_label(right, "DISPLAY", 18.0F, title_color);
    add_choice<DisplayMode>(
        right, "Window",
        {{"Windowed", DisplayMode::Windowed},
         {"Borderless", DisplayMode::Borderless},
         {"Fullscreen", DisplayMode::Fullscreen}},
        [&](const DisplayMode& v) { return settings.display.mode == v; },
        [&](const DisplayMode& v) { settings.display.mode = v; }, refresh);
    std::vector<std::pair<std::string, DisplaySize>> sizes;
    sizes.reserve(resolution_presets.size() + 1);
    for (const DisplaySize size : resolution_presets) {
        sizes.emplace_back(resolution_name(size), size);
    }
    sizes.emplace_back("Native", desktop_size());
    add_choice<DisplaySize>(
        right, "Resolution", sizes,
        [&](const DisplaySize& v) {
            return static_cast<int>(settings.display.width) == v.width &&
                   static_cast<int>(settings.display.height) == v.height;
        },
        [&](const DisplaySize& v) {
            settings.display.width = static_cast<std::uint32_t>(v.width);
            settings.display.height = static_cast<std::uint32_t>(v.height);
        },
        refresh);
    add_label(right, "Display sweep tries every ticked pair", 14.0F,
              caption_color);
    auto& sweep_modes = add_row(right, "Sweep windows");
    for (const DisplayMode mode :
         {DisplayMode::Windowed, DisplayMode::Borderless,
          DisplayMode::Fullscreen}) {
        const bool on = std::ranges::find(settings.sweep_modes, mode) !=
                        settings.sweep_modes.end();
        add_check(
            sweep_modes, display_mode_name(mode), on,
            [&settings, mode](bool checked) {
                toggle_member<DisplayMode>(
                    settings.sweep_modes, mode, checked,
                    [](const DisplayMode& a, const DisplayMode& b) {
                        return a == b;
                    });
            },
            refresh);
    }
    auto& sweep_sizes = add_row(right, "Sweep resolutions");
    for (const DisplaySize size : resolution_presets) {
        const bool on = std::ranges::any_of(
            settings.sweep_resolutions, [&](const DisplaySize& item) {
                return item.width == size.width && item.height == size.height;
            });
        add_check(
            sweep_sizes, resolution_name(size), on,
            [&settings, size](bool checked) {
                toggle_member<DisplaySize>(
                    settings.sweep_resolutions, size, checked,
                    [](const DisplaySize& a, const DisplaySize& b) {
                        return a.width == b.width && a.height == b.height;
                    });
            },
            refresh);
    }

    add_label(right, "COMPARE", 18.0F, title_color);
    auto& baseline_row = add_row(right, "Baseline directory");
    auto& baseline = baseline_row.add<ui::LineEdit>();
    baseline.set_placeholder("none");
    baseline.set_text(settings.baseline.string());
    baseline.set_custom_minimum_size({300.0F, 0.0F});
    baseline.on_text_changed = [&settings](const std::string& text) {
        settings.baseline = text;
    };
    auto& output_row = add_row(right, "Results go to");
    add_label(output_row, settings.output.string(), 16.0F, title_color);

    auto& footer = column.add<ui::HBoxContainer>();
    footer.add_constant_override("separation", 14.0F);
    *status = &add_label(footer, "", 16.0F, caption_color);
    (*status)->set_h_size_flags(ui::SizeFlags::ExpandFill);
    auto& exit = footer.add<ui::Button>("Exit");
    exit.set_custom_minimum_size({110.0F, 40.0F});
    exit.on_pressed = std::move(actions.exit);
    auto& run = footer.add<ui::Button>("Run");
    run.set_custom_minimum_size({160.0F, 40.0F});
    run.on_pressed = std::move(actions.run);
    *run_button = &run;
    (*refresh)();
}

} // namespace voxel::bench
