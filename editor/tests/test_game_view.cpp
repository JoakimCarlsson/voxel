#include "tests/check.hpp"
#include "viewport/game_view.hpp"

#include <string_view>

namespace voxel::editor::test {
namespace {

[[nodiscard]] const GameResolution& by_label(const char* label) {
    for (const GameResolution& resolution : game_resolutions()) {
        if (std::string_view{resolution.label} == label) {
            return resolution;
        }
    }
    return game_resolution(0);
}

} // namespace

void test_game_view() {
    const ImVec2 origin{10.0F, 20.0F};
    const ImVec2 area{800.0F, 600.0F};

    const GameSurface free =
        fit_game_surface(origin, area, by_label("Free Aspect"), 1.0F);
    VOXEL_CHECK(approx(free.size.x, 800.0F));
    VOXEL_CHECK(approx(free.size.y, 600.0F));
    VOXEL_CHECK(approx(free.min.x, 10.0F));
    VOXEL_CHECK(approx(free.min.y, 20.0F));
    VOXEL_CHECK(approx(free.scale, 1.0F));

    const GameSurface wide =
        fit_game_surface(origin, area, by_label("16:9 Aspect"), 1.0F);
    VOXEL_CHECK(approx(wide.size.x, 800.0F));
    VOXEL_CHECK(approx(wide.size.y, 450.0F));
    VOXEL_CHECK(approx(wide.min.x, 10.0F));
    VOXEL_CHECK(approx(wide.min.y, 20.0F + 75.0F));

    const GameSurface tall = fit_game_surface(origin, ImVec2{400.0F, 600.0F},
                                              by_label("16:9 Aspect"), 1.0F);
    VOXEL_CHECK(approx(tall.size.x, 400.0F));
    VOXEL_CHECK(approx(tall.size.y, 225.0F));
    VOXEL_CHECK(approx(tall.min.y, 20.0F + 187.0F));

    const GameSurface qhd = fit_game_surface(ImVec2{}, ImVec2{1280.0F, 900.0F},
                                             by_label("QHD (2560x1440)"), 1.0F);
    VOXEL_CHECK(approx(qhd.scale, 0.5F));
    VOXEL_CHECK(approx(qhd.size.x, 1280.0F));
    VOXEL_CHECK(approx(qhd.size.y, 720.0F));

    const GameSurface small = fit_game_surface(
        ImVec2{}, ImVec2{4000.0F, 3000.0F}, by_label("WXGA (1366x768)"), 1.0F);
    VOXEL_CHECK(approx(small.scale, 1.0F));
    VOXEL_CHECK(approx(small.size.x, 1366.0F));
    VOXEL_CHECK(approx(small.size.y, 768.0F));

    const GameSurface zoomed = fit_game_surface(
        ImVec2{}, ImVec2{4000.0F, 3000.0F}, by_label("WXGA (1366x768)"), 2.0F);
    VOXEL_CHECK(approx(zoomed.scale, 2.0F));
    VOXEL_CHECK(approx(zoomed.size.x, 2732.0F));
    VOXEL_CHECK(approx(zoomed.min.x, 634.0F));

    const GameSurface capped = fit_game_surface(
        ImVec2{}, ImVec2{1280.0F, 900.0F}, by_label("QHD (2560x1440)"), 5.0F);
    VOXEL_CHECK(approx(capped.scale, 0.5F));
    VOXEL_CHECK(approx(capped.size.x, 1280.0F));
    VOXEL_CHECK(approx(capped.size.y, 720.0F));

    const GameSurface clamped =
        fit_game_surface(ImVec2{}, area, by_label("Free Aspect"), 4.0F);
    VOXEL_CHECK(approx(clamped.size.x, 800.0F));
    VOXEL_CHECK(approx(clamped.size.y, 600.0F));
    VOXEL_CHECK(approx(clamped.scale, 1.0F));

    const GameSurface collapsed =
        fit_game_surface(ImVec2{}, ImVec2{}, by_label("Free Aspect"), 1.0F);
    VOXEL_CHECK(collapsed.size.x >= 1.0F && collapsed.size.y >= 1.0F);

    VOXEL_CHECK(game_resolution(-1).label == game_resolutions().front().label);
    VOXEL_CHECK(game_resolution(999).label == game_resolutions().back().label);
}

} // namespace voxel::editor::test
