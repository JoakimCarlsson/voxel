//! The voxel grid calls: a grid, the stress an impact leaves in it and the
//! fracture that stress causes are each named by a nonzero integer, never a
//! pointer, and their storage stays in Rust.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept. A fallible call returns a status: zero for success,
//! otherwise the exception class in the high byte (1 `std::out_of_range`, 2
//! `std::invalid_argument`) and the cause in the low byte; the classes 0xFF and
//! above are caller bugs or internal failures. An edit of a grid writes the
//! grid's new versions to the `state` pointer when it is not null. Lists come
//! back through caller-sized buffers: the return value is the full count.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_grid::{
    CellBox, Coord, Damage, Dims, Error, Fracture, Grid, Group, ImpactParams, Material,
};
use voxel_math::{Transform, Vec3};

use super::registry::Registry;

/// The call succeeded.
const STATUS_OK: i32 = 0;

/// The coordinate is outside the grid: `std::out_of_range`, "VoxelGrid
/// coordinate is outside the grid".
const STATUS_COORDINATE: i32 = 0x0101;

/// The box is outside the grid: `std::out_of_range`, "VoxelGrid fill box is
/// outside the grid".
const STATUS_BOX_OUTSIDE: i32 = 0x0102;

/// The extent is out of range: `std::invalid_argument`, "VoxelGrid dimensions
/// must be within [1, 256] on every axis".
const STATUS_DIMENSIONS: i32 = 0x0201;

/// The box is inverted: `std::invalid_argument`, "VoxelGrid fill box is
/// inverted".
const STATUS_BOX_INVERTED: i32 = 0x0202;

/// The cell count is wrong: `std::invalid_argument`, "VoxelGrid cell count does
/// not match the grid dimensions".
const STATUS_CELL_COUNT: i32 = 0x0203;

/// The palette size is wrong: `std::invalid_argument`, "VoxelGrid palette must
/// have exactly 256 entries".
const STATUS_PALETTE_SIZE: i32 = 0x0204;

/// The call panicked and did nothing.
const STATUS_PANIC: i32 = 0xFF00;

/// The token names nothing alive.
const STATUS_NO_OBJECT: i32 = 0xFF01;

/// A required pointer argument was null.
const STATUS_NULL_ARGUMENT: i32 = 0xFF02;

/// A group, index or piece does not exist: a caller bug.
const STATUS_NO_GROUP: i32 = 0xFF03;

/// Every grid.
static GRIDS: Registry<Mutex<Grid>> = Registry::new();

/// Every stress field.
static DAMAGES: Registry<Mutex<Damage>> = Registry::new();

/// Every fracture.
static FRACTURES: Registry<Mutex<Fracture>> = Registry::new();

/// Mirrors `GridBridgeState` in C++: the versions and pose of a grid after an
/// edit.
#[repr(C)]
pub struct StateC {
    /// The pose.
    transform: Transform,
    /// The content version.
    version: u64,
    /// The pose version.
    transform_version: u64,
}

/// Mirrors `GridBridgeFailedCell` in C++: a cell that failed.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FailedCellC {
    /// Where the cell was.
    coord: Coord,
    /// The material the cell held, in the low byte.
    material: u32,
}

/// Mirrors `GridBridgeSummary` in C++: what a fracture found.
#[repr(C)]
pub struct SummaryC {
    /// The number of failed cells.
    failed_voxels: u32,
    /// The number of solid groups.
    solid_count: u32,
    /// The number of failed groups.
    failed_count: u32,
    /// The index of the solid group that stays, or -1.
    retained: i32,
    /// The mass of the failed cells in kilograms.
    failed_mass: f32,
}

/// Mirrors `GridBridgeComponent` in C++: one group of cells.
#[repr(C)]
pub struct ComponentC {
    /// The smallest coordinates.
    min: Coord,
    /// The largest coordinates.
    max: Coord,
    /// Whether the group is anchored, as 0 or 1.
    anchored: u32,
    /// The number of cells.
    cell_count: u32,
}

/// The status of a refused grid operation.
const fn error_status(error: Error) -> i32 {
    match error {
        Error::DimensionOutOfRange => STATUS_DIMENSIONS,
        Error::CoordinateOutsideGrid => STATUS_COORDINATE,
        Error::BoxOutsideGrid => STATUS_BOX_OUTSIDE,
        Error::BoxInverted => STATUS_BOX_INVERTED,
        Error::CellCountMismatch => STATUS_CELL_COUNT,
        Error::PaletteSizeMismatch => STATUS_PALETTE_SIZE,
    }
}

/// The status of a result.
fn result_status(result: Result<(), Error>) -> i32 {
    result.map_or_else(error_status, |()| STATUS_OK)
}

/// The kind of group a call names; `None` for any other number.
const fn group_of(group: u32) -> Option<Group> {
    match group {
        0 => Some(Group::Solid),
        1 => Some(Group::Failed),
        _ => None,
    }
}

/// Runs `action` on the grid a token names and returns its status; the panic
/// status when it panics and the no-object status when there is no grid.
fn with_grid(token: u64, action: impl FnOnce(&mut Grid) -> i32) -> i32 {
    let Some(entry) = GRIDS.get(token) else {
        return STATUS_NO_OBJECT;
    };
    let mut grid = entry.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut grid))).unwrap_or(STATUS_PANIC)
}

/// Runs an edit on the grid a token names and writes the grid's versions to
/// `state` when the edit succeeds.
///
/// # Safety
///
/// A non-null `state` must be valid for writes of one [`StateC`].
unsafe fn edit_grid(
    token: u64,
    state: *mut StateC,
    action: impl FnOnce(&mut Grid) -> Result<(), Error>,
) -> i32 {
    with_grid(token, |grid| {
        let status = result_status(action(grid));
        if status == STATUS_OK {
            // SAFETY: guaranteed by the caller.
            unsafe { write(state, state_of(grid)) };
        }
        status
    })
}

/// The versions and pose of a grid.
fn state_of(grid: &Grid) -> StateC {
    StateC {
        transform: *grid.transform(),
        version: grid.version(),
        transform_version: grid.transform_version(),
    }
}

/// The value a pointer names; `None` for null.
///
/// # Safety
///
/// A non-null `pointer` must be valid for reads of one `T`.
unsafe fn read<T: Copy>(pointer: *const T) -> Option<T> {
    // SAFETY: guaranteed by the caller.
    unsafe { pointer.as_ref() }.copied()
}

/// Writes a value through a pointer unless it is null.
///
/// # Safety
///
/// A non-null `pointer` must be valid for writes of one `T`.
unsafe fn write<T>(pointer: *mut T, value: T) {
    // SAFETY: guaranteed by the caller.
    if let Some(target) = unsafe { pointer.as_mut() } {
        *target = value;
    }
}

/// Borrows `length` values a pointer names; `None` for null.
///
/// # Safety
///
/// A non-null `pointer` must be valid for reads of `length` values.
unsafe fn read_slice<'a, T>(pointer: *const T, length: usize) -> Option<&'a [T]> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: guaranteed by the caller.
    Some(unsafe { slice::from_raw_parts(pointer, length) })
}

/// Copies as much of `source` as fits into a caller buffer and returns the full
/// length.
///
/// # Safety
///
/// When `capacity` is not zero, `target` must be valid for writes of `capacity`
/// values.
unsafe fn write_items<T: Copy>(source: &[T], target: *mut T, capacity: usize) -> usize {
    let copied = source.len().min(capacity);
    if copied > 0 && !target.is_null() {
        // SAFETY: guaranteed by the caller.
        let out = unsafe { slice::from_raw_parts_mut(target, copied) };
        out.copy_from_slice(source.get(..copied).unwrap_or_default());
    }
    source.len()
}

/// Creates an empty grid with a palette and returns its token through `token`.
///
/// # Safety
///
/// `dims` and `origin` must be valid for reads of one value, `palette` for
/// `palette_length` materials, `token` for one `u64` and a non-null `state` for
/// one [`StateC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_create(
    dims: *const Dims,
    origin: *const Vec3,
    palette: *const Material,
    palette_length: usize,
    token: *mut u64,
    state: *mut StateC,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: guaranteed by the caller.
        let (dims, origin, palette) = unsafe {
            (
                read(dims),
                read(origin),
                read_slice(palette, palette_length),
            )
        };
        let (Some(dims), Some(origin), Some(palette)) = (dims, origin, palette) else {
            return STATUS_NULL_ARGUMENT;
        };
        match Grid::new(dims, origin, palette) {
            Ok(grid) => {
                // SAFETY: guaranteed by the caller.
                unsafe { write(state, state_of(&grid)) };
                // SAFETY: guaranteed by the caller.
                unsafe { write(token, GRIDS.insert(Mutex::new(grid))) };
                STATUS_OK
            }
            Err(error) => error_status(error),
        }
    }))
    .unwrap_or(STATUS_PANIC)
}

/// Destroys a grid.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_grid_destroy(token: u64) {
    GRIDS.remove(token);
}

/// Sets the pose of a grid.
///
/// # Safety
///
/// `transform` must be valid for reads of one [`Transform`] and a non-null
/// `state` for writes of one [`StateC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_set_transform(
    token: u64,
    transform: *const Transform,
    state: *mut StateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let Some(transform) = (unsafe { read(transform) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: guaranteed by the caller.
    unsafe {
        edit_grid(token, state, |grid| {
            grid.set_transform(&transform);
            Ok(())
        })
    }
}

/// Reads the material at a coordinate.
///
/// # Safety
///
/// `material` must be valid for writes of one `u32`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_get(token: u64, coord: Coord, material: *mut u32) -> i32 {
    with_grid(token, |grid| match grid.get(coord) {
        Ok(value) => {
            // SAFETY: guaranteed by the caller.
            unsafe { write(material, u32::from(value)) };
            STATUS_OK
        }
        Err(error) => error_status(error),
    })
}

/// Writes the material at a coordinate.
///
/// # Safety
///
/// A non-null `state` must be valid for writes of one [`StateC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_set(
    token: u64,
    coord: Coord,
    material: u32,
    state: *mut StateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    unsafe { edit_grid(token, state, |grid| grid.set(coord, material as u8)) }
}

/// Writes one material across an inclusive box.
///
/// # Safety
///
/// `cell_box` must be valid for reads of one [`CellBox`] and a non-null `state`
/// for writes of one [`StateC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_fill(
    token: u64,
    cell_box: *const CellBox,
    material: u32,
    state: *mut StateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let Some(cell_box) = (unsafe { read(cell_box) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: guaranteed by the caller.
    unsafe { edit_grid(token, state, |grid| grid.fill(cell_box, material as u8)) }
}

/// Replaces every voxel.
///
/// # Safety
///
/// `cells` must be valid for reads of `length` bytes and a non-null `state` for
/// writes of one [`StateC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_set_cells(
    token: u64,
    cells: *const u8,
    length: usize,
    state: *mut StateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let Some(cells) = (unsafe { read_slice(cells, length) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: guaranteed by the caller.
    unsafe { edit_grid(token, state, |grid| grid.set_cells(cells)) }
}

/// Replaces one palette entry.
///
/// # Safety
///
/// `material` must be valid for reads of one [`Material`] and a non-null
/// `state` for writes of one [`StateC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_set_material(
    token: u64,
    id: u32,
    material: *const Material,
    state: *mut StateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let Some(material) = (unsafe { read(material) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: guaranteed by the caller.
    unsafe {
        edit_grid(token, state, |grid| {
            grid.set_material(id as u8, material);
            Ok(())
        })
    }
}

/// Replaces the whole palette.
///
/// # Safety
///
/// `palette` must be valid for reads of `length` materials and a non-null
/// `state` for writes of one [`StateC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_set_palette(
    token: u64,
    palette: *const Material,
    length: usize,
    state: *mut StateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let Some(palette) = (unsafe { read_slice(palette, length) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: guaranteed by the caller.
    unsafe { edit_grid(token, state, |grid| grid.set_palette(palette)) }
}

/// Copies the voxels of a grid into a caller buffer.
///
/// # Safety
///
/// `cells` must be valid for writes of `capacity` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_read_cells(
    token: u64,
    cells: *mut u8,
    capacity: usize,
) -> usize {
    let mut count = 0;
    with_grid(token, |grid| {
        // SAFETY: guaranteed by the caller.
        count = unsafe { write_items(grid.cells(), cells, capacity) };
        STATUS_OK
    });
    count
}

/// Copies the palette of a grid into a caller buffer.
///
/// # Safety
///
/// `palette` must be valid for writes of `capacity` materials.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_read_palette(
    token: u64,
    palette: *mut Material,
    capacity: usize,
) -> usize {
    let mut count = 0;
    with_grid(token, |grid| {
        // SAFETY: guaranteed by the caller.
        count = unsafe { write_items(grid.palette(), palette, capacity) };
        STATUS_OK
    });
    count
}

/// Creates an empty stress field for a grid and returns its token; zero when
/// the grid does not exist.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_damage_create(grid: u64) -> u64 {
    let mut token = 0;
    with_grid(grid, |grid| {
        token = DAMAGES.insert(Mutex::new(Damage::new(grid)));
        STATUS_OK
    });
    token
}

/// Destroys a stress field.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_damage_destroy(token: u64) {
    DAMAGES.remove(token);
}

/// Adds the stress of one impact to a field.
///
/// # Safety
///
/// `body`, `point` and `params` must be valid for reads of one value each.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_damage_add_impact(
    damage: u64,
    grid: u64,
    body: *const Transform,
    point: *const Vec3,
    impulse: f32,
    params: *const ImpactParams,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let (body, point, params) = unsafe { (read(body), read(point), read(params)) };
    let (Some(body), Some(point), Some(params)) = (body, point, params) else {
        return STATUS_NULL_ARGUMENT;
    };
    let Some(field) = DAMAGES.get(damage) else {
        return STATUS_NO_OBJECT;
    };
    with_grid(grid, |grid| {
        let mut field = field.lock().unwrap_or_else(PoisonError::into_inner);
        field.add_impact(grid, &body, point, impulse, &params);
        STATUS_OK
    })
}

/// Finds which cells of a grid fail under a stress field and groups the rest.
/// Writes a zero token when nothing fails.
///
/// # Safety
///
/// `token` and `summary` must be valid for writes of one value each.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_grid_fracture(
    grid: u64,
    damage: u64,
    anchor_below: i32,
    dynamic_source: u32,
    token: *mut u64,
    summary: *mut SummaryC,
) -> i32 {
    let Some(field) = DAMAGES.get(damage) else {
        return STATUS_NO_OBJECT;
    };
    with_grid(grid, |grid| {
        let field = field.lock().unwrap_or_else(PoisonError::into_inner);
        let fracture = Fracture::analyze(grid, &field, anchor_below, dynamic_source != 0);
        let (id, found) = fracture.map_or((0, None), |fracture| {
            let found = SummaryC {
                failed_voxels: u32::try_from(fracture.failed_cells().len()).unwrap_or(u32::MAX),
                solid_count: u32::try_from(fracture.groups(Group::Solid).len()).unwrap_or(u32::MAX),
                failed_count: u32::try_from(fracture.groups(Group::Failed).len())
                    .unwrap_or(u32::MAX),
                retained: fracture
                    .retained()
                    .and_then(|index| i32::try_from(index).ok())
                    .unwrap_or(-1),
                failed_mass: fracture.failed_mass(),
            };
            (FRACTURES.insert(Mutex::new(fracture)), Some(found))
        });
        // SAFETY: guaranteed by the caller.
        unsafe {
            write(token, id);
            write(
                summary,
                found.unwrap_or(SummaryC {
                    failed_voxels: 0,
                    solid_count: 0,
                    failed_count: 0,
                    retained: -1,
                    failed_mass: 0.0,
                }),
            );
        }
        STATUS_OK
    })
}

/// Destroys a fracture and the pieces nobody took.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_fracture_destroy(token: u64) {
    FRACTURES.remove(token);
}

/// Runs `action` on the fracture a token names and returns its status.
fn with_fracture(token: u64, action: impl FnOnce(&mut Fracture) -> i32) -> i32 {
    let Some(entry) = FRACTURES.get(token) else {
        return STATUS_NO_OBJECT;
    };
    let mut fracture = entry.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut fracture))).unwrap_or(STATUS_PANIC)
}

/// Copies the failed cells of a fracture into a caller buffer and returns the
/// full count.
///
/// # Safety
///
/// `cells` must be valid for writes of `capacity` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_fracture_failed_cells(
    token: u64,
    cells: *mut FailedCellC,
    capacity: usize,
) -> usize {
    let mut count = 0;
    with_fracture(token, |fracture| {
        let items: Vec<FailedCellC> = fracture
            .failed_cells()
            .iter()
            .take(capacity)
            .map(|cell| FailedCellC {
                coord: cell.coord,
                material: u32::from(cell.material),
            })
            .collect();
        // SAFETY: guaranteed by the caller.
        unsafe { write_items(&items, cells, capacity) };
        count = fracture.failed_cells().len();
        STATUS_OK
    });
    count
}

/// Describes one group of a fracture.
///
/// # Safety
///
/// `component` must be valid for writes of one [`ComponentC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_fracture_component(
    token: u64,
    group: u32,
    index: u32,
    component: *mut ComponentC,
) -> i32 {
    let Some(group) = group_of(group) else {
        return STATUS_NO_GROUP;
    };
    with_fracture(token, |fracture| {
        let Some(found) = fracture.groups(group).get(index as usize) else {
            return STATUS_NO_GROUP;
        };
        // SAFETY: guaranteed by the caller.
        unsafe {
            write(
                component,
                ComponentC {
                    min: found.min(),
                    max: found.max(),
                    anchored: u32::from(found.anchored()),
                    cell_count: u32::try_from(found.len()).unwrap_or(u32::MAX),
                },
            );
        }
        STATUS_OK
    })
}

/// Hands out one group of a fracture as a grid with the given pose and returns
/// its token through `token`. Each group can be taken once.
///
/// # Safety
///
/// `transform` must be valid for reads of one [`Transform`], `token` for writes
/// of one `u64` and a non-null `state` for writes of one [`StateC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_fracture_take_piece(
    fracture: u64,
    group: u32,
    index: u32,
    transform: *const Transform,
    token: *mut u64,
    state: *mut StateC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let Some(transform) = (unsafe { read(transform) }) else {
        return STATUS_NULL_ARGUMENT;
    };
    let Some(group) = group_of(group) else {
        return STATUS_NO_GROUP;
    };
    with_fracture(fracture, |fracture| {
        let piece = fracture
            .groups_mut(group)
            .get_mut(index as usize)
            .and_then(voxel_grid::Component::take_piece);
        let Some(mut piece) = piece else {
            return STATUS_NO_GROUP;
        };
        piece.set_transform(&transform);
        // SAFETY: guaranteed by the caller.
        unsafe {
            write(state, state_of(&piece));
            write(token, GRIDS.insert(Mutex::new(piece)));
        }
        STATUS_OK
    })
}

/// Clears every cell of a grid that is not in the retained group of a fracture
/// made from it.
///
/// # Safety
///
/// A non-null `state` must be valid for writes of one [`StateC`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_fracture_retain(
    fracture: u64,
    grid: u64,
    state: *mut StateC,
) -> i32 {
    let Some(entry) = FRACTURES.get(fracture) else {
        return STATUS_NO_OBJECT;
    };
    // SAFETY: guaranteed by the caller.
    unsafe {
        edit_grid(grid, state, |grid| {
            let fracture = entry.lock().unwrap_or_else(PoisonError::into_inner);
            fracture.retain_in(grid);
            Ok(())
        })
    }
}
