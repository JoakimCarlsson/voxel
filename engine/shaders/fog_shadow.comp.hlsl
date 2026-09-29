#include "fog_shadow.hlsli"

[[vk::binding(0, 1)]] VOXEL_WRITEONLY [[vk::image_format("r32f")]]
RWTexture3D<float> sun_visibility;

[numthreads(4, 4, 4)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const uint3 cell = uint3(thread_id.xy, thread_id.z + fog_shadow.slice_begin);
    if (any(cell >= fog_shadow.dims)) {
        return;
    }
    const uint sun = fog_sun_light();
    if (sun == no_fog_sun) {
        sun_visibility[cell] = 1.0;
        return;
    }
    const float3 p = fog_shadow.origin + (float3(cell) + 0.5) * fog_shadow.cell;
    const Light light = lights[sun];
    LightSample s;
    if (!sample_light(light, p, float2(0.0, 0.0), s)) {
        sun_visibility[cell] = 1.0;
        return;
    }
    sun_visibility[cell] = fog_light_visibility(light, p, s);
}
