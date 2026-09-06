#version 450

layout(location = 0) in vec2 clip_xy;
layout(location = 0) out vec4 out_color;

layout(std140, set = 0, binding = 0) uniform FrameUniforms {
    mat4 view_projection;
    vec3 camera_position;
    float z_near;
    vec3 camera_right;
    float near_half_width;
    vec3 camera_up;
    float near_half_height;
    vec3 camera_forward;
    uint orthographic;
    vec3 sun_direction;
    float sun_energy;
    vec3 sun_color;
    float ambient_energy;
    vec3 ambient_color;
    float pad;
} frame;

layout(std430, set = 0, binding = 1) readonly buffer Voxels {
    uint packed_materials[];
};

layout(std430, set = 0, binding = 2) readonly buffer Palette {
    vec4 colors[];
};

layout(push_constant) uniform GridConstants {
    vec3 grid_origin;
    float voxel_size;
    uvec3 grid_dims;
    uint pad;
} grid;

uint material_at(ivec3 cell) {
    const uint index = uint(cell.x) + grid.grid_dims.x *
                       (uint(cell.y) + grid.grid_dims.y * uint(cell.z));
    return (packed_materials[index >> 2] >> ((index & 3u) * 8u)) & 0xFFu;
}

bool inside(ivec3 cell) {
    return all(greaterThanEqual(cell, ivec3(0))) &&
           all(lessThan(cell, ivec3(grid.grid_dims)));
}

vec3 shade(uint material, vec3 normal) {
    const float sun = max(dot(normal, -frame.sun_direction), 0.0);
    const vec3 light = frame.ambient_color * frame.ambient_energy +
                       frame.sun_color * (frame.sun_energy * sun);
    return colors[material].rgb * light;
}

void main() {
    const vec2 ndc = vec2(clip_xy.x, -clip_xy.y);
    const vec3 offset = frame.camera_right * (ndc.x * frame.near_half_width) +
                        frame.camera_up * (ndc.y * frame.near_half_height);
    vec3 ray_origin = frame.camera_position;
    vec3 ray_direction = frame.camera_forward;
    if (frame.orthographic != 0u) {
        ray_origin += offset;
    } else {
        ray_direction = normalize(frame.camera_forward * frame.z_near + offset);
    }

    const vec3 origin = (ray_origin - grid.grid_origin) / grid.voxel_size;
    const vec3 bounds = vec3(grid.grid_dims);
    const vec3 inv_direction = 1.0 / ray_direction;
    const vec3 t_lower = (vec3(0.0) - origin) * inv_direction;
    const vec3 t_upper = (bounds - origin) * inv_direction;
    const vec3 t_near = min(t_lower, t_upper);
    const vec3 t_far = max(t_lower, t_upper);
    const float t_entry = max(max(t_near.x, t_near.y), max(t_near.z, 0.0));
    const float t_exit = min(min(t_far.x, t_far.y), t_far.z);
    if (t_entry > t_exit) {
        discard;
    }

    const vec3 entry = origin + ray_direction * t_entry;
    ivec3 cell = clamp(ivec3(floor(entry)), ivec3(0), ivec3(bounds) - 1);
    const ivec3 step = ivec3(sign(ray_direction));
    const vec3 t_delta = abs(inv_direction);
    const vec3 next_boundary = vec3(cell) + max(vec3(step), vec3(0.0));
    vec3 t_max = (next_boundary - origin) * inv_direction;

    vec3 normal = vec3(0.0);
    if (t_entry > 0.0) {
        if (t_near.x >= t_near.y && t_near.x >= t_near.z) {
            normal = vec3(-step.x, 0.0, 0.0);
        } else if (t_near.y >= t_near.z) {
            normal = vec3(0.0, -step.y, 0.0);
        } else {
            normal = vec3(0.0, 0.0, -step.z);
        }
    }

    float t_hit = t_entry;
    const uint max_steps = grid.grid_dims.x + grid.grid_dims.y + grid.grid_dims.z;
    for (uint i = 0u; i <= max_steps; ++i) {
        if (!inside(cell)) {
            discard;
        }
        const uint material = material_at(cell);
        if (material != 0u) {
            const vec3 hit = ray_origin + ray_direction * (t_hit * grid.voxel_size);
            const vec4 clip = frame.view_projection * vec4(hit, 1.0);
            const float depth = clip.z / clip.w;
            if (clip.w <= 0.0 || depth > 1.0) {
                discard;
            }
            gl_FragDepth = depth;
            out_color = vec4(shade(material, normal), 1.0);
            return;
        }
        if (t_max.x < t_max.y && t_max.x < t_max.z) {
            t_hit = t_max.x;
            cell.x += step.x;
            t_max.x += t_delta.x;
            normal = vec3(-step.x, 0.0, 0.0);
        } else if (t_max.y < t_max.z) {
            t_hit = t_max.y;
            cell.y += step.y;
            t_max.y += t_delta.y;
            normal = vec3(0.0, -step.y, 0.0);
        } else {
            t_hit = t_max.z;
            cell.z += step.z;
            t_max.z += t_delta.z;
            normal = vec3(0.0, 0.0, -step.z);
        }
    }
    discard;
}
