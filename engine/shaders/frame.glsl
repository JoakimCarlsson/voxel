#ifndef VOXEL_FRAME_GLSL
#define VOXEL_FRAME_GLSL

layout(std140, set = 0, binding = 0) uniform FrameUniforms {
    mat4 view_projection;
    mat4 prev_view_projection;
    vec3 camera_position;
    float z_near;
    vec3 camera_right;
    float near_half_width;
    vec3 camera_up;
    float near_half_height;
    vec3 camera_forward;
    uint orthographic;
    vec3 prev_camera_position;
    uint frame_index;
    vec3 ambient;
    uint light_count;
    vec3 sky_top;
    float sky_energy;
    vec3 sky_horizon;
    float exposure;
    vec3 sky_ground;
    uint tonemapper;
    uvec2 extent;
    uint grid_count;
    uint history_limit;
    float voxel_size;
    float ao_distance;
    uint ao_rays;
    uint background_mode;
    vec3 background_color;
    float ao_intensity;
    vec3 world_origin;
    uint world_enabled;
    uvec3 world_dims;
    uint light_words;
    uint tile_count_x;
    uint pad0;
    uint pad1;
    uint pad2;
} frame;

struct Light {
    vec3 position;
    uint kind;
    vec3 direction;
    float range;
    vec3 radiance;
    float inv_range_sq;
    float spot_scale;
    float spot_offset;
    float source_radius;
    uint flags;
};

struct GridRecord {
    vec3 origin;
    uint voxel_word_offset;
    uvec3 dims;
    uint palette_offset;
    vec3 basis_x;
    uint pad_x;
    vec3 basis_y;
    uint pad_y;
    vec3 basis_z;
    uint pad_z;
};

layout(std430, set = 0, binding = 1) readonly buffer Lights {
    Light lights[];
};

layout(std430, set = 0, binding = 2) readonly buffer Grids {
    GridRecord grids[];
};

layout(std430, set = 0, binding = 3) readonly buffer Voxels {
    uint voxels[];
};

layout(std430, set = 0, binding = 4) readonly buffer Palettes {
    vec4 palettes[];
};

layout(std430, set = 0, binding = 8) buffer LightClusters {
    uint clusters[];
};

const int world_occupancy_levels = 4;

layout(set = 0, binding = 5, r32ui) uniform uimage3D world_ids;
layout(set = 0, binding = 6, r32ui) uniform uimage3D
    world_occupancy[world_occupancy_levels];

const uint kind_directional = 0u;
const uint kind_point = 1u;
const uint kind_spot = 2u;
const uint flag_shadow = 1u;
const uint flag_lights_scene = 2u;
const uint flag_in_sky = 4u;
const uint background_sky = 1u;
const uint palette_entry_vec4s = 2u;
const uint no_grid = 0xFFFFFFFFu;
const uint tonemapper_aces = 1u;

vec3 face_normal(uint face) {
    vec3 normal = vec3(0.0);
    normal[int(face >> 1u)] = (face & 1u) == 0u ? 1.0 : -1.0;
    return normal;
}

vec3 grid_to_world(GridRecord rec, vec3 v) {
    return rec.basis_x * v.x + rec.basis_y * v.y + rec.basis_z * v.z;
}

vec3 world_to_grid(GridRecord rec, vec3 v) {
    return vec3(dot(rec.basis_x, v), dot(rec.basis_y, v), dot(rec.basis_z, v));
}

vec4 palette_color(uint palette_offset, uint material) {
    return palettes[(palette_offset + material) * palette_entry_vec4s];
}

vec4 palette_surface(uint palette_offset, uint material) {
    return palettes[(palette_offset + material) * palette_entry_vec4s + 1u];
}

uint encode_surface(uint grid, uint face) {
    return grid * 8u + face;
}

uint surface_face(uint surface) {
    return surface & 7u;
}

uint surface_grid(uint surface) {
    return surface >> 3u;
}

vec3 surface_normal(uint surface) {
    return grid_to_world(grids[surface_grid(surface)],
                         face_normal(surface_face(surface)));
}

void camera_ray(vec2 ndc, out vec3 origin, out vec3 direction) {
    const vec3 offset = frame.camera_right * (ndc.x * frame.near_half_width) +
                        frame.camera_up * (ndc.y * frame.near_half_height);
    if (frame.orthographic != 0u) {
        origin = frame.camera_position + offset;
        direction = frame.camera_forward;
    } else {
        origin = frame.camera_position;
        direction = normalize(frame.camera_forward * frame.z_near + offset);
    }
}

#endif
