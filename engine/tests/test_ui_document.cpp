#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <filesystem>
#include <voxel/asset_library.hpp>
#include <voxel/document_file.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_realization.hpp>
#include <voxel/ui_container.hpp>
#include <voxel/ui_range.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] ComponentRecord widget(const ComponentRegistry& registry,
                                     std::string_view key) {
    return make_component(*registry.find(key));
}

[[nodiscard]] UiAsset hud_document(const ComponentRegistry& registry,
                                   Guid& bar_id) {
    UiAsset asset;
    asset.id = generate_guid();

    EntityRecord root = make_entity("Root");
    ComponentRecord margin =
        widget(registry, component_keys::ui_margin_container);
    margin.set("preset", make_enum("full_rect"));
    margin.set("margin_left", make_float(16.0F));
    margin.set("margin_top", make_float(8.0F));
    margin.set("margin_right", make_float(16.0F));
    margin.set("margin_bottom", make_float(8.0F));
    root.components.push_back(std::move(margin));

    EntityRecord column = make_entity("Column");
    column.parent = root.id;
    ComponentRecord box = widget(registry, component_keys::ui_box_container);
    box.set("vertical", make_bool(true));
    box.set("separation", make_float(4.0F));
    column.components.push_back(std::move(box));

    EntityRecord health = make_entity("Health");
    health.parent = column.id;
    ComponentRecord bar = widget(registry, component_keys::ui_progress_bar);
    bar.set("maximum", make_float(200.0F));
    bar.set("value", make_float(50.0F));
    bar.set("min_height", make_float(20.0F));
    bar.set("show_percentage", make_bool(false));
    health.components.push_back(std::move(bar));
    bar_id = health.id;

    EntityRecord ammo = make_entity("Ammo");
    ammo.parent = column.id;
    ComponentRecord label = widget(registry, component_keys::ui_label);
    label.set("text", make_string("12 / 48"));
    label.set("align", make_enum("right"));
    ammo.components.push_back(std::move(label));

    asset.content.entities.push_back(std::move(root));
    asset.content.entities.push_back(std::move(column));
    asset.content.entities.push_back(std::move(health));
    asset.content.entities.push_back(std::move(ammo));
    return asset;
}

} // namespace

void test_ui_document() {
    Fixture fixture;
    Guid bar_id{};
    const UiAsset asset = hud_document(fixture.registry, bar_id);

    {
        const UiAsset parsed = read_ui_text(write_ui_text(asset));
        VOXEL_CHECK(parsed.content == asset.content);
        VOXEL_CHECK(throws<std::exception>([&] {
            static_cast<void>(read_prefab_text(write_ui_text(asset)));
        }));
    }

    Scene scene;
    scene.ui().set_viewport_size({640.0F, 480.0F});
    const RealizeInput input{scene, fixture.assets, fixture.registry};
    const Realization realized =
        realize_document(input, asset.content, RealizeConfig{"Hud"});
    VOXEL_CHECK(realized.diagnostics.empty());
    VOXEL_CHECK(realized.entities.size() == 4);

    scene.resolve_ui_hierarchy();
    scene.ui().update();

    const EntityHandle root =
        realized_entity(realized, {}, asset.content.entities[0].id);
    const EntityHandle column =
        realized_entity(realized, {}, asset.content.entities[1].id);
    const EntityHandle health = realized_entity(realized, {}, bar_id);

    auto* margin =
        dynamic_cast<ui::MarginContainer*>(scene.find_ui_control(root));
    auto* box = dynamic_cast<ui::BoxContainer*>(scene.find_ui_control(column));
    auto* bar = dynamic_cast<ui::ProgressBar*>(scene.find_ui_control(health));
    VOXEL_CHECK(margin != nullptr);
    VOXEL_CHECK(box != nullptr);
    VOXEL_CHECK(bar != nullptr);
    if (margin == nullptr || box == nullptr || bar == nullptr) {
        return;
    }

    VOXEL_CHECK(margin->name() == "Root");
    VOXEL_CHECK(scene.ui().root().find("Ammo") != nullptr);
    VOXEL_CHECK(box->parent() == margin);
    VOXEL_CHECK(bar->parent() == box);
    VOXEL_CHECK(approx(margin->size(), Vec2{640.0F, 480.0F}));
    VOXEL_CHECK(approx(box->position(), Vec2{16.0F, 8.0F}));
    VOXEL_CHECK(approx(box->size(), Vec2{608.0F, 464.0F}));
    VOXEL_CHECK(approx(bar->size().y, 20.0F));
    VOXEL_CHECK(approx(static_cast<float>(bar->value()), 50.0F));
    VOXEL_CHECK(approx(static_cast<float>(bar->ratio()), 0.25F));

    const auto* label = dynamic_cast<const ui::Label*>(scene.find_ui_control(
        realized_entity(realized, {}, asset.content.entities[3].id)));
    VOXEL_CHECK(label != nullptr);
    if (label != nullptr) {
        VOXEL_CHECK(label->text() == "12 / 48");
        VOXEL_CHECK(label->horizontal_alignment() ==
                    ui::HorizontalAlignment::Right);
    }

    destroy_realization(scene, realized);
    VOXEL_CHECK(scene.find_ui_control(root) == nullptr);
    VOXEL_CHECK(scene.ui().root().children().empty());

    {
        const std::filesystem::path root_path =
            std::filesystem::temp_directory_path() /
            ("voxel-ui-" + to_string(generate_guid()));
        std::filesystem::create_directories(root_path / "ui");
        static_cast<void>(save_ui(asset, root_path / "ui/hud.ui"));

        AssetLibrary library{root_path};
        library.index().scan();

        SceneAsset level;
        PrefabInstanceRecord placed;
        placed.id = generate_guid();
        placed.name = "Hud";
        placed.prefab =
            AssetReference{library.index().id_for("ui/hud.ui"), "ui/hud.ui"};
        level.content.instances.push_back(std::move(placed));

        Scene game;
        game.ui().set_viewport_size({640.0F, 480.0F});
        const Realization live =
            realize_scene(RealizeInput{game, library, fixture.registry}, level);
        VOXEL_CHECK(live.diagnostics.empty());
        game.resolve_ui_hierarchy();
        game.ui().update();
        VOXEL_CHECK(game.ui().root().find("Ammo") != nullptr);
        VOXEL_CHECK(game.ui().root().find("Root") != nullptr);

        std::error_code failure;
        std::filesystem::remove_all(root_path, failure);
    }
}

} // namespace voxel::test
