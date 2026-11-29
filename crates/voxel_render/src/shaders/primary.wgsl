// Primary visibility: each grid is drawn as its bounding box, and every
// fragment traces its own ray into the grid and writes the G-buffer. Needs
// frame.wgsl, trace.wgsl, cover.wgsl and weather.wgsl.

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) grid_index: u32,
}

var<private> box_indices: array<u32, 36> = array<u32, 36>(
    0u, 2u, 1u, 1u, 2u, 3u,
    4u, 5u, 6u, 5u, 7u, 6u,
    0u, 1u, 4u, 1u, 5u, 4u,
    2u, 6u, 3u, 3u, 6u, 7u,
    0u, 4u, 2u, 2u, 4u, 6u,
    1u, 3u, 5u, 3u, 7u, 5u,
);

@group(0) @binding(10) var<storage, read> visible_grids: array<u32>;

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) instance_index: u32) -> VertexOut {
    var output: VertexOut;
    output.grid_index = visible_grids[instance_index];
    let rec = grids[output.grid_index];
    let corner = box_indices[vertex_index];
    let unit = vec3<f32>(f32(corner & 1u), f32((corner >> 1u) & 1u), f32((corner >> 2u) & 1u));
    let local = unit * vec3<f32>(rec.dims) * frame.voxel_size;
    let world = rec.origin + grid_to_world(rec, local);
    output.position = frame.view_projection * vec4<f32>(world, 1.0);
    return output;
}

struct PixelOut {
    @location(0) position: vec4<f32>,
    @location(1) albedo: vec4<f32>,
    @location(2) surface: u32,
    @location(3) material: vec2<f32>,
    @builtin(frag_depth) depth: f32,
}

// Traces the ray through the pixel into a grid and writes what it hits. A
// fading grid is left out of the pixels its dither does not give it.
fn shade_primary(frag_coord: vec4<f32>, grid_index: u32) -> PixelOut {
    if (grid_dissolved(grids[grid_index].dissolve, vec2<i32>(frag_coord.xy))) {
        discard;
    }
    let ndc = (frag_coord.xy / vec2<f32>(frame.extent)) * 2.0 - 1.0;
    let ray = camera_ray(vec2<f32>(ndc.x, -ndc.y));

    var hit = empty_hit(1e6, grid_index);
    let threshold = select(0.0, 1.0, glass_sample(vec2<i32>(frag_coord.xy)));
    if (!trace_grid(grid_index, ray.origin, ray.direction, 1e6, threshold, &hit)) {
        discard;
    }

    let position = ray.origin + ray.direction * hit.t;
    let clip = frame.view_projection * vec4<f32>(position, 1.0);
    let palette_offset = grids[grid_index].palette_offset;

    var output: PixelOut;
    output.depth = clamp(clip.z / clip.w, 0.0, 1.0);
    output.position = vec4<f32>(position, hit.t);
    var albedo = palette_color(palette_offset, hit.material);
    let surface = palette_surface(palette_offset, hit.material);
    var material = surface.rg;
    if ((frame.weather_flags & WEATHER_FLAG_SURFACE) != 0u) {
        let record = grids[grid_index];
        let normal = grid_to_world_normal(record, face_normal(hit.face));
        let local = world_to_grid(record, position - record.origin) / frame.voxel_size;
        var input: SurfaceWeatherIn;
        input.position = position;
        input.normal = normal;
        input.voxel = vec3<i32>(floor(local - face_normal(hit.face) * 0.5));
        input.transmission = surface.b;
        let weathered = apply_surface_weather(input, albedo, material);
        albedo = weathered.albedo;
        material = weathered.material;
    }
    output.albedo = albedo;
    output.material = material;
    output.surface = encode_surface(grid_index, hit.face, surface.b > 0.0);
    return output;
}

@fragment
fn fs_main(@builtin(position) frag_coord: vec4<f32>, @location(0) @interpolate(flat) grid_index: u32) -> PixelOut {
    return shade_primary(frag_coord, grid_index);
}
