// Keeps the cells of the sky light volume current, in two passes.
//
// `main` traces cells: each traces a fixed set of rays over the upper
// hemisphere, counts the ones that reach the end of their range as what the
// next cascade holds there, or as one in the last cascade, and the others as
// what the surface they hit bounces, and keeps the mean as the light its rays
// bring. A cell whose probe lies inside a voxel is marked closed. Every cell
// traces the same directions in every update, so nothing in a cell is left to
// chance: a still world gives a still volume, and neighbouring cells, which
// see nearly the same things along the same directions, hold nearly the same
// light. Random directions leave each cell with an estimate of its own that
// wanders from update to update, which deep in a cave, where the light comes
// in along a few directions only, shows as blobs that come and go. The pass
// also finds which of the six cells beside a cell lie open to it.
//
// `spread` lets light flow from cell to cell: a cell holds what its rays
// bring, or a share of what the brightest cell open to it holds if that is
// more. It traces nothing, so it runs over every cell every frame, and light
// crosses a cell a frame however seldom a cell is traced.
//
// In `main` a thread traces one ray: the sixteen threads along x share a cell
// and gather their rays in workgroup memory, and the first of them writes the
// cell. A frame spends as long on a dispatch as its slowest thread, so the
// rays of a cell run side by side instead of one after the other, and one
// dispatch updates every cascade: each is a part of the pass, and the parts
// are stacked along z. Needs frame.wgsl, trace.wgsl and sky_light.wgsl.

struct SkyPart {
    min: vec3<i32>,
    cascade: u32,
    size: vec3<u32>,
    stride: u32,
    phase: vec3<i32>,
    pad: u32,
}

struct SkyPass {
    parts: array<SkyPart, 3>,
    count: u32,
    fresh: u32,
    pad0: u32,
    pad1: u32,
}

@group(1) @binding(0) var<uniform> sky_pass: SkyPass;

// How far a ray travels, in cells of its cascade. A ray that gets that far
// brings what the next cascade holds where it ends, so the fine cascades trace
// short rays and only the last one traces to the sky.
const SKY_RANGE_CELLS: f32 = 16.0;

// Rays of a cell, one per thread along x of a workgroup, and the cells of a
// workgroup, one per thread of its other two axes.
const SKY_RAYS: u32 = 16u;
const SKY_GROUP_CELLS: u32 = 4u;

// How far the probe of a cell looks for the voxel it may be inside of, in metres.
const SKY_SOLID_DISTANCE: f32 = 0.01;

// Added to the sum of a cell's rays when its probe is inside a voxel; above
// any sum of shares.
const SKY_SUM_CLOSED: u32 = 0x80000000u;

// The share of a cell's light that a cell open to it in the finest cascade
// holds at least, half a metre on. The rays of a cell stand for a sixteenth of
// the sky each, so they miss the mouth of a tunnel from a few metres inside
// it, and what they bounce off fades within a metre or two; light spreading
// from cell to cell fills that in. It falls by this share with every cell, to
// a tenth five metres in and a hundredth ten metres in, goes round corners,
// and holds no noise. A coarser cascade loses as much over the same distance.
const SKY_SPREAD: f32 = 0.8;

const SKY_GOLDEN: f32 = 0.61803398875;
const SKY_TAU: f32 = 6.28318530718;

// The shares the rays of each cell of the workgroup brought, added up, and the
// sides each cell is open on, a bit each.
var<workgroup> cell_sums: array<atomic<u32>, SKY_GROUP_CELLS>;
var<workgroup> cell_links: array<atomic<u32>, SKY_GROUP_CELLS>;

struct SkyPlace {
    covered: bool,
    part: u32,
    cell: vec3<i32>,
}

// The cell a thread at `place`, counted in cells, stands for: the parts of the
// pass are stacked along z, each from a multiple of `side` threads on.
fn sky_place(place: vec3<u32>, side: u32) -> SkyPlace {
    var found = SkyPlace(false, 0u, vec3<i32>(0));
    var depth = place.z;
    for (var i = 0u; i < sky_pass.count; i++) {
        let layers = (sky_pass.parts[i].size.z + side - 1u) / side * side;
        if (depth < layers) {
            let part = sky_pass.parts[i];
            let within = vec3<u32>(place.xy, depth);
            found.covered = all(within < part.size);
            found.part = i;
            found.cell = part.min + vec3<i32>(within) * i32(part.stride) + part.phase;
            break;
        }
        depth -= layers;
    }
    return found;
}

// Direction `ray` of the set every cell traces: a spiral over the upper
// hemisphere, each direction standing for the same solid angle.
fn sky_direction(ray: u32) -> vec3<f32> {
    let height = (f32(ray) + 0.5) / f32(SKY_RAYS);
    let ring = sqrt(max(1.0 - height * height, 0.0));
    let phi = SKY_TAU * fract(f32(ray) * SKY_GOLDEN);
    return vec3<f32>(ring * cos(phi), height, ring * sin(phi));
}

// How far a ray of a coarse cascade is traced through voxels before it goes
// on through bricks, in metres: past the brick it starts in, which the brick
// walk passes over and a thin roof may lie in.
const SKY_EXACT_START: f32 = 0.8;
// What ray `ray` of the cell of cascade `cascade` whose probe is at `origin`
// adds to the sum of its cell: the share it brought, in the units of a cell
// word, and the closed mark when it is the first ray and the probe is inside a
// voxel. The finest cascade traces voxels; the others trace voxels over their
// first stretch and bricks from there on, which their longer rays cross a
// quarter of the steps in and their larger cells cannot tell apart.
fn sky_ray(cascade: u32, origin: vec3<f32>, ray: u32) -> u32 {
    if (ray == 0u && world_trace_any(origin, origin, vec3<f32>(0.0, 1.0, 0.0), SKY_SOLID_DISTANCE, NO_GRID)) {
        return SKY_SUM_CLOSED;
    }
    let direction = sky_direction(ray);
    let range = SKY_RANGE_CELLS * sky_cell_size(cascade);
    var hit: Hit;
    var struck = false;
    if (cascade == 0u) {
        struck = world_trace_closest(origin, direction, range, &hit);
    } else {
        struck = world_trace_closest(origin, direction, SKY_EXACT_START, &hit);
        if (!struck) {
            struck = world_trace_bricks(origin, direction, range, &hit);
        }
    }
    var share = 0.0;
    if (struck) {
        share = sky_bounce(origin + direction * hit.t, hit);
    } else {
        share = sky_light_beyond(cascade, origin + direction * range);
    }
    return u32(round(saturate(share) * SKY_SHARE_SCALE));
}

// The most light that spreads into `cell` of cascade `cascade` from the cells
// it is open to on the sides `links`, in the units of a cell word.
fn sky_spread_into(cascade: u32, cell: vec3<i32>, links: u32) -> u32 {
    let base = frame.sky_base[cascade].xyz;
    var most = 0u;
    for (var side = 0u; side < 6u; side++) {
        if ((links & (1u << side)) == 0u) {
            continue;
        }
        let beside = cell + vec3<i32>(face_normal(side));
        if (any(beside < base) || any(beside >= base + SKY_DIMS)) {
            continue;
        }
        let word = sky_cells[sky_slot(cascade, beside)];
        if ((word & SKY_VALID) != 0u) {
            most = max(most, word & SKY_SHARE_MASK);
        }
    }
    return u32(f32(most) * pow(SKY_SPREAD, f32(1u << (2u * cascade))));
}

// Traces one ray of one cell of the pass, and writes the cell when it is the
// cell's first ray.
@compute @workgroup_size(16, 2, 2)
fn main(
    @builtin(global_invocation_id) thread_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
) {
    let ray = local_id.x;
    let local = local_id.y + 2u * local_id.z;
    let place = sky_place(vec3<u32>(thread_id.x / SKY_RAYS, thread_id.yz), 2u);
    let cascade = sky_pass.parts[place.part].cascade;
    let size = sky_cell_size(cascade);
    let origin = (vec3<f32>(place.cell) + 0.5) * size + SKY_PROBE_OFFSET;
    if (ray == 0u) {
        atomicStore(&cell_sums[local], 0u);
        atomicStore(&cell_links[local], 0u);
    }
    workgroupBarrier();
    if (place.covered) {
        atomicAdd(&cell_sums[local], sky_ray(cascade, origin, ray));
        if (ray < 6u && !world_trace_any(origin, origin, face_normal(ray), size, NO_GRID)) {
            atomicOr(&cell_links[local], 1u << ray);
        }
    }
    workgroupBarrier();
    if (place.covered && ray == 0u) {
        let slot = sky_slot(cascade, place.cell);
        let sum = atomicLoad(&cell_sums[local]);
        if (sum >= SKY_SUM_CLOSED) {
            sky_cells[slot] = 0u;
            sky_cells[slot + 1u] = 0u;
        } else {
            let links = atomicLoad(&cell_links[local]);
            let brought = sum / SKY_RAYS;
            var held = brought;
            if (sky_pass.fresh == 0u) {
                held = max(held, sky_spread_into(cascade, place.cell, links));
            }
            sky_cells[slot + 1u] = brought;
            sky_cells[slot] = held | SKY_VALID | (links << SKY_LINK_SHIFT);
        }
    }
}

// Lets light flow into one cell of the pass from the cells open to it.
@compute @workgroup_size(4, 4, 4)
fn spread(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let place = sky_place(thread_id, 4u);
    if (!place.covered) {
        return;
    }
    let cascade = sky_pass.parts[place.part].cascade;
    let slot = sky_slot(cascade, place.cell);
    let word = sky_cells[slot];
    if ((word & SKY_VALID) == 0u) {
        return;
    }
    let links = (word >> SKY_LINK_SHIFT) & 0x3Fu;
    let held = max(sky_cells[slot + 1u], sky_spread_into(cascade, place.cell, links));
    sky_cells[slot] = held | (word & ~SKY_SHARE_MASK);
}
