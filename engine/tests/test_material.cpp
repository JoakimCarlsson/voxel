#include "tests/check.hpp"

#include <cstddef>
#include <cstdint>
#include <voxel/material.hpp>

namespace voxel::test {

namespace {

void test_bands_cover_every_id() {
    VOXEL_CHECK(material_type(0) == MaterialType::Empty);
    VOXEL_CHECK(material_bands.back().last == 255);

    bool contiguous = true;
    MaterialId previous = 0;
    for (const MaterialBand& band : material_bands) {
        contiguous = contiguous && band.last > previous;
        previous = band.last;
    }
    VOXEL_CHECK(contiguous);

    bool covered = true;
    for (std::size_t id = 1; id < 256; ++id) {
        const MaterialType type = material_type(static_cast<MaterialId>(id));
        covered = covered && type != MaterialType::Empty;
    }
    VOXEL_CHECK(covered);

    bool bands_agree = true;
    for (const MaterialBand& band : material_bands) {
        bands_agree =
            bands_agree && material_type(band.last) == band.type &&
            material_band_first(band.type) != 0 &&
            material_type(material_band_first(band.type)) == band.type;
    }
    VOXEL_CHECK(bands_agree);

    VOXEL_CHECK(material_type(material_band_first(MaterialType::Glass)) ==
                MaterialType::Glass);
    VOXEL_CHECK(material_band_first(MaterialType::Unphysical) == 1);
    VOXEL_CHECK(material_band_first(MaterialType::Foliage) == 9);
    VOXEL_CHECK(material_band_first(MaterialType::Unbreakable) == 249);
}

void test_defaults_follow_the_band() {
    bool matches = true;
    for (std::size_t id = 0; id < 256; ++id) {
        const auto material = static_cast<MaterialId>(id);
        const Material expected = material_preset(material_type(material));
        const Material actual = default_material(material);
        matches = matches && approx(actual.density, expected.density) &&
                  approx(actual.roughness, expected.roughness) &&
                  approx(actual.metallic, expected.metallic) &&
                  actual.strength == expected.strength;
    }
    VOXEL_CHECK(matches);
}

void test_solidity() {
    VOXEL_CHECK(!material_is_solid(0));
    VOXEL_CHECK(
        !material_is_solid(material_band_first(MaterialType::Unphysical)));
    VOXEL_CHECK(material_is_solid(material_band_first(MaterialType::Wood)));
    VOXEL_CHECK(material_is_solid(255));
    VOXEL_CHECK(
        approx(material_preset(MaterialType::Unphysical).density, 0.0F));
}

void test_strength_ordering() {
    const auto strength = [](MaterialType type) {
        return material_preset(type).strength;
    };
    VOXEL_CHECK(strength(MaterialType::Foliage) <
                strength(MaterialType::Glass));
    VOXEL_CHECK(strength(MaterialType::Glass) < strength(MaterialType::Ice));
    VOXEL_CHECK(strength(MaterialType::Ice) < strength(MaterialType::Plastic));
    VOXEL_CHECK(strength(MaterialType::Plastic) < strength(MaterialType::Wood));
    VOXEL_CHECK(strength(MaterialType::Wood) < strength(MaterialType::Brick));
    VOXEL_CHECK(strength(MaterialType::Brick) <
                strength(MaterialType::Concrete));
    VOXEL_CHECK(strength(MaterialType::Concrete) <
                strength(MaterialType::Rock));
    VOXEL_CHECK(strength(MaterialType::Rock) <
                strength(MaterialType::HardMetal));
    VOXEL_CHECK(strength(MaterialType::HardMetal) <
                strength(MaterialType::HeavyMetal));
    VOXEL_CHECK(std::isinf(strength(MaterialType::Unbreakable)));
    VOXEL_CHECK(std::isinf(strength(MaterialType::Unphysical)));

    VOXEL_CHECK(
        approx(material_preset(MaterialType::HardMetal).metallic, 1.0F));
    VOXEL_CHECK(approx(material_preset(MaterialType::Wood).metallic, 0.0F));
    VOXEL_CHECK(material_preset(MaterialType::Glass).roughness <
                material_preset(MaterialType::Plaster).roughness);
}

} // namespace

void test_material() {
    test_bands_cover_every_id();
    test_defaults_follow_the_band();
    test_solidity();
    test_strength_ordering();
}

} // namespace voxel::test
