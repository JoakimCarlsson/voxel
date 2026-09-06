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

const uint kind_directional = 0u;
const uint kind_point = 1u;
const uint kind_spot = 2u;
const uint flag_shadow = 1u;
const uint flag_lights_scene = 2u;
const uint flag_in_sky = 4u;
const uint background_sky = 1u;
const uint tonemapper_aces = 1u;

vec3 face_normal(uint face) {
    vec3 normal = vec3(0.0);
    normal[int(face >> 1u)] = (face & 1u) == 0u ? 1.0 : -1.0;
    return normal;
}

uint decode_face(float encoded) {
    return uint(round(encoded * 255.0));
}

float encode_face(uint face) {
    return float(face) / 255.0;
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
