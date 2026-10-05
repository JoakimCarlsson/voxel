//! Particle effect files: creating, editing, validating and showing them.

use std::path::Path;

use voxel_document::{
    FieldCover, Layer, ParticleEffect, Shading, Sprite, load_asset_meta, read_particle_text,
    read_text_file,
};
use voxel_math::Vec3;

use crate::common::{TempProject, at, count_at, good, number_at, text_at};

/// The scale parameter of an effect.
const SCALE: usize = 9;

/// Reads a particle effect file.
fn load_effect(path: &Path) -> ParticleEffect {
    let text = good(read_text_file(path), "reading an effect");
    let mut effect = good(read_particle_text(&text), "parsing an effect");
    if let Some(meta) = good(load_asset_meta(path), "reading the sidecar") {
        effect.id = meta.id;
    }
    effect
}

/// Creates effects, edits every kind of key and rejects bad values.
#[test]
fn particle_effects() {
    let project = TempProject::new("particles");
    let smoke = project.root().join("fx").join("smoke.particles");

    let made = project.run(&["particles", "new", "fx/smoke.particles"]);
    assert!(made.result.ok());
    assert_eq!(count_at(&made.result.value, "problems"), 0);
    assert!(
        !project
            .run(&["particles", "new", "fx/smoke.particles"])
            .result
            .ok()
    );
    let misnamed = project.run(&["particles", "new", "fx/smoke.txt"]);
    assert_eq!(misnamed.result.error_key(), "bad_extension");

    assert!(
        project
            .run(&[
                "particles",
                "set",
                "fx/smoke.particles",
                "amount=120",
                "draw.sprite=smoke",
                "draw.shading=volumetric",
                "one_shot=true",
                "emission.box_extents=1,2,3",
                "parameters.scale.maximum=2.5",
            ])
            .result
            .ok()
    );
    let written = load_effect(&smoke);
    assert_eq!(written.amount, 120);
    assert_eq!(written.draw.sprite, Sprite::Smoke);
    assert_eq!(written.draw.shading, Shading::Volumetric);
    assert!(written.one_shot);
    assert_eq!(
        written.emission.box_extents,
        Vec3 {
            x: 1.0,
            y: 2.0,
            z: 3.0
        }
    );
    assert_eq!(written.parameters[SCALE].maximum, 2.5);
    assert!(written.id.valid());

    assert!(
        project
            .run(&[
                "particles",
                "set",
                "fx/smoke.particles",
                r#"alpha_curve={"interpolation":"smooth","points":[[0,0],[0.5,1],[1,0]]}"#,
            ])
            .result
            .ok()
    );
    assert_eq!(load_effect(&smoke).alpha_curve.points.len(), 3);
    assert!(
        project
            .run(&[
                "particles",
                "set",
                "fx/smoke.particles",
                r#"parameters.scale.curve={"points":[[0,0.5],[1,2]]}"#,
            ])
            .result
            .ok()
    );
    assert_eq!(load_effect(&smoke).parameters[SCALE].curve.points.len(), 2);

    assert!(
        project
            .run(&["particles", "new", "fx/puff.particles"])
            .result
            .ok()
    );
    assert!(
        project
            .run(&[
                "particles",
                "set",
                "fx/smoke.particles",
                "sub_emitter.mode=at_end",
                "sub_emitter.effect=fx/puff.particles",
            ])
            .result
            .ok()
    );
    assert_eq!(
        load_effect(&smoke).sub_emitter.effect.last_known_path,
        "fx/puff.particles"
    );
    assert_eq!(
        project
            .run(&[
                "particles",
                "set",
                "fx/smoke.particles",
                "sub_emitter.effect=fx/missing.particles",
            ])
            .result
            .error_key(),
        "bad_value"
    );
    assert!(
        project
            .run(&[
                "particles",
                "set",
                "fx/smoke.particles",
                "sub_emitter.mode=disabled",
                "sub_emitter.effect=none",
            ])
            .result
            .ok()
    );
    let unknown = project.run(&["particles", "set", "fx/smoke.particles", "draw.wobble=3"]);
    assert_eq!(unknown.result.error_key(), "unknown_key");
    let bad = project.run(&["particles", "set", "fx/smoke.particles", "lifetime=long"]);
    assert_eq!(bad.result.error_key(), "bad_value");
    let misspelt = project.run(&["particles", "set", "fx/smoke.particles", "draw.sprite=smok"]);
    assert_eq!(misspelt.result.error_key(), "bad_value");
    let invalid = project.run(&["particles", "set", "fx/smoke.particles", "amount=0"]);
    assert_eq!(invalid.result.error_key(), "invalid_effect");
    assert_eq!(load_effect(&smoke).amount, 120);

    assert!(
        project
            .run(&[
                "particles",
                "set",
                "fx/smoke.particles",
                "field.enabled=true",
                "field.extents=30,20,30",
                "field.density=2.5",
                "field.velocity=0,-6,0",
                "field.cover=ignore",
                "draw.shading=analytic",
                "draw.layer=sharp",
                "draw.sprite=streak",
            ])
            .result
            .ok()
    );
    let field = load_effect(&smoke);
    assert!(field.field.enabled);
    assert_eq!(
        field.field.extents,
        Vec3 {
            x: 30.0,
            y: 20.0,
            z: 30.0
        }
    );
    assert_eq!(field.field.density, 2.5);
    assert_eq!(
        field.field.velocity,
        Vec3 {
            x: 0.0,
            y: -6.0,
            z: 0.0
        }
    );
    assert_eq!(field.field.cover, FieldCover::Ignore);
    assert_eq!(field.draw.layer, Layer::Sharp);
    assert_eq!(field.draw.shading, Shading::Analytic);
    assert_eq!(field.draw.sprite, Sprite::Streak);
    let thin = project.run(&[
        "particles",
        "set",
        "fx/smoke.particles",
        "field.extents=0.1,20,30",
    ]);
    assert_eq!(thin.result.error_key(), "invalid_effect");
    let direction = project.run(&[
        "particles",
        "set",
        "fx/smoke.particles",
        "field.cover=sideways",
    ]);
    assert_eq!(direction.result.error_key(), "bad_value");
    assert!(
        project
            .run(&[
                "particles",
                "set",
                "fx/smoke.particles",
                "field.enabled=false",
                "draw.shading=volumetric",
                "draw.layer=scene",
                "draw.sprite=smoke",
            ])
            .result
            .ok()
    );

    let dry = project.run(&[
        "particles",
        "set",
        "fx/smoke.particles",
        "amount=5",
        "--dry-run",
    ]);
    assert!(dry.result.ok());
    assert_eq!(load_effect(&smoke).amount, 120);

    let shown = project.run(&["particles", "show", "fx/smoke.particles"]);
    assert!(shown.result.ok());
    assert_eq!(number_at(at(&shown.result.value, "effect"), "amount"), 120);

    let listed = project.run(&["asset", "show", "fx/smoke.particles"]);
    assert_eq!(text_at(&listed.result.value, "kind"), "particles");

    let placed = project.run(&[
        "entity",
        "create",
        "scenes/main.scene",
        "--asset",
        "fx/smoke.particles",
        "--name",
        "Smoke",
    ]);
    assert!(placed.result.ok());
    let rejected = project.run(&["particles", "show", "scenes/main.scene"]);
    assert_eq!(rejected.result.error_key(), "not_a_particle_effect");
}
