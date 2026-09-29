#include "frame.hlsli"
#include "trace.hlsli"
#include "weather.hlsli"

struct PixelIn {
    float4 frag_coord : SV_Position;
    [[vk::location(0)]] nointerpolation uint grid_index : TEXCOORD0;
};

#ifndef PRIMARY_DEPTH_SEMANTIC
#define PRIMARY_DEPTH_SEMANTIC SV_Depth
#endif

struct PixelOut {
    float4 position : SV_Target0;
    float4 albedo : SV_Target1;
    uint surface : SV_Target2;
    float2 material : SV_Target3;
    float depth : PRIMARY_DEPTH_SEMANTIC;
};

PixelOut main(PixelIn input) {
    const float2 ndc =
        (input.frag_coord.xy / float2(frame.extent)) * 2.0 - 1.0;
    float3 origin;
    float3 direction;
    camera_ray(float2(ndc.x, -ndc.y), origin, direction);

    Hit hit;
    hit.t = 1e6;
    hit.grid = input.grid_index;
    hit.material = 0u;
    hit.face = 0u;
    if (!trace_grid(input.grid_index, origin, direction, 1e6, 0.0, hit)) {
        discard;
    }

    const float3 position = origin + direction * hit.t;
    const float4 clip = mul(frame.view_projection, float4(position, 1.0));
    const uint palette_offset = grids[input.grid_index].palette_offset;

    PixelOut output;
    output.depth = clamp(clip.z / clip.w, 0.0, 1.0);
    output.position = float4(position, hit.t);
    float4 albedo = palette_color(palette_offset, hit.material);
    const float4 surface = palette_surface(palette_offset, hit.material);
    float2 material = surface.rg;
    if ((frame.weather_flags & weather_flag_surface) != 0u) {
        const GridRecord record = grids[input.grid_index];
        const float3 normal =
            grid_to_world_normal(record, face_normal(hit.face));
        const float3 local = world_to_grid(record, position - record.origin) /
                             frame.voxel_size;
        SurfaceWeatherIn weather;
        weather.position = position;
        weather.normal = normal;
        weather.voxel = int3(floor(local - face_normal(hit.face) * 0.5));
        weather.transmission = surface.b;
        apply_surface_weather(weather, albedo, material);
    }
    output.albedo = albedo;
    output.material = material;
    output.surface = encode_surface(input.grid_index, hit.face);
    return output;
}
