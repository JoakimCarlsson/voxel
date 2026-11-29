// The sky light volume: how much of the sky's ambient light reaches each point
// around the camera, straight from the sky or bounced off the world, as
// cascades of cells that each cover the same number of cells at four times
// the cell size of the one before. A cell is two words. The first holds the
// share in its low twenty-four bits, fine enough for the faint light deep in a
// cave, a bit that is set while the cell lies in open space and has been
// traced, and six bits for the sides on which the cell beside it lies open to
// it. The second holds the share the cell's own rays brought, before any light
// spread into it from the cells beside it. Cells are addressed by
// their world coordinates wrapped to the cascade's size, so the volume scrolls
// with the camera without moving what it holds. Needs frame.wgsl and
// trace.wgsl.

@group(0) @binding(11) var<storage, read_write> sky_cells: array<u32>;

const SKY_DIMS: vec3<i32> = vec3<i32>(64, 32, 64);
const SKY_CASCADE_CELLS: u32 = 131072u;
const SKY_VALID: u32 = 0x1000000u;
const SKY_SHARE_MASK: u32 = 0xFFFFFFu;
const SKY_SHARE_SCALE: f32 = 16777215.0;
const SKY_LINK_SHIFT: u32 = 25u;

// Where in its cell a probe sits beside the centre, in metres: off the voxel
// lattice, so no ray starts on the face of a voxel.
const SKY_PROBE_OFFSET: vec3<f32> = vec3<f32>(0.031, 0.043, 0.037);

// Cells over which a cascade fades into the next at its border.
const SKY_FADE_CELLS: f32 = 2.0;

// The least weight of open cells a lookup divides by, so a point with next to
// no open cell around it fades to dark instead of jumping to it.
const SKY_WEIGHT_FLOOR: f32 = 0.05;

// The most a surface bounces, whatever its colour, and what a surface bounces
// when the ray that found it names no material.
const SKY_BOUNCE_LIMIT: f32 = 0.85;
const SKY_BOUNCE_UNKNOWN: f32 = 0.3;

// The edge of a cell of cascade `cascade` in metres.
fn sky_cell_size(cascade: u32) -> f32 {
    return frame.sky_cell * f32(1u << (2u * cascade));
}

// The first word of the cell at world cell coordinates `cell` of cascade `cascade`.
fn sky_slot(cascade: u32, cell: vec3<i32>) -> u32 {
    let wrapped = vec3<u32>(cell & (SKY_DIMS - 1));
    let index = cascade * SKY_CASCADE_CELLS + wrapped.x + u32(SKY_DIMS.x) * (wrapped.y + u32(SKY_DIMS.y) * wrapped.z);
    return index * 2u;
}

// The sky share cascade `cascade` holds at `p`, interpolated between the open
// cells around it, and how far the cascade is to be trusted there: zero
// outside it, rising to one a few cells inside its border. When `p` lies
// `ahead` metres in front of a surface that faces along `normal`, only the
// cells in front of that surface count, by how far in front they are, so the
// light on the other side of a thin wall or floor does not show through it; a
// zero `normal` reads the space around `p` whichever side its cells are on.
fn sky_cascade_light(cascade: u32, p: vec3<f32>, normal: vec3<f32>, ahead: f32) -> vec2<f32> {
    let size = sky_cell_size(cascade);
    let g = (p - SKY_PROBE_OFFSET) / size - 0.5;
    let base = frame.sky_base[cascade].xyz;
    let inside = min(g - vec3<f32>(base), vec3<f32>(base + SKY_DIMS - 1) - g);
    let margin = min(inside.x, min(inside.y, inside.z));
    if (margin <= 0.0) {
        return vec2<f32>(0.0);
    }
    let low = floor(g);
    let f = g - low;
    let first = vec3<i32>(low);
    var sum = 0.0;
    var weight = 0.0;
    for (var index = 0u; index < 8u; index++) {
        let corner = vec3<u32>(index & 1u, (index >> 1u) & 1u, index >> 2u);
        let word = sky_cells[sky_slot(cascade, first + vec3<i32>(corner))];
        if ((word & SKY_VALID) != 0u) {
            let weights = select(1.0 - f, f, corner == vec3<u32>(1u));
            let before = dot((vec3<f32>(corner) - f) * size, normal) + ahead;
            let facing = select(saturate(before / (0.5 * size)), 1.0, ahead <= 0.0);
            let w = weights.x * weights.y * weights.z * facing;
            sum += f32(word & SKY_SHARE_MASK) * w;
            weight += w;
        }
    }
    return vec2<f32>(sum / (SKY_SHARE_SCALE * max(weight, SKY_WEIGHT_FLOOR)), saturate(margin / SKY_FADE_CELLS));
}

// The share of the sky's ambient light that reaches `p` as the last cascade
// holds it; one outside it. `normal` and `ahead` are those of
// `sky_cascade_light`. The cascades are read by a function each and not in a
// loop, which compiles to much slower code.
fn sky_coarse_light(p: vec3<f32>, normal: vec3<f32>, ahead: f32) -> f32 {
    let coarse = sky_cascade_light(2u, p, normal, ahead);
    return mix(1.0, coarse.x, coarse.y);
}

// The share of the sky's ambient light that reaches `p` as the second
// cascade holds it, fading into the last one at its border.
fn sky_middle_light(p: vec3<f32>, normal: vec3<f32>, ahead: f32) -> f32 {
    let middle = sky_cascade_light(1u, p, normal, ahead);
    if (middle.y >= 1.0) {
        return middle.x;
    }
    return mix(sky_coarse_light(p, normal, ahead), middle.x, middle.y);
}

// The share of the sky's ambient light that reaches `p`, from the finest
// cascade that holds it; one where none does or the volume is off.
fn sky_light_facing(p: vec3<f32>, normal: vec3<f32>, ahead: f32) -> f32 {
    if (frame.sky_cascades == 0u) {
        return 1.0;
    }
    let fine = sky_cascade_light(0u, p, normal, ahead);
    if (fine.y >= 1.0) {
        return fine.x;
    }
    return mix(sky_middle_light(p, normal, ahead), fine.x, fine.y);
}

// The share of the sky's ambient light that reaches the point `p` of open
// space; one where no cascade holds it or the volume is off.
fn sky_light(p: vec3<f32>) -> f32 {
    return sky_light_facing(p, vec3<f32>(0.0), 0.0);
}

// The share of the sky's ambient light that reaches `p` as the cascades
// coarser than `cascade` hold it; one past the last cascade, where a ray that
// got this far has reached the sky.
fn sky_light_beyond(cascade: u32, p: vec3<f32>) -> f32 {
    if (cascade == 0u) {
        return sky_middle_light(p, vec3<f32>(0.0), 0.0);
    }
    if (cascade == 1u) {
        return sky_coarse_light(p, vec3<f32>(0.0), 0.0);
    }
    return 1.0;
}

// The share of the sky's ambient light that reaches the surface at `position`
// that faces along `normal`: the volume read half a cell in front of it, from
// the cells on its side.
fn sky_surface_light(position: vec3<f32>, normal: vec3<f32>) -> f32 {
    let ahead = 0.5 * frame.sky_cell;
    return sky_light_facing(position + normal * ahead, normal, ahead);
}

// The share of the sky's ambient light the surface `hit` at `position` sends
// back: what reaches it, times its brightness.
fn sky_bounce(position: vec3<f32>, hit: Hit) -> f32 {
    let record = grids[hit.grid];
    var brightness = SKY_BOUNCE_UNKNOWN;
    if (hit.material != 0u) {
        brightness = min(luminance(palette_color(record.palette_offset, hit.material).rgb), SKY_BOUNCE_LIMIT);
    }
    return brightness * sky_surface_light(position, grid_to_world_normal(record, face_normal(hit.face)));
}
