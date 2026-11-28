// Foliage: every blade is one tapering, leaning box drawn straight into the
// G-buffer after the grids, bent by the wind in the vertex stage and
// coloured in steps up its height, so it reads as a stack of small voxels.
// Needs frame.wgsl.

struct FoliageParams {
    travel: vec3<f32>,
    clock: f32,
    sway: f32,
    flutter: f32,
    detail_distance: f32,
    widen_limit: f32,
    fade_start: f32,
    fade_end: f32,
    grid: u32,
    step: f32,
}

@group(1) @binding(0) var<uniform> foliage: FoliageParams;

struct BladeIn {
    @location(0) base: vec4<f32>,
    @location(1) shape: vec4<f32>,
    @location(2) pose: vec4<f32>,
    @location(3) root_color: vec4<f32>,
    @location(4) tip_color: vec4<f32>,
}

struct BladeOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) along: f32,
    @location(2) @interpolate(flat) root_color: vec4<f32>,
    @location(3) @interpolate(flat) tip_color: vec4<f32>,
    @location(4) @interpolate(flat) look: vec4<f32>,
}

struct BladePixel {
    @location(0) position: vec4<f32>,
    @location(1) albedo: vec4<f32>,
    @location(2) surface: u32,
    @location(3) material: vec2<f32>,
}

const FOLIAGE_VERTICES: u32 = 30u;
const FOLIAGE_FACE_UP: u32 = 2u;
const LEAN_PER_SPEED: f32 = 0.045;
const BEND_CURVE: f32 = 2.5;
const MAX_LEAN: f32 = 0.6;
const TIP_CURVE: f32 = 1.3;
const STEP_JITTER: f32 = 0.22;

// The four sides and the top of a box; a blade stands on its base, which is
// never seen.
var<private> foliage_box: array<u32, 30> = array<u32, 30>(
    0u, 2u, 1u, 1u, 2u, 3u,
    4u, 5u, 6u, 5u, 7u, 6u,
    2u, 6u, 3u, 3u, 6u, 7u,
    0u, 4u, 2u, 2u, 4u, 6u,
    1u, 3u, 5u, 3u, 7u, 5u,
);

// How bright each of those faces is drawn, so the sides of a blade read
// apart though all of it is lit as the ground it stands on.
var<private> foliage_tint: array<f32, 5> = array<f32, 5>(0.84, 0.93, 1.08, 0.76, 1.0);

fn step_hash(seed: f32, step: f32) -> f32 {
    return fract(sin(seed * 12.9898 + step * 78.233) * 43758.5453);
}

// How far a plant rooted at `root` leans per metre of height: a steady lean
// downwind, gusts that travel with the wind and a small restless flutter.
fn wind_lean(root: vec2<f32>) -> vec2<f32> {
    let wind = frame.weather_wind.xz;
    let speed = length(wind);
    let along = select(vec2<f32>(1.0, 0.0), wind / max(speed, 1e-4), speed > 1e-3);
    let across = vec2<f32>(-along.y, along.x);
    let place = root - foliage.travel.xz;
    let gust = 0.5 + 0.5 * sin(dot(place, along) * 0.45 + 1.7 * sin(dot(place, across) * 0.23));
    let lean = along * (speed * LEAN_PER_SPEED * (0.35 + 0.65 * gust));
    let phase = dot(root, vec2<f32>(7.31, 5.17));
    let restless = vec2<f32>(
        sin(foliage.clock * 2.3 + phase),
        cos(foliage.clock * 1.9 + phase * 1.3),
    ) * (foliage.flutter * (0.02 + 0.01 * min(speed, 8.0)));
    return (lean + restless) * foliage.sway;
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32, blade: BladeIn) -> BladeOut {
    let index = vertex_index % FOLIAGE_VERTICES;
    let corner = foliage_box[index];
    let unit = vec3<f32>(f32(corner & 1u), f32((corner >> 1u) & 1u), f32((corner >> 2u) & 1u));
    let root = blade.base.xyz;
    let away = distance(root, frame.camera_position);
    let widen = clamp(away / max(foliage.detail_distance, 1e-3), 1.0, foliage.widen_limit);
    let shrink = 1.0 - smoothstep(foliage.fade_start, foliage.fade_end, away);
    let taper = mix(1.0, clamp(blade.shape.y, 0.0, 1.0), unit.y);
    let width = blade.base.w * widen * taper;
    let height = blade.shape.x * shrink;
    let lift = blade.shape.z;
    let above = lift + unit.y * height;
    var lean = wind_lean(root.xz) * blade.shape.w * (above * above * BEND_CURVE);
    let reach = length(lean);
    let limit = MAX_LEAN * above;
    if (reach > limit) {
        lean *= limit / max(reach, 1e-5);
    }
    lean += blade.pose.xy * (unit.y * shrink);
    let world = root
        + vec3<f32>((unit.x - 0.5) * width, unit.y * height, (unit.z - 0.5) * width)
        + vec3<f32>(lean.x, 0.0, lean.y);

    var output: BladeOut;
    output.position = frame.view_projection * vec4<f32>(world, 1.0);
    output.world = world;
    output.along = unit.y;
    output.root_color = vec4<f32>(blade.root_color.rgb * blade.root_color.rgb, blade.pose.z);
    output.tip_color = vec4<f32>(blade.tip_color.rgb * blade.tip_color.rgb, blade.pose.w);
    output.look = vec4<f32>(
        foliage_tint[index / 6u],
        blade.shape.x,
        dot(root, vec3<f32>(3.17, 1.31, 5.71)),
        widen,
    );
    return output;
}

@fragment
fn fs_main(input: BladeOut) -> BladePixel {
    let offset = input.world - frame.camera_position;
    let distance_along = select(length(offset), dot(offset, frame.camera_forward), frame.orthographic != 0u);

    var along = clamp(input.along, 0.0, 1.0);
    var jitter = 1.0;
    if (foliage.step > 0.0) {
        let steps = max(round(input.look.y / (foliage.step * input.look.w)), 1.0);
        let step = min(floor(along * steps), steps - 1.0);
        along = (step + 0.5) / steps;
        jitter = 1.0 + (step_hash(input.look.z, step) - 0.5) * STEP_JITTER;
    }
    let color = mix(input.root_color.rgb, input.tip_color.rgb, pow(along, TIP_CURVE))
        * (input.look.x * jitter);

    var output: BladePixel;
    output.position = vec4<f32>(input.world, max(distance_along, 1e-4));
    output.albedo = vec4<f32>(color, input.tip_color.a);
    output.surface = encode_surface(foliage.grid, FOLIAGE_FACE_UP, false);
    output.material = vec2<f32>(input.root_color.a, 0.0);
    return output;
}
