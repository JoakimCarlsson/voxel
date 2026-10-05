#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <voxel/math.hpp>

namespace voxel {

/**
 * Voxel palette index; 0 is empty and ranges map to material types.
 */
using MaterialId = std::uint8_t;

/**
 * Physical material families, selected by palette band.
 */
enum class MaterialType : std::uint8_t {
    Empty,
    Unphysical,
    Foliage,
    Glass,
    Ice,
    Plastic,
    Wood,
    Dirt,
    Plaster,
    Brick,
    Concrete,
    WeakMetal,
    HardMetal,
    HeavyMetal,
    Rock,
    Unbreakable,
};

/**
 * Number of material types.
 */
inline constexpr std::size_t material_type_count = 16;

/**
 * Physical and shading properties of a palette entry.
 */
struct Material {
    Color color{};
    float density{1000.0F};
    float strength{std::numeric_limits<float>::infinity()};
    float friction{0.6F};
    float restitution{};
    float rolling_resistance{};
    float emissive{};
    float roughness{1.0F};
    float metallic{};
    float transmission{};
};

/**
 * A palette range ending at last (inclusive) that belongs to a material type.
 */
struct MaterialBand {
    MaterialId last{};
    MaterialType type{MaterialType::Empty};
};

/**
 * Palette bands in ascending order; each begins after the previous one ends.
 */
inline constexpr std::array<MaterialBand, 15> material_bands{{
    {8, MaterialType::Unphysical},
    {16, MaterialType::Foliage},
    {24, MaterialType::Glass},
    {32, MaterialType::Ice},
    {48, MaterialType::Plastic},
    {72, MaterialType::Wood},
    {88, MaterialType::Dirt},
    {112, MaterialType::Plaster},
    {136, MaterialType::Brick},
    {168, MaterialType::Concrete},
    {184, MaterialType::WeakMetal},
    {208, MaterialType::HardMetal},
    {224, MaterialType::HeavyMetal},
    {248, MaterialType::Rock},
    {255, MaterialType::Unbreakable},
}};

/**
 * @brief Returns the material type of a palette id; 0 is Empty.
 */
[[nodiscard]] constexpr MaterialType material_type(MaterialId id) noexcept {
    if (id == 0) {
        return MaterialType::Empty;
    }
    for (const MaterialBand& band : material_bands) {
        if (id <= band.last) {
            return band.type;
        }
    }
    return MaterialType::Unbreakable;
}

/**
 * @brief Reports whether an id is neither Empty nor Unphysical.
 */
[[nodiscard]] constexpr bool material_is_solid(MaterialId id) noexcept {
    const MaterialType type = material_type(id);
    return type != MaterialType::Empty && type != MaterialType::Unphysical;
}

/**
 * @brief Returns the default properties of a material type.
 */
[[nodiscard]] constexpr Material material_preset(MaterialType type) noexcept {
    constexpr float infinite = std::numeric_limits<float>::infinity();
    switch (type) {
    case MaterialType::Empty:
        return Material{};
    case MaterialType::Unphysical:
        return Material{.color = Color{0.70F, 0.70F, 0.72F},
                        .density = 0.0F,
                        .strength = infinite,
                        .friction = 0.0F,
                        .restitution = 0.0F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 1.0F,
                        .metallic = 0.0F};
    case MaterialType::Foliage:
        return Material{.color = Color{0.24F, 0.42F, 0.16F},
                        .density = 200.0F,
                        .strength = 20.0e3F,
                        .friction = 0.70F,
                        .restitution = 0.0F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.90F,
                        .metallic = 0.0F};
    case MaterialType::Glass:
        return Material{.color = Color{0.78F, 0.86F, 0.88F},
                        .density = 2500.0F,
                        .strength = 40.0e3F,
                        .friction = 0.35F,
                        .restitution = 0.15F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.05F,
                        .metallic = 0.0F,
                        .transmission = 0.75F};
    case MaterialType::Ice:
        return Material{.color = Color{0.72F, 0.85F, 0.92F},
                        .density = 900.0F,
                        .strength = 60.0e3F,
                        .friction = 0.08F,
                        .restitution = 0.05F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.20F,
                        .metallic = 0.0F};
    case MaterialType::Plastic:
        return Material{.color = Color{0.85F, 0.32F, 0.22F},
                        .density = 1000.0F,
                        .strength = 120.0e3F,
                        .friction = 0.45F,
                        .restitution = 0.25F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.40F,
                        .metallic = 0.0F};
    case MaterialType::Wood:
        return Material{.color = Color{0.52F, 0.35F, 0.18F},
                        .density = 600.0F,
                        .strength = 250.0e3F,
                        .friction = 0.60F,
                        .restitution = 0.10F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.80F,
                        .metallic = 0.0F};
    case MaterialType::Dirt:
        return Material{.color = Color{0.36F, 0.27F, 0.18F},
                        .density = 1500.0F,
                        .strength = 150.0e3F,
                        .friction = 0.85F,
                        .restitution = 0.0F,
                        .rolling_resistance = 0.02F,
                        .emissive = 0.0F,
                        .roughness = 1.0F,
                        .metallic = 0.0F};
    case MaterialType::Plaster:
        return Material{.color = Color{0.86F, 0.84F, 0.79F},
                        .density = 1200.0F,
                        .strength = 200.0e3F,
                        .friction = 0.70F,
                        .restitution = 0.0F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.95F,
                        .metallic = 0.0F};
    case MaterialType::Brick:
        return Material{.color = Color{0.55F, 0.24F, 0.18F},
                        .density = 1900.0F,
                        .strength = 600.0e3F,
                        .friction = 0.80F,
                        .restitution = 0.05F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.90F,
                        .metallic = 0.0F};
    case MaterialType::Concrete:
        return Material{.color = Color{0.62F, 0.62F, 0.60F},
                        .density = 2400.0F,
                        .strength = 1.2e6F,
                        .friction = 0.80F,
                        .restitution = 0.05F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.85F,
                        .metallic = 0.0F};
    case MaterialType::WeakMetal:
        return Material{.color = Color{0.56F, 0.57F, 0.58F},
                        .density = 7000.0F,
                        .strength = 900.0e3F,
                        .friction = 0.50F,
                        .restitution = 0.10F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.50F,
                        .metallic = 1.0F};
    case MaterialType::HardMetal:
        return Material{.color = Color{0.66F, 0.67F, 0.69F},
                        .density = 7800.0F,
                        .strength = 4.0e6F,
                        .friction = 0.45F,
                        .restitution = 0.15F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.35F,
                        .metallic = 1.0F};
    case MaterialType::HeavyMetal:
        return Material{.color = Color{0.44F, 0.45F, 0.47F},
                        .density = 7900.0F,
                        .strength = 12.0e6F,
                        .friction = 0.45F,
                        .restitution = 0.15F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.30F,
                        .metallic = 1.0F};
    case MaterialType::Rock:
        return Material{.color = Color{0.45F, 0.44F, 0.42F},
                        .density = 2700.0F,
                        .strength = 2.0e6F,
                        .friction = 0.85F,
                        .restitution = 0.05F,
                        .rolling_resistance = 0.0F,
                        .emissive = 0.0F,
                        .roughness = 0.95F,
                        .metallic = 0.0F};
    case MaterialType::Unbreakable:
        break;
    }
    return Material{.color = Color{0.30F, 0.30F, 0.32F},
                    .density = 2400.0F,
                    .strength = infinite,
                    .friction = 0.80F,
                    .restitution = 0.05F,
                    .rolling_resistance = 0.0F,
                    .emissive = 0.0F,
                    .roughness = 0.90F,
                    .metallic = 0.0F};
}

/**
 * @brief Returns the default properties of the type an id belongs to.
 */
[[nodiscard]] constexpr Material default_material(MaterialId id) noexcept {
    return material_preset(material_type(id));
}

/**
 * @brief Returns the lower-case display name of a material type.
 */
[[nodiscard]] constexpr const char*
material_type_name(MaterialType type) noexcept {
    switch (type) {
    case MaterialType::Empty:
        return "empty";
    case MaterialType::Unphysical:
        return "unphysical";
    case MaterialType::Foliage:
        return "foliage";
    case MaterialType::Glass:
        return "glass";
    case MaterialType::Ice:
        return "ice";
    case MaterialType::Plastic:
        return "plastic";
    case MaterialType::Wood:
        return "wood";
    case MaterialType::Dirt:
        return "dirt";
    case MaterialType::Plaster:
        return "plaster";
    case MaterialType::Brick:
        return "brick";
    case MaterialType::Concrete:
        return "concrete";
    case MaterialType::WeakMetal:
        return "weak metal";
    case MaterialType::HardMetal:
        return "hard metal";
    case MaterialType::HeavyMetal:
        return "heavy metal";
    case MaterialType::Rock:
        return "rock";
    case MaterialType::Unbreakable:
        break;
    }
    return "unbreakable";
}

/**
 * @brief Returns the first palette id of a type's band, or 0 if the type has no
 * band.
 */
[[nodiscard]] constexpr MaterialId
material_band_first(MaterialType type) noexcept {
    MaterialId first = 1;
    for (const MaterialBand& band : material_bands) {
        if (band.type == type) {
            return first;
        }
        first = static_cast<MaterialId>(band.last + 1);
    }
    return 0;
}

} // namespace voxel
