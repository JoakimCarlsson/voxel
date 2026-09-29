#include "output/writer.hpp"
#include "tests/check.hpp"
#include "tests/project_fixture.hpp"

#include <string>
#include <voxel/particle_effect.hpp>

namespace voxel::cli::test {

void test_particle_effects() {
    const TempProject project{"particles"};

    const Execution made =
        project.run({"particles", "new", "fx/smoke.particles"});
    VOXEL_CHECK(made.result.ok());
    VOXEL_CHECK(count_at(made.result.value, "problems") == 0);
    VOXEL_CHECK(
        !project.run({"particles", "new", "fx/smoke.particles"}).result.ok());
    const Execution misnamed =
        project.run({"particles", "new", "fx/smoke.txt"});
    VOXEL_CHECK(misnamed.result.error_key() == "bad_extension");

    VOXEL_CHECK(
        project
            .run({"particles", "set", "fx/smoke.particles", "amount=120",
                  "draw.sprite=smoke", "draw.shading=volumetric",
                  "one_shot=true", "emission.box_extents=1,2,3",
                  "parameters.scale.maximum=2.5"})
            .result.ok());
    const ParticleEffectAsset written =
        load_particle_effect(project.root() / "fx" / "smoke.particles");
    VOXEL_CHECK(written.amount == 120);
    VOXEL_CHECK(written.draw.sprite == ParticleSprite::Smoke);
    VOXEL_CHECK(written.draw.shading == ParticleShading::Volumetric);
    VOXEL_CHECK(written.one_shot);
    VOXEL_CHECK(written.emission.box_extents == (Vec3{1.0F, 2.0F, 3.0F}));
    VOXEL_CHECK(written.parameter(ParticleParameterId::Scale).maximum == 2.5F);
    VOXEL_CHECK(written.id.valid());

    VOXEL_CHECK(
        project
            .run(
                {"particles", "set", "fx/smoke.particles",
                 R"(alpha_curve={"interpolation":"smooth","points":[[0,0],[0.5,1],[1,0]]})"})
            .result.ok());
    VOXEL_CHECK(load_particle_effect(project.root() / "fx" / "smoke.particles")
                    .alpha_curve.points.size() == 3);
    VOXEL_CHECK(
        project
            .run({"particles", "set", "fx/smoke.particles",
                  R"(parameters.scale.curve={"points":[[0,0.5],[1,2]]})"})
            .result.ok());
    VOXEL_CHECK(load_particle_effect(project.root() / "fx" / "smoke.particles")
                    .parameter(ParticleParameterId::Scale)
                    .curve.points.size() == 2);

    VOXEL_CHECK(
        project.run({"particles", "new", "fx/puff.particles"}).result.ok());
    VOXEL_CHECK(project
                    .run({"particles", "set", "fx/smoke.particles",
                          "sub_emitter.mode=at_end",
                          "sub_emitter.effect=fx/puff.particles"})
                    .result.ok());
    VOXEL_CHECK(load_particle_effect(project.root() / "fx" / "smoke.particles")
                    .sub_emitter.effect.last_known_path == "fx/puff.particles");
    VOXEL_CHECK(project
                    .run({"particles", "set", "fx/smoke.particles",
                          "sub_emitter.effect=fx/missing.particles"})
                    .result.error_key() == "bad_value");
    VOXEL_CHECK(
        project
            .run({"particles", "set", "fx/smoke.particles",
                  "sub_emitter.mode=disabled", "sub_emitter.effect=none"})
            .result.ok());
    const Execution unknown = project.run(
        {"particles", "set", "fx/smoke.particles", "draw.wobble=3"});
    VOXEL_CHECK(unknown.result.error_key() == "unknown_key");
    const Execution bad = project.run(
        {"particles", "set", "fx/smoke.particles", "lifetime=long"});
    VOXEL_CHECK(bad.result.error_key() == "bad_value");
    const Execution misspelt = project.run(
        {"particles", "set", "fx/smoke.particles", "draw.sprite=smok"});
    VOXEL_CHECK(misspelt.result.error_key() == "bad_value");
    const Execution invalid =
        project.run({"particles", "set", "fx/smoke.particles", "amount=0"});
    VOXEL_CHECK(invalid.result.error_key() == "invalid_effect");
    VOXEL_CHECK(load_particle_effect(project.root() / "fx" / "smoke.particles")
                    .amount == 120);

    VOXEL_CHECK(project
                    .run({"particles", "set", "fx/smoke.particles",
                          "field.enabled=true", "field.extents=30,20,30",
                          "field.density=2.5", "field.velocity=0,-6,0",
                          "field.cover=ignore", "draw.shading=analytic",
                          "draw.layer=sharp", "draw.sprite=streak"})
                    .result.ok());
    const ParticleEffectAsset field =
        load_particle_effect(project.root() / "fx" / "smoke.particles");
    VOXEL_CHECK(field.field.enabled);
    VOXEL_CHECK(field.field.extents == (Vec3{30.0F, 20.0F, 30.0F}));
    VOXEL_CHECK(field.field.density == 2.5F);
    VOXEL_CHECK(field.field.velocity == (Vec3{0.0F, -6.0F, 0.0F}));
    VOXEL_CHECK(field.field.cover == ParticleFieldCover::Ignore);
    VOXEL_CHECK(field.draw.layer == ParticleLayer::Sharp);
    VOXEL_CHECK(field.draw.shading == ParticleShading::Analytic);
    VOXEL_CHECK(field.draw.sprite == ParticleSprite::Streak);
    const Execution thin = project.run(
        {"particles", "set", "fx/smoke.particles", "field.extents=0.1,20,30"});
    VOXEL_CHECK(thin.result.error_key() == "invalid_effect");
    const Execution direction = project.run(
        {"particles", "set", "fx/smoke.particles", "field.cover=sideways"});
    VOXEL_CHECK(direction.result.error_key() == "bad_value");
    VOXEL_CHECK(project
                    .run({"particles", "set", "fx/smoke.particles",
                          "field.enabled=false", "draw.shading=volumetric",
                          "draw.layer=scene", "draw.sprite=smoke"})
                    .result.ok());

    const Execution dry = project.run(
        {"particles", "set", "fx/smoke.particles", "amount=5", "--dry-run"});
    VOXEL_CHECK(dry.result.ok());
    VOXEL_CHECK(load_particle_effect(project.root() / "fx" / "smoke.particles")
                    .amount == 120);

    const Execution shown =
        project.run({"particles", "show", "fx/smoke.particles"});
    VOXEL_CHECK(shown.result.ok());
    VOXEL_CHECK(number_at(at(shown.result.value, "effect"), "amount") == 120);

    const Execution listed =
        project.run({"asset", "show", "fx/smoke.particles"});
    VOXEL_CHECK(text_at(listed.result.value, "kind") == "particles");

    const Execution placed =
        project.run({"entity", "create", "scenes/main.scene", "--asset",
                     "fx/smoke.particles", "--name", "Smoke"});
    VOXEL_CHECK(placed.result.ok());
    const Execution rejected =
        project.run({"particles", "show", "scenes/main.scene"});
    VOXEL_CHECK(rejected.result.error_key() == "not_a_particle_effect");
}

} // namespace voxel::cli::test
