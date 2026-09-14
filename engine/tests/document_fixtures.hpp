#pragma once

#include "tests/vox_bytes.hpp"

#include <string>
#include <utility>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/scene_asset.hpp>

namespace voxel::test {

[[nodiscard]] inline Bytes crate_vox_file() {
    Bytes children;
    put_size(children, GridDims{2, 2, 2});
    std::vector<VoxCell> cells;
    for (std::uint8_t x = 0; x < 2; ++x) {
        for (std::uint8_t y = 0; y < 2; ++y) {
            for (std::uint8_t z = 0; z < 2; ++z) {
                cells.push_back(VoxCell{x, y, z, 60});
            }
        }
    }
    put_voxels(children, cells);
    put_palette_ramp(children);
    return wrap(FileSpec{}, children);
}

struct Fixture {
    AssetLibrary assets;
    ComponentRegistry registry;
    Guid model_asset{generate_guid()};

    Fixture() : assets{std::filesystem::path{"."}} {
        register_builtin_component_types(registry);
        assets.add_vox_model("crates/wooden.vox",
                             read_vox_model(crate_vox_file()));
        assets.index().add(model_asset, "crates/wooden.vox");
    }

    [[nodiscard]] AssetReference model_reference() const {
        return AssetReference{model_asset, "crates/wooden.vox"};
    }

    [[nodiscard]] ComponentRecord model_component() const {
        ComponentRecord record =
            make_component(*registry.find(component_keys::voxel_model));
        record.set("asset", make_asset_ref(model_reference()));
        return record;
    }

    [[nodiscard]] ComponentRecord body_component(std::string mode) const {
        ComponentRecord record =
            make_component(*registry.find(component_keys::voxel_body));
        record.set("mode", make_enum(std::move(mode)));
        return record;
    }

    [[nodiscard]] ComponentRecord light_component() const {
        return make_component(*registry.find(component_keys::point_light));
    }

    [[nodiscard]] ComponentRecord camera_component() const {
        return make_component(*registry.find(component_keys::camera));
    }
};

[[nodiscard]] inline EntityDocument crate_document(const Fixture& fixture) {
    EntityDocument document;
    EntityRecord crate = make_entity("Crate");
    crate.components.push_back(fixture.model_component());
    crate.components.push_back(fixture.body_component("dynamic"));
    EntityRecord flame = make_entity("Flame");
    flame.parent = crate.id;
    flame.transform.origin = Vec3{0.0F, 1.0F, 0.0F};
    flame.components.push_back(fixture.light_component());
    document.entities.push_back(std::move(crate));
    document.entities.push_back(std::move(flame));
    return document;
}

} // namespace voxel::test
