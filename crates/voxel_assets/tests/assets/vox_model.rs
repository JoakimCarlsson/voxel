//! The vox model: palette synthesis, objects, placements and failures.

use voxel_assets::{VoxModel, local_bounds};
use voxel_grid::{Grid, MaterialType, default_material, material_band_first, material_preset};
use voxel_math::Vec3;

use crate::bytes::{
    Bytes, put_chunk, put_group, put_index_map, put_material, put_palette, put_palette_ramp,
    put_shape, put_size, put_transform, put_voxels, wrap, wrap_default,
};

/// Whether two floats are equal within a small tolerance.
fn near(left: f32, right: f32) -> bool {
    (left - right).abs() < 1e-4
}

/// A file of one 2x3x4 model with a ramp palette and a single voxel.
fn single_model_file() -> Bytes {
    let mut children = Bytes::new();
    put_size(&mut children, [2, 3, 4]);
    put_voxels(&mut children, &[[1, 0, 0, 9]]);
    put_palette_ramp(&mut children);
    wrap_default(&children)
}

/// A model reads its extent in engine axes, its voxel and its palette.
#[test]
fn single_model() -> Result<(), String> {
    let model = VoxModel::read(&single_model_file())?;
    assert_eq!(model.objects().len(), 1);
    assert_eq!(model.placements().len(), 1);
    let object = &model.objects()[0];
    assert_eq!((object.dims.x, object.dims.y, object.dims.z), (2, 4, 3));
    assert_eq!(object.cells.len(), 24);
    assert_eq!(object.cells[17], 9);
    assert_eq!(object.cells.iter().filter(|cell| **cell != 0).count(), 1);

    let palette = model.palette();
    assert_eq!(palette.len(), 256);
    assert!(near(palette[1].color.r, 0.0));
    assert!(near(palette[9].color.r, 0.002_428_2));
    assert!(near(palette[201].color.r, 0.577_580));
    assert!(near(palette[9].color.g, 0.0));
    assert!(near(
        palette[9].density,
        material_preset(MaterialType::Foliage).density
    ));
    assert!(near(
        palette[137].density,
        material_preset(MaterialType::Concrete).density
    ));
    assert_eq!(palette[0], default_material(0));
    assert!(near(
        model.placements()[0].transform.basis.determinant(),
        1.0
    ));
    Ok(())
}

/// A scene graph yields named objects and parented placements.
#[test]
fn scene_graph() -> Result<(), String> {
    let mut children = Bytes::new();
    put_size(&mut children, [2, 2, 2]);
    put_voxels(&mut children, &[[0, 0, 0, 1]]);
    put_size(&mut children, [2, 2, 2]);
    put_voxels(&mut children, &[[1, 1, 1, 2]]);
    put_palette(&mut children, [0, 255, 0, 255]);
    put_index_map(&mut children);
    put_transform(&mut children, 0, 1, "", "", "");
    put_group(&mut children, 1, &[2, 4]);
    put_transform(&mut children, 2, 3, "door_left", "0 0 0", "");
    put_shape(&mut children, 3, 0);
    put_transform(&mut children, 4, 5, "door_right", "0 0 0", "105");
    put_shape(&mut children, 5, 1);
    let scene = VoxModel::read(&wrap(200, "VOX ", &children))?;

    assert_eq!(scene.objects().len(), 2);
    assert_eq!(scene.placements().len(), 3);
    assert!(scene.find_object("door_left").is_some());
    assert!(scene.find_object("door_right").is_some());
    assert!(scene.find_object("missing").is_none());
    assert_eq!(scene.placements()[0].object, -1);
    assert_eq!(scene.placements()[1].parent, 0);
    assert_eq!(scene.placements()[2].parent, 0);
    assert!(near(scene.palette()[1].color.g, 1.0));

    let left = scene.placements()[1].transform;
    assert!(near(left.basis.x.x, 1.0));
    assert!(near(left.origin.x, -0.1));
    assert!(near(left.origin.y, -0.1));
    assert!(near(left.origin.z, -0.1));
    let right = scene.placements()[2].transform;
    assert!(near(right.basis.determinant(), 1.0));
    assert_ne!(right.basis, left.basis);
    Ok(())
}

/// A mirrored placement flips its object's cells and keeps a proper rotation.
#[test]
fn mirrored_placement() -> Result<(), String> {
    let mut mirror = Bytes::new();
    put_size(&mut mirror, [2, 1, 1]);
    put_voxels(&mut mirror, &[[0, 0, 0, 1]]);
    put_palette(&mut mirror, [255, 255, 255, 255]);
    put_transform(&mut mirror, 0, 1, "", "", "");
    put_group(&mut mirror, 1, &[2, 4]);
    put_transform(&mut mirror, 2, 3, "plain", "0 0 0", "");
    put_shape(&mut mirror, 3, 0);
    put_transform(&mut mirror, 4, 5, "flipped", "0 0 0", "20");
    put_shape(&mut mirror, 5, 0);
    let mirrored = VoxModel::read(&wrap_default(&mirror))?;

    assert_eq!(mirrored.objects().len(), 2);
    let plain = mirrored.find_object("plain").ok_or("no plain object")?;
    let flipped = mirrored.find_object("flipped").ok_or("no flipped object")?;
    assert_eq!(plain.cells, vec![1, 0]);
    assert_eq!(flipped.cells, vec![0, 1]);
    assert!(near(
        mirrored.placements()[1].transform.basis.determinant(),
        1.0
    ));
    assert!(near(
        mirrored.placements()[2].transform.basis.determinant(),
        1.0
    ));
    Ok(())
}

/// Material chunks patch the band defaults and leave other fields alone.
#[test]
fn material_patches() -> Result<(), String> {
    let mut children = Bytes::new();
    put_size(&mut children, [1, 1, 1]);
    put_voxels(&mut children, &[[0, 0, 0, 5]]);
    put_palette(&mut children, [255, 255, 255, 255]);
    put_material(
        &mut children,
        5,
        &vec![("_type", "_metal"), ("_rough", "0.25")],
    );
    put_material(
        &mut children,
        6,
        &vec![("_type", "_emit"), ("_emit", "0.5")],
    );
    let model = VoxModel::read(&wrap_default(&children))?;
    let metal = &model.palette()[5];
    assert!(near(metal.metallic, 1.0));
    assert!(near(metal.roughness, 0.25));
    assert!(near(metal.density, default_material(5).density));
    assert!(model.palette()[6].emissive > 0.0);
    assert!(near(model.palette()[7].metallic, 0.0));
    Ok(())
}

/// Unparseable files are rejected with a description.
#[test]
fn rejects_bad_files() {
    let mut compressed = Bytes::new();
    put_size(&mut compressed, [2, 2, 2]);
    put_chunk(&mut compressed, "TDCZ", &[]);
    assert!(VoxModel::read(&wrap_default(&compressed)).is_err());

    let mut bad = single_model_file();
    bad[1] = b'X';
    assert!(VoxModel::read(&bad).is_err());

    let mut empty = Bytes::new();
    put_size(&mut empty, [1, 1, 1]);
    assert!(VoxModel::read(&wrap(199, "VOX ", &empty)).is_err());

    let mut oversize = Bytes::new();
    put_size(&mut oversize, [257, 1, 1]);
    assert!(VoxModel::read(&wrap_default(&oversize)).is_err());

    let whole = single_model_file();
    assert!(VoxModel::read(&whole[..30]).is_err());

    let mut outside = Bytes::new();
    put_size(&mut outside, [2, 2, 2]);
    put_voxels(&mut outside, &[[5, 0, 0, 1]]);
    assert!(VoxModel::read(&wrap_default(&outside)).is_err());
}

/// Painting a grid copies the object's cells and the model's palette.
#[test]
fn paints_a_grid_and_measures_bounds() -> Result<(), String> {
    let model = VoxModel::read(&single_model_file())?;
    let object = &model.objects()[0];
    let grid: Grid = model.new_grid(object, Vec3::new(0.0, 0.0, 0.0))?;
    assert_eq!(grid.cells(), object.cells.as_slice());
    assert_eq!(grid.palette(), model.palette());
    let bounds = local_bounds(object);
    assert!(near(bounds.max.x, 0.2));
    assert!(near(bounds.max.y, 0.4));
    assert!(near(bounds.max.z, 0.3));
    assert!(near(bounds.min.x, 0.0));
    assert_eq!(material_band_first(MaterialType::Foliage), 9);
    Ok(())
}
