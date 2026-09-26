#include "app/subsystem.hpp"
#include "subsystems/particles/particle_effect_editor.hpp"
#include "subsystems/particles/particle_widgets.hpp"
#include "tests/check.hpp"

#include <filesystem>
#include <memory>
#include <string_view>
#include <system_error>
#include <voxel/component_type.hpp>
#include <voxel/particle_effect.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::editor::test {
namespace {

[[nodiscard]] bool has_panel(const SubsystemRegistry& registry,
                             std::string_view id) {
    for (const std::unique_ptr<PanelContribution>& panel : registry.panels()) {
        if (panel->id() == id) {
            return true;
        }
    }
    return false;
}

void test_curve_edits() {
    ParticleCurve curve;
    VOXEL_CHECK(insert_curve_point(curve, ParticleCurvePoint{0.5F, 1.0F}) == 0);
    VOXEL_CHECK(insert_curve_point(curve, ParticleCurvePoint{0.0F, 0.0F}) == 0);
    VOXEL_CHECK(insert_curve_point(curve, ParticleCurvePoint{2.0F, 0.5F}) == 2);
    VOXEL_CHECK(approx(curve.points.back().offset, 1.0F));
    move_curve_point(curve, 1, ParticleCurvePoint{1.5F, 3.0F});
    VOXEL_CHECK(approx(curve.points[1].offset, 1.0F));
    VOXEL_CHECK(approx(curve.points[1].value, 3.0F));
    move_curve_point(curve, 1, ParticleCurvePoint{-1.0F, 2.0F});
    VOXEL_CHECK(approx(curve.points[1].offset, 0.0F));
    erase_curve_point(curve, 0);
    erase_curve_point(curve, 9);
    VOXEL_CHECK(curve.points.size() == 2);
}

void test_gradient_edits() {
    ParticleGradient gradient;
    VOXEL_CHECK(insert_gradient_stop(gradient, 0.0F) == 0);
    gradient.stops.front().value = ParticleColor{Color{1.0F, 0.0F, 0.0F}, 1.0F};
    VOXEL_CHECK(insert_gradient_stop(gradient, 1.0F) == 1);
    gradient.stops.back().value = ParticleColor{Color{0.0F, 0.0F, 1.0F}, 0.0F};
    const std::size_t middle = insert_gradient_stop(gradient, 0.5F);
    VOXEL_CHECK(middle == 1);
    VOXEL_CHECK(approx(gradient.stops[middle].value.color.r, 0.5F));
    VOXEL_CHECK(approx(gradient.stops[middle].value.alpha, 0.5F));
    VOXEL_CHECK(move_gradient_stop(gradient, GradientMove{0, 0.75F}) == 1);
    VOXEL_CHECK(approx(gradient.stops.front().offset, 0.5F));
    erase_gradient_stop(gradient, 0);
    VOXEL_CHECK(gradient.stops.size() == 2);
}

} // namespace

void test_particle_editor() {
    SubsystemRegistry subsystems;
    register_builtin_subsystems(subsystems);
    VOXEL_CHECK(subsystems.inspector(component_keys::particle_emitter) !=
                nullptr);
    VOXEL_CHECK(subsystems.has_gizmo(component_keys::particle_emitter));
    VOXEL_CHECK(has_panel(subsystems, "particle_effect"));
    for (const std::unique_ptr<PanelContribution>& panel :
         subsystems.panels()) {
        if (panel->id() == "particle_effect") {
            bool* shown = panel->visible();
            *shown = false;
            open_particle_effect("fx/sparks.particles");
            VOXEL_CHECK(*shown);
            open_particle_effect({});
        }
    }
    VOXEL_CHECK(entry_kind_of("fx/smoke.particles") == EntryKind::Particles);
    VOXEL_CHECK(is_placeable_entry(EntryKind::Particles));

    const std::filesystem::path root =
        std::filesystem::temp_directory_path() / "voxel_editor_particles";
    std::error_code failed;
    std::filesystem::remove_all(root, failed);
    std::filesystem::create_directories(root, failed);
    const std::filesystem::path path = root / "smoke.particles";
    VOXEL_CHECK(create_document_asset(path, DocumentAssetKind::Particles).ok);
    VOXEL_CHECK(std::filesystem::exists(root / "smoke.particles.meta", failed));
    VOXEL_CHECK(load_particle_effect(path).id.valid());
    std::filesystem::remove_all(root, failed);

    test_curve_edits();
    test_gradient_edits();
}

} // namespace voxel::editor::test
