#ifndef VOXEL_FRAME_HLSLI
#define VOXEL_FRAME_HLSLI

struct FrameUniforms {
    column_major float4x4 view_projection;
    column_major float4x4 prev_view_projection;
    float3 camera_position;
    float z_near;
    float3 camera_right;
    float near_half_width;
    float3 camera_up;
    float near_half_height;
    float3 camera_forward;
    uint orthographic;
    float3 prev_camera_position;
    uint frame_index;
    float3 ambient;
    uint light_count;
    float3 sky_top;
    float sky_energy;
    float3 sky_horizon;
    float exposure;
    float3 sky_ground;
    uint tonemapper;
    uint2 extent;
    uint grid_count;
    uint history_limit;
    float voxel_size;
    float ao_distance;
    uint ao_rays;
    uint background_mode;
    float3 background_color;
    float ao_intensity;
    float3 world_origin;
    uint world_enabled;
    uint3 world_dims;
    uint light_words;
    uint tile_count_x;
    uint profile_rays;
    uint transmissive_grid_count;
    uint fallback_grid_count;
    float3 volume_origin;
    float volume_cell;
    uint3 volume_dims;
    uint volume_shadows;
    float3 fog_color;
    float fog_density;
    float fog_height;
    float fog_falloff;
    float fog_anisotropy;
    float fog_distance;
    float fog_ambient;
    uint fog_enabled;
    float2 jitter;
    float shadow_softness;
    float taa_history_weight;
    uint taa_enabled;
    uint render_pad;
    uint bloom_enabled;
    float bloom_threshold;
    float bloom_intensity;
    uint bloom_pad;
    uint sky_model;
    float sky_haze;
    float star_energy;
    uint sky_light_count;
    float star_rotation_cos;
    float star_rotation_sin;
    float sky_altitude;
    uint sky_pad;
    float4 sky_light_direction[4];
    float4 sky_light_radiance[4];
    float3 star_axis;
    uint star_pad;
    uint clouds_enabled;
    float cloud_coverage;
    float cloud_density;
    float cloud_type;
    float cloud_bottom;
    float cloud_thickness;
    float cloud_erosion;
    float cloud_shadow_strength;
    float3 cloud_offset;
    float cloud_shadow_extent;
    float2 cloud_shadow_origin;
    uint cloud_history_valid;
    uint cloud_shadow_enabled;
    float3 cloud_shadow_direction;
    uint cloud_pad;
    float3 cloud_motion;
    uint cloud_motion_pad;
    float3 atmosphere_rayleigh;
    float atmosphere_rayleigh_height;
    float3 atmosphere_ozone;
    float atmosphere_mie_scattering;
    float atmosphere_ground;
    float atmosphere_top;
    float atmosphere_mie_height;
    float atmosphere_mie_extinction;
    float atmosphere_mie_g;
    float cloud_shape_scale;
    float cloud_detail_scale;
    float cloud_weather_scale;
    float cloud_extinction_scale;
    float cloud_forward_g;
    float cloud_back_g;
    float cloud_back_weight;
    float cloud_sun_scale;
    float cloud_ambient_scale;
    uint2 cloud_look_pad;
    float3 weather_wind;
    float precipitation_intensity;
    float3 precipitation_color;
    float precipitation_brightness;
    uint precipitation_kind;
    float precipitation_fall_speed;
    float precipitation_size;
    float precipitation_streak;
    float precipitation_radius;
    float precipitation_height;
    float precipitation_wind_drift;
    uint precipitation_drop_count;
    float3 snow_color;
    float wetness;
    float puddles;
    float snow_amount;
    float sheltered_wetness;
    float shelter_extent;
    float2 shelter_origin;
    float shelter_base;
    float shelter_range;
    float3 lightning_radiance;
    float weather_time;
    uint weather_flags;
    float weather_drift_x;
    float weather_drift_z;
    float weather_fall;
};

struct Light {
    float3 position;
    uint kind;
    float3 direction;
    float range;
    float3 radiance;
    float inv_range_sq;
    float spot_scale;
    float spot_offset;
    float source_radius;
    uint flags;
};

struct GridRecord {
    float3 origin;
    uint voxel_word_offset;
    uint3 dims;
    uint palette_offset;
    float3 basis_x;
    float inverse_x;
    float3 basis_y;
    float inverse_y;
    float3 basis_z;
    float inverse_z;
};

[[vk::binding(0, 0)]] ConstantBuffer<FrameUniforms> frame;
[[vk::binding(1, 0)]] StructuredBuffer<Light> lights;
[[vk::binding(2, 0)]] StructuredBuffer<GridRecord> grids;
[[vk::binding(3, 0)]] StructuredBuffer<uint> voxels;
[[vk::binding(4, 0)]] StructuredBuffer<float4> palettes;
[[vk::binding(7, 0)]] StructuredBuffer<GridRecord> previous_grids;
[[vk::binding(8, 0)]] RWStructuredBuffer<uint> clusters;
[[vk::binding(11, 0)]] StructuredBuffer<float> particle_density;
[[vk::binding(12, 0)]] StructuredBuffer<uint> transmissive_grids;
[[vk::binding(13, 0)]] StructuredBuffer<uint> fallback_grids;
[[vk::binding(14, 0)]] StructuredBuffer<uint> visible_grids;
[[vk::binding(16, 0)]] [[vk::image_format("r16f")]]
RWTexture2D<float> cloud_shadow_map;
#define VOXEL_READONLY [[vk::ext_decorate(24)]]
#define VOXEL_WRITEONLY [[vk::ext_decorate(25)]]

#ifdef VOXEL_COVER_WRITABLE
[[vk::binding(17, 0)]] [[vk::image_format("r32f")]]
RWTexture2D<float> weather_cover_map;
#else
[[vk::binding(17, 0)]] VOXEL_READONLY [[vk::image_format("r32f")]]
RWTexture2D<float> weather_cover_map;
#endif

static const int world_occupancy_levels = 4;

[[vk::binding(5, 0)]] [[vk::image_format("r32ui")]]
RWTexture3D<uint> world_ids;
[[vk::binding(6, 0)]] [[vk::image_format("r32ui")]]
RWTexture3D<uint> world_occupancy[world_occupancy_levels];

static const uint kind_directional = 0u;
static const uint kind_point = 1u;
static const uint kind_spot = 2u;
static const uint flag_shadow = 1u;
static const uint flag_lights_scene = 2u;
static const uint flag_in_sky = 4u;
static const uint flag_cloud_shadow = 8u;
static const uint cloud_shadow_size = 256u;
static const uint cloud_scale = 2u;
static const uint weather_cover_size = 256u;
static const uint weather_flag_surface = 1u;
static const uint weather_flag_precipitation = 2u;
static const uint weather_flag_cover = 4u;
static const float no_cover_height = -1.0e4;
static const float reflection_roughness = 0.3;
static const float wet_reflectance = 0.12;
static const uint background_sky = 1u;
static const uint sky_model_physical = 1u;
static const uint palette_entry_vec4s = 2u;
static const uint no_grid = 0xFFFFFFFFu;
static const uint tonemapper_aces = 1u;

float3 face_normal(uint face) {
    float3 normal = float3(0.0, 0.0, 0.0);
    normal[face >> 1u] = (face & 1u) == 0u ? 1.0 : -1.0;
    return normal;
}

float3 grid_to_world(GridRecord rec, float3 v) {
    return rec.basis_x * v.x + rec.basis_y * v.y + rec.basis_z * v.z;
}

float3 world_to_grid(GridRecord rec, float3 v) {
    return float3(dot(rec.basis_x, v) * rec.inverse_x,
                  dot(rec.basis_y, v) * rec.inverse_y,
                  dot(rec.basis_z, v) * rec.inverse_z);
}

float3 grid_to_world_normal(GridRecord rec, float3 n) {
    return normalize((rec.basis_x * rec.inverse_x * n.x) +
                     (rec.basis_y * rec.inverse_y * n.y) +
                     (rec.basis_z * rec.inverse_z * n.z));
}

float4 palette_color(uint palette_offset, uint material) {
    return palettes[(palette_offset + material) * palette_entry_vec4s];
}

float4 palette_surface(uint palette_offset, uint material) {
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

float3 previous_position(float3 position, uint surface) {
    const uint grid = surface_grid(surface);
    const GridRecord current = grids[grid];
    const GridRecord previous = previous_grids[grid];
    const float3 local = world_to_grid(current, position - current.origin);
    return previous.origin + grid_to_world(previous, local);
}

float3 surface_normal(uint surface) {
    return grid_to_world_normal(grids[surface_grid(surface)],
                                face_normal(surface_face(surface)));
}

float cloud_shadow_at(float3 position) {
    const float3 towards = frame.cloud_shadow_direction;
    const float3 ground = position - towards * (position.y / max(towards.y, 0.05));
    const float2 texel = (ground.xz - frame.cloud_shadow_origin) /
                             frame.cloud_shadow_extent * float(cloud_shadow_size) -
                         0.5;
    const int2 base = int2(floor(texel));
    const float2 f = texel - float2(base);
    const int2 last = int2(cloud_shadow_size - 1u, cloud_shadow_size - 1u);
    const float a = cloud_shadow_map[clamp(base, int2(0, 0), last)];
    const float b = cloud_shadow_map[clamp(base + int2(1, 0), int2(0, 0), last)];
    const float c = cloud_shadow_map[clamp(base + int2(0, 1), int2(0, 0), last)];
    const float d = cloud_shadow_map[clamp(base + int2(1, 1), int2(0, 0), last)];
    return lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y);
}

uint2 visibility_extent() {
    return (frame.extent + 1u) / 2u;
}

int2 representative_pixel(int2 visibility_pixel) {
    return visibility_pixel * 2;
}

void camera_ray(float2 ndc, out float3 origin, out float3 direction) {
    ndc -= float2(frame.jitter.x, -frame.jitter.y);
    const float3 offset = frame.camera_right * (ndc.x * frame.near_half_width) +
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
