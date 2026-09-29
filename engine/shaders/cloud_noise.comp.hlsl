[[vk::binding(0, 1)]] [[vk::image_format("rgba8")]] RWTexture3D<float4> shape_noise;
[[vk::binding(1, 1)]] [[vk::image_format("rgba8")]] RWTexture3D<float4> detail_noise;
[[vk::binding(2, 1)]] [[vk::image_format("rgba8")]] RWTexture2D<float4> weather_noise;

struct NoiseConstants {
    uint mode;
    uint size;
    uint2 padding;
};
[[vk::push_constant]] NoiseConstants noise;

static const uint noise_shape = 0u;
static const uint noise_detail = 1u;

uint3 pcg3(uint3 v) {
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> 16u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

float3 hash3(int3 cell, int period) {
    const uint3 wrapped = uint3(cell + period) % uint(period);
    return float3(pcg3(wrapped)) / 4294967296.0;
}

float worley(float3 p, int cells) {
    const float3 q = p * float(cells);
    const int3 base = int3(floor(q));
    const float3 f = q - float3(base);
    float nearest = 1e9;
    for (int z = -1; z <= 1; ++z) {
        for (int y = -1; y <= 1; ++y) {
            for (int x = -1; x <= 1; ++x) {
                const int3 offset = int3(x, y, z);
                const float3 feature = float3(offset) + hash3(base + offset, cells);
                const float3 delta = feature - f;
                nearest = min(nearest, dot(delta, delta));
            }
        }
    }
    return 1.0 - saturate(sqrt(nearest));
}

float worley_fbm(float3 p, int cells) {
    return worley(p, cells) * 0.625 + worley(p, cells * 2) * 0.25 +
           worley(p, cells * 4) * 0.125;
}

float3 gradient(int3 cell, int period) {
    return normalize(hash3(cell, period) * 2.0 - 1.0 + 1e-5);
}

float perlin(float3 p, int period) {
    const float3 q = p * float(period);
    const int3 base = int3(floor(q));
    const float3 f = q - float3(base);
    const float3 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float corners[8];
    for (int i = 0; i < 8; ++i) {
        const int3 offset = int3(i & 1, (i >> 1) & 1, (i >> 2) & 1);
        corners[i] = dot(gradient(base + offset, period), f - float3(offset));
    }
    const float x00 = lerp(corners[0], corners[1], u.x);
    const float x10 = lerp(corners[2], corners[3], u.x);
    const float x01 = lerp(corners[4], corners[5], u.x);
    const float x11 = lerp(corners[6], corners[7], u.x);
    return lerp(lerp(x00, x10, u.y), lerp(x01, x11, u.y), u.z);
}

float perlin_fbm(float3 p, int period, int octaves) {
    float sum = 0.0;
    float amplitude = 1.0;
    float total = 0.0;
    for (int octave = 0; octave < octaves; ++octave) {
        sum += perlin(p, period << octave) * amplitude;
        total += amplitude;
        amplitude *= 0.5;
    }
    return saturate(sum / total * 1.2 + 0.5);
}

[numthreads(4, 4, 4)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= noise.size)) {
        return;
    }
    if (noise.mode == noise_shape) {
        if (id.z >= noise.size) {
            return;
        }
        const float3 p = (float3(id) + 0.5) / float(noise.size);
        const float value = perlin_fbm(p, 4, 4);
        const float cellular = worley_fbm(p, 4);
        shape_noise[id] = float4(cellular + value * (1.0 - cellular),
                                 worley_fbm(p, 4), worley_fbm(p, 8),
                                 worley_fbm(p, 16));
        return;
    }
    if (noise.mode == noise_detail) {
        if (id.z >= noise.size) {
            return;
        }
        const float3 p = (float3(id) + 0.5) / float(noise.size);
        detail_noise[id] =
            float4(worley_fbm(p, 2), worley_fbm(p, 4), worley_fbm(p, 8), 1.0);
        return;
    }
    if (id.z != 0u) {
        return;
    }
    const float3 p = float3((float2(id.xy) + 0.5) / float(noise.size), 0.0);
    const float coverage = perlin_fbm(p, 4, 4);
    const float cellular = worley_fbm(p, 10);
    weather_noise[id.xy] = float4(saturate(cellular * 0.8 + coverage * 0.35 - 0.1),
                                  perlin_fbm(p + float3(0.0, 0.0, 0.5), 2, 3), 0.0,
                                  1.0);
}
