#include "subsystems/particles/particle_widgets.hpp"

#include "app/theme.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <imgui.h>
#include <vector>

namespace voxel::editor {
namespace {

constexpr float curve_height = 84.0F;
constexpr float gradient_height = 18.0F;
constexpr float marker_height = 9.0F;
constexpr float point_radius = 4.0F;
constexpr float pick_radius = 7.0F;
constexpr int curve_samples = 64;
constexpr int no_drag = -1;
constexpr float checker_size = 6.0F;

constexpr ImU32 faint_alpha = 150U;

/**
 * @brief Replaces the alpha of a colour with a fixed low value.
 * @param color Packed colour.
 * @return The translucent colour.
 */
[[nodiscard]] constexpr ImU32 faint(ImU32 color) {
    return (color & ~IM_COL32_A_MASK) | (faint_alpha << IM_COL32_A_SHIFT);
}

/**
 * @brief Converts a particle colour to a packed colour with components clamped
 * to 0 to 1.
 * @param value Colour and alpha.
 * @return The packed colour.
 */
[[nodiscard]] ImU32 to_color(const ParticleColor& value) {
    return ImGui::GetColorU32(ImVec4{std::clamp(value.color.r, 0.0F, 1.0F),
                                     std::clamp(value.color.g, 0.0F, 1.0F),
                                     std::clamp(value.color.b, 0.0F, 1.0F),
                                     std::clamp(value.alpha, 0.0F, 1.0F)});
}

/** The screen rectangle of a curve editor and the value range it shows. */
struct CurveCanvas {
    ImVec2 min{};
    ImVec2 size{};
    CurveRange range{};

    /**
     * @brief Converts a curve point to screen coordinates.
     * @param point Offset and value.
     * @return The position in pixels.
     */
    [[nodiscard]] ImVec2 to_screen(ParticleCurvePoint point) const {
        const float span = std::max(range.high - range.low, 1e-6F);
        return ImVec2{min.x + (point.offset * size.x),
                      min.y + size.y -
                          (((point.value - range.low) / span) * size.y)};
    }

    /**
     * @brief Converts screen coordinates to a curve point clamped to the canvas
     * range.
     * @param screen Position in pixels.
     * @return Offset and value.
     */
    [[nodiscard]] ParticleCurvePoint to_point(ImVec2 screen) const {
        const float span = std::max(range.high - range.low, 1e-6F);
        return ParticleCurvePoint{
            std::clamp((screen.x - min.x) / std::max(size.x, 1.0F), 0.0F, 1.0F),
            std::clamp(range.low + (((min.y + size.y - screen.y) /
                                     std::max(size.y, 1.0F)) *
                                    span),
                       range.low, range.high)};
    }
};

/**
 * @brief Finds the curve point within picking distance of the mouse.
 * @param curve Curve searched.
 * @param canvas Canvas mapping points to the screen.
 * @param mouse Mouse position.
 * @return The index of the nearest point, or -1 when none is close enough.
 */
[[nodiscard]] int nearest_point(const ParticleCurve& curve,
                                const CurveCanvas& canvas, ImVec2 mouse) {
    int found = no_drag;
    float best = pick_radius * pick_radius;
    for (std::size_t index = 0; index < curve.points.size(); ++index) {
        const ImVec2 at = canvas.to_screen(curve.points[index]);
        const float dx = at.x - mouse.x;
        const float dy = at.y - mouse.y;
        const float distance = (dx * dx) + (dy * dy);
        if (distance <= best) {
            best = distance;
            found = static_cast<int>(index);
        }
    }
    return found;
}

/**
 * @brief Draws the curve editor background, grid, sampled curve and points.
 * @param list Draw list receiving the shapes.
 * @param curve Curve drawn.
 * @param canvas Canvas mapping points to the screen.
 * @param hovered Index of the point highlighted, or -1.
 */
void draw_curve(ImDrawList* list, const ParticleCurve& curve,
                const CurveCanvas& canvas, int hovered) {
    const ImVec2 max{canvas.min.x + canvas.size.x,
                     canvas.min.y + canvas.size.y};
    list->AddRectFilled(canvas.min, max, palette().input_field, 3.0F);
    for (int line = 1; line < 4; ++line) {
        const float x =
            canvas.min.x + (canvas.size.x * static_cast<float>(line) / 4.0F);
        list->AddLine(ImVec2{x, canvas.min.y}, ImVec2{x, max.y},
                      faint(palette().border));
    }
    for (const float value : {0.0F, 1.0F}) {
        if (value > canvas.range.low && value < canvas.range.high) {
            const float y = canvas.to_screen(ParticleCurvePoint{0.0F, value}).y;
            list->AddLine(ImVec2{canvas.min.x, y}, ImVec2{max.x, y},
                          palette().border);
        }
    }
    const ImU32 stroke =
        curve.empty() ? palette().text_disabled : palette().accent;
    ImVec2 previous{};
    for (int sample = 0; sample <= curve_samples; ++sample) {
        const float offset =
            static_cast<float>(sample) / static_cast<float>(curve_samples);
        const ImVec2 at = canvas.to_screen(
            ParticleCurvePoint{offset, sample_particle_curve(curve, offset)});
        if (sample > 0) {
            list->AddLine(previous, at, stroke, 2.0F);
        }
        previous = at;
    }
    for (std::size_t index = 0; index < curve.points.size(); ++index) {
        const bool active = static_cast<int>(index) == hovered;
        list->AddCircleFilled(canvas.to_screen(curve.points[index]),
                              active ? point_radius + 1.5F : point_radius,
                              active ? palette().text : palette().accent);
    }
    list->AddRect(canvas.min, max, palette().border, 3.0F);
}

/**
 * @brief Fills a rectangle with a checkerboard, as a backdrop for translucent
 * colours.
 * @param list Draw list receiving the shapes.
 * @param min Top-left corner.
 * @param max Bottom-right corner.
 */
void draw_checker(ImDrawList* list, ImVec2 min, ImVec2 max) {
    list->AddRectFilled(min, max, IM_COL32(150, 150, 150, 255));
    const auto columns =
        static_cast<int>(std::ceil((max.x - min.x) / checker_size));
    const auto rows =
        static_cast<int>(std::ceil((max.y - min.y) / checker_size));
    for (int row = 0; row < rows; ++row) {
        for (int column = 0; column < columns; ++column) {
            const float x = min.x + (static_cast<float>(column) * checker_size);
            const float y = min.y + (static_cast<float>(row) * checker_size);
            if (((column + row) & 1) == 0) {
                list->AddRectFilled(ImVec2{x, y},
                                    ImVec2{std::min(x + checker_size, max.x),
                                           std::min(y + checker_size, max.y)},
                                    IM_COL32(100, 100, 100, 255));
            }
        }
    }
}

/**
 * @brief Draws a gradient bar over a checkerboard, one blended quad per span
 * between stops.
 * @param list Draw list receiving the shapes.
 * @param gradient Gradient drawn; an empty one is drawn white.
 * @param min Top-left corner.
 * @param max Bottom-right corner.
 */
void draw_gradient(ImDrawList* list, const ParticleGradient& gradient,
                   ImVec2 min, ImVec2 max) {
    draw_checker(list, min, max);
    const float width = max.x - min.x;
    if (gradient.empty()) {
        list->AddRectFilled(min, max, IM_COL32_WHITE);
        return;
    }
    std::vector<float> edges{0.0F};
    for (const ParticleGradientStop& stop : gradient.stops) {
        edges.push_back(std::clamp(stop.offset, 0.0F, 1.0F));
    }
    edges.push_back(1.0F);
    for (std::size_t index = 0; index + 1 < edges.size(); ++index) {
        const float from = edges[index];
        const float to = edges[index + 1];
        if (to <= from) {
            continue;
        }
        const ImU32 left = to_color(sample_particle_gradient(gradient, from));
        const ImU32 right = to_color(sample_particle_gradient(gradient, to));
        list->AddRectFilledMultiColor(ImVec2{min.x + (from * width), min.y},
                                      ImVec2{min.x + (to * width), max.y}, left,
                                      right, right, left);
    }
}

} // namespace

std::size_t insert_curve_point(ParticleCurve& curve, ParticleCurvePoint point) {
    point.offset = std::clamp(point.offset, 0.0F, 1.0F);
    const auto position = std::ranges::upper_bound(
        curve.points, point.offset, {}, &ParticleCurvePoint::offset);
    const auto index =
        static_cast<std::size_t>(std::distance(curve.points.begin(), position));
    curve.points.insert(position, point);
    return index;
}

void move_curve_point(ParticleCurve& curve, std::size_t index,
                      ParticleCurvePoint point) {
    if (index >= curve.points.size()) {
        return;
    }
    const float low = index > 0 ? curve.points[index - 1].offset : 0.0F;
    const float high =
        index + 1 < curve.points.size() ? curve.points[index + 1].offset : 1.0F;
    curve.points[index] =
        ParticleCurvePoint{std::clamp(point.offset, low, high), point.value};
}

void erase_curve_point(ParticleCurve& curve, std::size_t index) {
    if (index < curve.points.size()) {
        curve.points.erase(curve.points.begin() +
                           static_cast<std::ptrdiff_t>(index));
    }
}

std::size_t insert_gradient_stop(ParticleGradient& gradient, float offset) {
    offset = std::clamp(offset, 0.0F, 1.0F);
    const ParticleGradientStop stop{offset,
                                    sample_particle_gradient(gradient, offset)};
    const auto position = std::ranges::upper_bound(
        gradient.stops, offset, {}, &ParticleGradientStop::offset);
    const auto index = static_cast<std::size_t>(
        std::distance(gradient.stops.begin(), position));
    gradient.stops.insert(position, stop);
    return index;
}

std::size_t move_gradient_stop(ParticleGradient& gradient, GradientMove move) {
    const std::size_t index = move.index;
    if (index >= gradient.stops.size()) {
        return index;
    }
    ParticleGradientStop moved = gradient.stops[index];
    moved.offset = std::clamp(move.offset, 0.0F, 1.0F);
    gradient.stops.erase(gradient.stops.begin() +
                         static_cast<std::ptrdiff_t>(index));
    const auto position = std::ranges::upper_bound(
        gradient.stops, moved.offset, {}, &ParticleGradientStop::offset);
    const auto placed = static_cast<std::size_t>(
        std::distance(gradient.stops.begin(), position));
    gradient.stops.insert(position, moved);
    return placed;
}

void erase_gradient_stop(ParticleGradient& gradient, std::size_t index) {
    if (index < gradient.stops.size()) {
        gradient.stops.erase(gradient.stops.begin() +
                             static_cast<std::ptrdiff_t>(index));
    }
}

bool curve_editor(const char* id, ParticleCurve& curve, CurveRange range) {
    ImGui::PushID(id);
    bool changed = false;
    ImGuiStorage* storage = ImGui::GetStateStorage();
    const ImGuiID drag_id = ImGui::GetID("drag");
    CurveCanvas canvas{
        ImGui::GetCursorScreenPos(),
        ImVec2{std::max(ImGui::GetContentRegionAvail().x, 60.0F), curve_height},
        range};
    ImGui::InvisibleButton("canvas", canvas.size,
                           ImGuiButtonFlags_MouseButtonLeft |
                               ImGuiButtonFlags_MouseButtonRight);
    const ImVec2 mouse = ImGui::GetMousePos();
    int hovered = ImGui::IsItemHovered() || ImGui::IsItemActive()
                      ? nearest_point(curve, canvas, mouse)
                      : no_drag;
    int dragging = storage->GetInt(drag_id, no_drag);
    if (ImGui::IsItemActivated() &&
        ImGui::IsMouseClicked(ImGuiMouseButton_Left)) {
        dragging = hovered;
        if (dragging == no_drag &&
            ImGui::IsMouseDoubleClicked(ImGuiMouseButton_Left)) {
            dragging = static_cast<int>(
                insert_curve_point(curve, canvas.to_point(mouse)));
            changed = true;
        }
    }
    if (ImGui::IsItemActive() && ImGui::IsMouseDown(ImGuiMouseButton_Left) &&
        dragging != no_drag) {
        move_curve_point(curve, static_cast<std::size_t>(dragging),
                         canvas.to_point(mouse));
        changed = true;
    }
    if (!ImGui::IsItemActive()) {
        dragging = no_drag;
    }
    if (ImGui::IsItemHovered() &&
        ImGui::IsMouseClicked(ImGuiMouseButton_Right) && hovered != no_drag) {
        erase_curve_point(curve, static_cast<std::size_t>(hovered));
        hovered = no_drag;
        dragging = no_drag;
        changed = true;
    }
    storage->SetInt(drag_id, dragging);
    draw_curve(ImGui::GetWindowDrawList(), curve, canvas,
               dragging != no_drag ? dragging : hovered);
    if (ImGui::IsItemHovered() && hovered != no_drag) {
        const ParticleCurvePoint& point =
            curve.points[static_cast<std::size_t>(hovered)];
        ImGui::SetTooltip("%.2f: %.3f", point.offset, point.value);
    }

    bool smooth = curve.interpolation == ParticleCurveInterpolation::Smooth;
    if (ImGui::Checkbox("Smooth", &smooth)) {
        curve.interpolation = smooth ? ParticleCurveInterpolation::Smooth
                                     : ParticleCurveInterpolation::Linear;
        changed = true;
    }
    const float top = std::clamp(1.0F, range.low, range.high);
    const float bottom = std::clamp(0.0F, range.low, range.high);
    struct Preset {
        const char* label;
        std::array<ParticleCurvePoint, 3> points;
        std::size_t count;
    };
    const std::array presets{
        Preset{"Rise", {{{0.0F, bottom}, {1.0F, top}, {}}}, 2},
        Preset{"Fall", {{{0.0F, top}, {1.0F, bottom}, {}}}, 2},
        Preset{"Bell", {{{0.0F, bottom}, {0.5F, top}, {1.0F, bottom}}}, 3},
    };
    for (const Preset& preset : presets) {
        ImGui::SameLine();
        if (ImGui::SmallButton(preset.label)) {
            curve.points.assign(preset.points.begin(),
                                preset.points.begin() +
                                    static_cast<std::ptrdiff_t>(preset.count));
            changed = true;
        }
    }
    ImGui::SameLine();
    if (ImGui::SmallButton("Clear")) {
        curve.points.clear();
        changed = true;
    }
    ImGui::PopID();
    return changed;
}

bool gradient_editor(const char* id, ParticleGradient& gradient) {
    ImGui::PushID(id);
    bool changed = false;
    ImGuiStorage* storage = ImGui::GetStateStorage();
    const ImGuiID selected_id = ImGui::GetID("selected");
    const ImGuiID drag_id = ImGui::GetID("drag");
    const ImVec2 min = ImGui::GetCursorScreenPos();
    const float width = std::max(ImGui::GetContentRegionAvail().x, 60.0F);
    const ImVec2 bar_max{min.x + width, min.y + gradient_height};
    ImGui::InvisibleButton(
        "bar", ImVec2{width, gradient_height + marker_height},
        ImGuiButtonFlags_MouseButtonLeft | ImGuiButtonFlags_MouseButtonRight);
    const ImVec2 mouse = ImGui::GetMousePos();
    const float mouse_offset =
        std::clamp((mouse.x - min.x) / width, 0.0F, 1.0F);
    int hovered = no_drag;
    float best = pick_radius;
    for (std::size_t index = 0; index < gradient.stops.size(); ++index) {
        const float x = min.x + (gradient.stops[index].offset * width);
        if (std::abs(x - mouse.x) <= best) {
            best = std::abs(x - mouse.x);
            hovered = static_cast<int>(index);
        }
    }
    int selected = storage->GetInt(selected_id, no_drag);
    int dragging = storage->GetInt(drag_id, no_drag);
    if (ImGui::IsItemActivated() &&
        ImGui::IsMouseClicked(ImGuiMouseButton_Left)) {
        if (hovered != no_drag) {
            selected = hovered;
            dragging = hovered;
        } else if (ImGui::IsMouseDoubleClicked(ImGuiMouseButton_Left)) {
            selected =
                static_cast<int>(insert_gradient_stop(gradient, mouse_offset));
            dragging = selected;
            changed = true;
        }
    }
    if (ImGui::IsItemActive() && dragging != no_drag &&
        ImGui::IsMouseDragging(ImGuiMouseButton_Left)) {
        dragging = static_cast<int>(move_gradient_stop(
            gradient,
            GradientMove{static_cast<std::size_t>(dragging), mouse_offset}));
        selected = dragging;
        changed = true;
    }
    if (!ImGui::IsItemActive()) {
        dragging = no_drag;
    }
    if (ImGui::IsItemHovered() &&
        ImGui::IsMouseClicked(ImGuiMouseButton_Right) && hovered != no_drag) {
        erase_gradient_stop(gradient, static_cast<std::size_t>(hovered));
        selected = no_drag;
        dragging = no_drag;
        changed = true;
    }
    if (selected >= static_cast<int>(gradient.stops.size())) {
        selected = no_drag;
    }

    ImDrawList* list = ImGui::GetWindowDrawList();
    draw_gradient(list, gradient, min, bar_max);
    list->AddRect(min, bar_max, palette().border);
    for (std::size_t index = 0; index < gradient.stops.size(); ++index) {
        const float x = min.x + (gradient.stops[index].offset * width);
        const bool active = static_cast<int>(index) == selected;
        const ImVec2 tip{x, bar_max.y};
        list->AddTriangleFilled(
            tip, ImVec2{x - 5.0F, bar_max.y + marker_height},
            ImVec2{x + 5.0F, bar_max.y + marker_height},
            active ? palette().accent : palette().text_secondary);
    }
    storage->SetInt(selected_id, selected);
    storage->SetInt(drag_id, dragging);

    if (selected != no_drag) {
        ParticleGradientStop& stop =
            gradient.stops[static_cast<std::size_t>(selected)];
        std::array<float, 4> rgba{stop.value.color.r, stop.value.color.g,
                                  stop.value.color.b, stop.value.alpha};
        if (ImGui::ColorEdit4("##stop", rgba.data(),
                              ImGuiColorEditFlags_Float |
                                  ImGuiColorEditFlags_AlphaBar |
                                  ImGuiColorEditFlags_AlphaPreviewHalf)) {
            stop.value.color = Color{rgba[0], rgba[1], rgba[2]};
            stop.value.alpha = rgba[3];
            changed = true;
        }
        float offset = stop.offset;
        ImGui::SetNextItemWidth(-FLT_MIN);
        if (ImGui::SliderFloat("##offset", &offset, 0.0F, 1.0F, "at %.2f")) {
            selected = static_cast<int>(move_gradient_stop(
                gradient,
                GradientMove{static_cast<std::size_t>(selected), offset}));
            storage->SetInt(selected_id, selected);
            changed = true;
        }
    } else {
        ImGui::TextDisabled(gradient.empty()
                                ? "Double-click to add a colour stop"
                                : "Select a stop; right-click removes it");
    }
    ImGui::PopID();
    return changed;
}

} // namespace voxel::editor
