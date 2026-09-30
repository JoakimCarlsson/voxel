#pragma once

#include <cmath>
#include <cstddef>

#if defined(__GNUC__) || defined(__clang__)
#define VOXEL_INLINE [[gnu::always_inline]] inline
#elif defined(_MSC_VER)
#define VOXEL_INLINE __forceinline
#else
#define VOXEL_INLINE inline
#endif

#if !defined(VOXEL_SIMD_SCALAR) && defined(__aarch64__) && defined(__ARM_NEON)
#define VOXEL_SIMD_NEON 1
#include <arm_neon.h>
#elif (defined(__GNUC__) || defined(__clang__)) && !defined(VOXEL_SIMD_SCALAR)
#define VOXEL_SIMD_VECTOR_EXTENSIONS 1
#endif

#if defined(VOXEL_SIMD_VECTOR_EXTENSIONS) && defined(__x86_64__)
#define VOXEL_SIMD_WIDE8 1
#endif

namespace voxel::simd {

inline constexpr std::size_t lane_width = 4;

#if defined(VOXEL_SIMD_NEON)

struct MaskW {
    uint32x4_t v;
};

struct FloatW {
    float32x4_t v;

    FloatW() noexcept : v(vdupq_n_f32(0.0F)) {}
    explicit FloatW(float s) noexcept : v(vdupq_n_f32(s)) {}
    explicit FloatW(float32x4_t raw) noexcept : v(raw) {}
    FloatW(float a, float b, float c, float d) noexcept {
        const float lanes[4] = {a, b, c, d};
        v = vld1q_f32(lanes);
    }
};

[[nodiscard]] VOXEL_INLINE float get_lane(const FloatW& value,
                                          std::size_t index) noexcept {
    float lanes[4];
    vst1q_f32(lanes, value.v);
    return lanes[index];
}

VOXEL_INLINE void set_lane(FloatW& value, std::size_t index, float x) noexcept {
    float lanes[4];
    vst1q_f32(lanes, value.v);
    lanes[index] = x;
    value.v = vld1q_f32(lanes);
}

[[nodiscard]] VOXEL_INLINE FloatW operator+(FloatW a, FloatW b) noexcept {
    return FloatW{vaddq_f32(a.v, b.v)};
}
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a, FloatW b) noexcept {
    return FloatW{vsubq_f32(a.v, b.v)};
}
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, FloatW b) noexcept {
    return FloatW{vmulq_f32(a.v, b.v)};
}
[[nodiscard]] VOXEL_INLINE FloatW operator/(FloatW a, FloatW b) noexcept {
    return FloatW{vdivq_f32(a.v, b.v)};
}
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a) noexcept {
    return FloatW{vnegq_f32(a.v)};
}
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, float s) noexcept {
    return a * FloatW{s};
}
[[nodiscard]] VOXEL_INLINE FloatW operator*(float s, FloatW a) noexcept {
    return FloatW{s} * a;
}

[[nodiscard]] VOXEL_INLINE MaskW greater(FloatW a, FloatW b) noexcept {
    return MaskW{vcgtq_f32(a.v, b.v)};
}
[[nodiscard]] VOXEL_INLINE MaskW less(FloatW a, FloatW b) noexcept {
    return MaskW{vcltq_f32(a.v, b.v)};
}
[[nodiscard]] VOXEL_INLINE MaskW less_equal(FloatW a, FloatW b) noexcept {
    return MaskW{vcleq_f32(a.v, b.v)};
}
[[nodiscard]] VOXEL_INLINE MaskW not_equal(FloatW a, FloatW b) noexcept {
    return MaskW{vmvnq_u32(vceqq_f32(a.v, b.v))};
}
[[nodiscard]] VOXEL_INLINE MaskW both(MaskW a, MaskW b) noexcept {
    return MaskW{vandq_u32(a.v, b.v)};
}
[[nodiscard]] VOXEL_INLINE FloatW select(MaskW mask, FloatW yes,
                                         FloatW no) noexcept {
    return FloatW{vbslq_f32(mask.v, yes.v, no.v)};
}
[[nodiscard]] VOXEL_INLINE bool any(MaskW mask) noexcept {
    return vmaxvq_u32(mask.v) != 0U;
}

[[nodiscard]] VOXEL_INLINE FloatW sqrt(FloatW a) noexcept {
    return FloatW{vsqrtq_f32(a.v)};
}

[[nodiscard]] VOXEL_INLINE FloatW load4(const float* source) noexcept {
    return FloatW{vld1q_f32(source)};
}

VOXEL_INLINE void store4(float* destination, FloatW value) noexcept {
    vst1q_f32(destination, value.v);
}

#elif defined(VOXEL_SIMD_VECTOR_EXTENSIONS)

using RawFloats = float __attribute__((vector_size(16)));
using RawMask = int __attribute__((vector_size(16)));

struct MaskW {
    RawMask v;
};

struct FloatW {
    RawFloats v;

    FloatW() noexcept : v{0.0F, 0.0F, 0.0F, 0.0F} {}
    explicit FloatW(float s) noexcept : v{s, s, s, s} {}
    explicit FloatW(RawFloats raw) noexcept : v(raw) {}
    FloatW(float a, float b, float c, float d) noexcept : v{a, b, c, d} {}
};

[[nodiscard]] VOXEL_INLINE float get_lane(const FloatW& value,
                                          std::size_t index) noexcept {
    return value.v[index];
}

VOXEL_INLINE void set_lane(FloatW& value, std::size_t index, float x) noexcept {
    value.v[index] = x;
}

[[nodiscard]] VOXEL_INLINE FloatW operator+(FloatW a, FloatW b) noexcept {
    return FloatW{a.v + b.v};
}
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a, FloatW b) noexcept {
    return FloatW{a.v - b.v};
}
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, FloatW b) noexcept {
    return FloatW{a.v * b.v};
}
[[nodiscard]] VOXEL_INLINE FloatW operator/(FloatW a, FloatW b) noexcept {
    return FloatW{a.v / b.v};
}
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a) noexcept {
    return FloatW{-a.v};
}
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, float s) noexcept {
    return a * FloatW{s};
}
[[nodiscard]] VOXEL_INLINE FloatW operator*(float s, FloatW a) noexcept {
    return FloatW{s} * a;
}

[[nodiscard]] VOXEL_INLINE MaskW greater(FloatW a, FloatW b) noexcept {
    return MaskW{a.v > b.v};
}
[[nodiscard]] VOXEL_INLINE MaskW less(FloatW a, FloatW b) noexcept {
    return MaskW{a.v < b.v};
}
[[nodiscard]] VOXEL_INLINE MaskW less_equal(FloatW a, FloatW b) noexcept {
    return MaskW{a.v <= b.v};
}
[[nodiscard]] VOXEL_INLINE MaskW not_equal(FloatW a, FloatW b) noexcept {
    return MaskW{a.v != b.v};
}
[[nodiscard]] VOXEL_INLINE MaskW both(MaskW a, MaskW b) noexcept {
    return MaskW{a.v & b.v};
}
[[nodiscard]] VOXEL_INLINE FloatW select(MaskW mask, FloatW yes,
                                         FloatW no) noexcept {
    return FloatW{mask.v ? yes.v : no.v};
}
[[nodiscard]] VOXEL_INLINE bool any(MaskW mask) noexcept {
    return (mask.v[0] | mask.v[1] | mask.v[2] | mask.v[3]) != 0;
}

[[nodiscard]] VOXEL_INLINE FloatW sqrt(FloatW a) noexcept {
    return FloatW{std::sqrt(a.v[0]), std::sqrt(a.v[1]), std::sqrt(a.v[2]),
                  std::sqrt(a.v[3])};
}

[[nodiscard]] VOXEL_INLINE FloatW load4(const float* source) noexcept {
    RawFloats raw;
    __builtin_memcpy(&raw, source, sizeof(raw));
    return FloatW{raw};
}

VOXEL_INLINE void store4(float* destination, FloatW value) noexcept {
    __builtin_memcpy(destination, &value.v, sizeof(value.v));
}

#else

struct MaskW {
    bool lanes[4];
};

struct FloatW {
    float lanes[4];

    FloatW() noexcept : lanes{0.0F, 0.0F, 0.0F, 0.0F} {}
    explicit FloatW(float s) noexcept : lanes{s, s, s, s} {}
    FloatW(float a, float b, float c, float d) noexcept : lanes{a, b, c, d} {}
};

[[nodiscard]] VOXEL_INLINE float get_lane(const FloatW& value,
                                          std::size_t index) noexcept {
    return value.lanes[index];
}

VOXEL_INLINE void set_lane(FloatW& value, std::size_t index, float x) noexcept {
    value.lanes[index] = x;
}

template <class Op>
[[nodiscard]] VOXEL_INLINE FloatW map2(FloatW a, FloatW b, Op op) noexcept {
    FloatW out;
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = op(a.lanes[i], b.lanes[i]);
    }
    return out;
}

template <class Op>
[[nodiscard]] VOXEL_INLINE MaskW compare(FloatW a, FloatW b, Op op) noexcept {
    MaskW out{};
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = op(a.lanes[i], b.lanes[i]);
    }
    return out;
}

[[nodiscard]] VOXEL_INLINE FloatW operator+(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x + y; });
}
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x - y; });
}
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x * y; });
}
[[nodiscard]] VOXEL_INLINE FloatW operator/(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x / y; });
}
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a) noexcept {
    return map2(a, a, [](float x, float) { return -x; });
}
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, float s) noexcept {
    return a * FloatW{s};
}
[[nodiscard]] VOXEL_INLINE FloatW operator*(float s, FloatW a) noexcept {
    return FloatW{s} * a;
}
[[nodiscard]] VOXEL_INLINE MaskW greater(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x > y; });
}
[[nodiscard]] VOXEL_INLINE MaskW less(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x < y; });
}
[[nodiscard]] VOXEL_INLINE MaskW less_equal(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x <= y; });
}
[[nodiscard]] VOXEL_INLINE MaskW not_equal(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x != y; });
}
[[nodiscard]] VOXEL_INLINE MaskW both(MaskW a, MaskW b) noexcept {
    MaskW out{};
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = a.lanes[i] && b.lanes[i];
    }
    return out;
}
[[nodiscard]] VOXEL_INLINE FloatW select(MaskW mask, FloatW yes,
                                         FloatW no) noexcept {
    FloatW out;
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = mask.lanes[i] ? yes.lanes[i] : no.lanes[i];
    }
    return out;
}
[[nodiscard]] VOXEL_INLINE bool any(MaskW mask) noexcept {
    return mask.lanes[0] || mask.lanes[1] || mask.lanes[2] || mask.lanes[3];
}
[[nodiscard]] VOXEL_INLINE FloatW sqrt(FloatW a) noexcept {
    return map2(a, a, [](float x, float) { return std::sqrt(x); });
}
[[nodiscard]] VOXEL_INLINE FloatW load4(const float* source) noexcept {
    return FloatW{source[0], source[1], source[2], source[3]};
}
VOXEL_INLINE void store4(float* destination, FloatW value) noexcept {
    for (std::size_t i = 0; i < 4; ++i) {
        destination[i] = value.lanes[i];
    }
}

#endif

#if defined(VOXEL_SIMD_WIDE8)

using RawFloats8 = float __attribute__((vector_size(32)));
using RawMask8 = int __attribute__((vector_size(32)));

struct alignas(32) MaskW8 {
    RawMask8 v;
};

struct alignas(32) FloatW8 {
    RawFloats8 v;

    VOXEL_INLINE FloatW8() noexcept : v{} {}
    VOXEL_INLINE explicit FloatW8(float s) noexcept
        : v{s, s, s, s, s, s, s, s} {}
    VOXEL_INLINE explicit FloatW8(const RawFloats8& raw) noexcept : v(raw) {}
    VOXEL_INLINE FloatW8(FloatW lo, FloatW hi) noexcept
        : v{lo.v[0], lo.v[1], lo.v[2], lo.v[3],
            hi.v[0], hi.v[1], hi.v[2], hi.v[3]} {}
};

[[nodiscard]] VOXEL_INLINE float get_lane(const FloatW8& value,
                                          std::size_t index) noexcept {
    return value.v[index];
}

VOXEL_INLINE void set_lane(FloatW8& value, std::size_t index,
                           float x) noexcept {
    value.v[index] = x;
}

[[nodiscard]] VOXEL_INLINE FloatW8 operator+(FloatW8 a, FloatW8 b) noexcept {
    return FloatW8{a.v + b.v};
}
[[nodiscard]] VOXEL_INLINE FloatW8 operator-(FloatW8 a, FloatW8 b) noexcept {
    return FloatW8{a.v - b.v};
}
[[nodiscard]] VOXEL_INLINE FloatW8 operator*(FloatW8 a, FloatW8 b) noexcept {
    return FloatW8{a.v * b.v};
}
[[nodiscard]] VOXEL_INLINE FloatW8 operator/(FloatW8 a, FloatW8 b) noexcept {
    return FloatW8{a.v / b.v};
}
[[nodiscard]] VOXEL_INLINE FloatW8 operator-(FloatW8 a) noexcept {
    return FloatW8{-a.v};
}
[[nodiscard]] VOXEL_INLINE FloatW8 operator*(FloatW8 a, float s) noexcept {
    return a * FloatW8{s};
}
[[nodiscard]] VOXEL_INLINE FloatW8 operator*(float s, FloatW8 a) noexcept {
    return FloatW8{s} * a;
}

[[nodiscard]] VOXEL_INLINE MaskW8 greater(FloatW8 a, FloatW8 b) noexcept {
    return MaskW8{a.v > b.v};
}
[[nodiscard]] VOXEL_INLINE MaskW8 less(FloatW8 a, FloatW8 b) noexcept {
    return MaskW8{a.v < b.v};
}
[[nodiscard]] VOXEL_INLINE MaskW8 less_equal(FloatW8 a, FloatW8 b) noexcept {
    return MaskW8{a.v <= b.v};
}
[[nodiscard]] VOXEL_INLINE MaskW8 not_equal(FloatW8 a, FloatW8 b) noexcept {
    return MaskW8{a.v != b.v};
}
[[nodiscard]] VOXEL_INLINE MaskW8 both(MaskW8 a, MaskW8 b) noexcept {
    return MaskW8{a.v & b.v};
}
[[nodiscard]] VOXEL_INLINE FloatW8 select(MaskW8 mask, FloatW8 yes,
                                          FloatW8 no) noexcept {
    return FloatW8{mask.v ? yes.v : no.v};
}
[[nodiscard]] VOXEL_INLINE bool any(MaskW8 mask) noexcept {
    return (mask.v[0] | mask.v[1] | mask.v[2] | mask.v[3] | mask.v[4] |
            mask.v[5] | mask.v[6] | mask.v[7]) != 0;
}
[[nodiscard]] VOXEL_INLINE FloatW8 sqrt(FloatW8 a) noexcept {
    FloatW8 out;
    for (std::size_t i = 0; i < 8; ++i) {
        out.v[i] = std::sqrt(a.v[i]);
    }
    return out;
}
[[nodiscard]] VOXEL_INLINE FloatW8 max(FloatW8 a, FloatW8 b) noexcept {
    return select(greater(a, b), a, b);
}
[[nodiscard]] VOXEL_INLINE FloatW8 min(FloatW8 a, FloatW8 b) noexcept {
    return select(less(a, b), a, b);
}

#endif

[[nodiscard]] VOXEL_INLINE FloatW max(FloatW a, FloatW b) noexcept {
    return select(greater(a, b), a, b);
}
[[nodiscard]] VOXEL_INLINE FloatW min(FloatW a, FloatW b) noexcept {
    return select(less(a, b), a, b);
}

VOXEL_INLINE void transpose4(FloatW& r0, FloatW& r1, FloatW& r2,
                             FloatW& r3) noexcept {
    const FloatW c0{get_lane(r0, 0), get_lane(r1, 0), get_lane(r2, 0),
                    get_lane(r3, 0)};
    const FloatW c1{get_lane(r0, 1), get_lane(r1, 1), get_lane(r2, 1),
                    get_lane(r3, 1)};
    const FloatW c2{get_lane(r0, 2), get_lane(r1, 2), get_lane(r2, 2),
                    get_lane(r3, 2)};
    const FloatW c3{get_lane(r0, 3), get_lane(r1, 3), get_lane(r2, 3),
                    get_lane(r3, 3)};
    r0 = c0;
    r1 = c1;
    r2 = c2;
    r3 = c3;
}

VOXEL_INLINE void set_lane(float& value, std::size_t, float x) noexcept {
    value = x;
}
[[nodiscard]] VOXEL_INLINE float get_lane(const float& value,
                                          std::size_t) noexcept {
    return value;
}

[[nodiscard]] VOXEL_INLINE float max(float a, float b) noexcept {
    return a > b ? a : b;
}
[[nodiscard]] VOXEL_INLINE float min(float a, float b) noexcept {
    return a < b ? a : b;
}
[[nodiscard]] VOXEL_INLINE float sqrt(float a) noexcept {
    return std::sqrt(a);
}
[[nodiscard]] VOXEL_INLINE bool greater(float a, float b) noexcept {
    return a > b;
}
[[nodiscard]] VOXEL_INLINE bool less(float a, float b) noexcept {
    return a < b;
}
[[nodiscard]] VOXEL_INLINE bool less_equal(float a, float b) noexcept {
    return a <= b;
}
[[nodiscard]] VOXEL_INLINE bool not_equal(float a, float b) noexcept {
    return a != b;
}
[[nodiscard]] VOXEL_INLINE bool both(bool a, bool b) noexcept {
    return a && b;
}
[[nodiscard]] VOXEL_INLINE float select(bool mask, float yes,
                                        float no) noexcept {
    return mask ? yes : no;
}
[[nodiscard]] VOXEL_INLINE bool any(bool mask) noexcept {
    return mask;
}

template <class F> inline constexpr std::size_t width_of = lane_width;
template <> inline constexpr std::size_t width_of<float> = 1;
#if defined(VOXEL_SIMD_WIDE8)
template <> inline constexpr std::size_t width_of<FloatW8> = 8;
#endif

} // namespace voxel::simd
