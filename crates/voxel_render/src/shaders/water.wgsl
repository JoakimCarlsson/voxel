// Water surfaces: every patch is a grid of columns drawn as a height field
// behind the depth of the G-buffer. The pass writes where the surface is and
// how the water moves; the composite shades it. Needs frame.wgsl.

struct WaterParams {
    origin: vec2<f32>,
    cell: f32,
    clock: f32,
    dims: vec2<u32>,
    pad: vec2<u32>,
    hole_min: vec2<f32>,
    hole_max: vec2<f32>,
}

struct WaterCell {
    surface: f32,
    depth: f32,
    velocity: vec2<f32>,
}

@group(1) @binding(0) var<uniform> water: WaterParams;
@group(1) @binding(1) var<storage, read> water_cells: array<WaterCell>;

struct WaterOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) depth: f32,
    @location(2) slope: vec2<f32>,
    @location(3) velocity: vec2<f32>,
}

struct WaterPixel {
    @location(0) surface: vec4<f32>,
    @location(1) flow: vec4<f32>,
}

// A depth this far below zero marks a column the patch holds no water for.
const WATER_ABSENT_DEPTH: f32 = -50.0;

var<private> water_quad: array<vec2<u32>, 6> = array<vec2<u32>, 6>(
    vec2<u32>(0u, 0u), vec2<u32>(0u, 1u), vec2<u32>(1u, 0u),
    vec2<u32>(1u, 0u), vec2<u32>(0u, 1u), vec2<u32>(1u, 1u),
);

fn water_cell(at: vec2<i32>) -> WaterCell {
    let clamped = vec2<u32>(clamp(at, vec2<i32>(0), vec2<i32>(water.dims) - 1));
    return water_cells[clamped.x + water.dims.x * clamped.y];
}

// The surface height of a neighbouring column, or `own` when it has no water.
fn water_height(at: vec2<i32>, own: f32) -> f32 {
    let cell = water_cell(at);
    return select(own, cell.surface, cell.depth > WATER_ABSENT_DEPTH);
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> WaterOut {
    let quads = water.dims.x - 1u;
    let quad = vertex_index / 6u;
    let at = vec2<i32>(vec2<u32>(quad % quads, quad / quads) + water_quad[vertex_index % 6u]);
    let cell = water_cell(at);
    let world = vec3<f32>(
        water.origin.x + f32(at.x) * water.cell,
        cell.surface,
        water.origin.y + f32(at.y) * water.cell,
    );
    let east = water_height(at + vec2<i32>(1, 0), cell.surface);
    let west = water_height(at - vec2<i32>(1, 0), cell.surface);
    let south = water_height(at + vec2<i32>(0, 1), cell.surface);
    let north = water_height(at - vec2<i32>(0, 1), cell.surface);

    var output: WaterOut;
    output.position = frame.view_projection * vec4<f32>(world, 1.0);
    output.world = world;
    output.depth = cell.depth;
    output.slope = vec2<f32>(east - west, south - north) / (2.0 * water.cell);
    output.velocity = cell.velocity;
    return output;
}

@fragment
fn fs_main(input: WaterOut) -> WaterPixel {
    if (input.depth <= WATER_ABSENT_DEPTH * 0.5) {
        discard;
    }
    if (all(input.world.xz > water.hole_min) && all(input.world.xz < water.hole_max)) {
        discard;
    }
    let offset = input.world - frame.camera_position;
    let distance = select(length(offset), dot(offset, frame.camera_forward), frame.orthographic != 0u);
    let normal = normalize(vec3<f32>(-input.slope.x, 1.0, -input.slope.y));
    var output: WaterPixel;
    output.surface = vec4<f32>(max(distance, 1e-3), normal.x, normal.z, input.depth);
    output.flow = vec4<f32>(input.velocity, water.clock, 1.0);
    return output;
}
