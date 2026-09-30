#pragma once

#include <cmath>
#include <cstddef>

#if (defined(__GNUC__) || defined(__clang__)) && !defined(VOXEL_SIMD_SCALAR)
#define VOXEL_SIMD_VECTOR_EXTENSIONS 1
#endif

namespace voxel::simd {

inline constexpr std::size_t lane_width = 4;

#if defined(VOXEL_SIMD_VECTOR_EXTENSIONS)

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

[[nodiscard]] inline float get_lane(const FloatW& value,
                                    std::size_t index) noexcept {
    return value.v[index];
}

inline void set_lane(FloatW& value, std::size_t index, float x) noexcept {
    value.v[index] = x;
}

[[nodiscard]] inline FloatW operator+(FloatW a, FloatW b) noexcept {
    return FloatW{a.v + b.v};
}
[[nodiscard]] inline FloatW operator-(FloatW a, FloatW b) noexcept {
    return FloatW{a.v - b.v};
}
[[nodiscard]] inline FloatW operator*(FloatW a, FloatW b) noexcept {
    return FloatW{a.v * b.v};
}
[[nodiscard]] inline FloatW operator/(FloatW a, FloatW b) noexcept {
    return FloatW{a.v / b.v};
}
[[nodiscard]] inline FloatW operator-(FloatW a) noexcept {
    return FloatW{-a.v};
}
[[nodiscard]] inline FloatW operator*(FloatW a, float s) noexcept {
    return a * FloatW{s};
}
[[nodiscard]] inline FloatW operator*(float s, FloatW a) noexcept {
    return FloatW{s} * a;
}

[[nodiscard]] inline MaskW greater(FloatW a, FloatW b) noexcept {
    return MaskW{a.v > b.v};
}
[[nodiscard]] inline MaskW less(FloatW a, FloatW b) noexcept {
    return MaskW{a.v < b.v};
}
[[nodiscard]] inline MaskW less_equal(FloatW a, FloatW b) noexcept {
    return MaskW{a.v <= b.v};
}
[[nodiscard]] inline MaskW not_equal(FloatW a, FloatW b) noexcept {
    return MaskW{a.v != b.v};
}
[[nodiscard]] inline MaskW both(MaskW a, MaskW b) noexcept {
    return MaskW{a.v & b.v};
}
[[nodiscard]] inline FloatW select(MaskW mask, FloatW yes, FloatW no) noexcept {
    return FloatW{mask.v ? yes.v : no.v};
}
[[nodiscard]] inline bool any(MaskW mask) noexcept {
    return (mask.v[0] | mask.v[1] | mask.v[2] | mask.v[3]) != 0;
}

[[nodiscard]] inline FloatW sqrt(FloatW a) noexcept {
    return FloatW{std::sqrt(a.v[0]), std::sqrt(a.v[1]), std::sqrt(a.v[2]),
                  std::sqrt(a.v[3])};
}

[[nodiscard]] inline FloatW load4(const float* source) noexcept {
    RawFloats raw;
    __builtin_memcpy(&raw, source, sizeof(raw));
    return FloatW{raw};
}

inline void store4(float* destination, FloatW value) noexcept {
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

[[nodiscard]] inline float get_lane(const FloatW& value,
                                    std::size_t index) noexcept {
    return value.lanes[index];
}

inline void set_lane(FloatW& value, std::size_t index, float x) noexcept {
    value.lanes[index] = x;
}

template <class Op>
[[nodiscard]] inline FloatW map2(FloatW a, FloatW b, Op op) noexcept {
    FloatW out;
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = op(a.lanes[i], b.lanes[i]);
    }
    return out;
}

template <class Op>
[[nodiscard]] inline MaskW compare(FloatW a, FloatW b, Op op) noexcept {
    MaskW out{};
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = op(a.lanes[i], b.lanes[i]);
    }
    return out;
}

[[nodiscard]] inline FloatW operator+(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x + y; });
}
[[nodiscard]] inline FloatW operator-(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x - y; });
}
[[nodiscard]] inline FloatW operator*(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x * y; });
}
[[nodiscard]] inline FloatW operator/(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x / y; });
}
[[nodiscard]] inline FloatW operator-(FloatW a) noexcept {
    return map2(a, a, [](float x, float) { return -x; });
}
[[nodiscard]] inline FloatW operator*(FloatW a, float s) noexcept {
    return a * FloatW{s};
}
[[nodiscard]] inline FloatW operator*(float s, FloatW a) noexcept {
    return FloatW{s} * a;
}
[[nodiscard]] inline MaskW greater(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x > y; });
}
[[nodiscard]] inline MaskW less(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x < y; });
}
[[nodiscard]] inline MaskW less_equal(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x <= y; });
}
[[nodiscard]] inline MaskW not_equal(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x != y; });
}
[[nodiscard]] inline MaskW both(MaskW a, MaskW b) noexcept {
    MaskW out{};
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = a.lanes[i] && b.lanes[i];
    }
    return out;
}
[[nodiscard]] inline FloatW select(MaskW mask, FloatW yes, FloatW no) noexcept {
    FloatW out;
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = mask.lanes[i] ? yes.lanes[i] : no.lanes[i];
    }
    return out;
}
[[nodiscard]] inline bool any(MaskW mask) noexcept {
    return mask.lanes[0] || mask.lanes[1] || mask.lanes[2] || mask.lanes[3];
}
[[nodiscard]] inline FloatW sqrt(FloatW a) noexcept {
    return map2(a, a, [](float x, float) { return std::sqrt(x); });
}
[[nodiscard]] inline FloatW load4(const float* source) noexcept {
    return FloatW{source[0], source[1], source[2], source[3]};
}
inline void store4(float* destination, FloatW value) noexcept {
    for (std::size_t i = 0; i < 4; ++i) {
        destination[i] = value.lanes[i];
    }
}

#endif

[[nodiscard]] inline FloatW max(FloatW a, FloatW b) noexcept {
    return select(greater(a, b), a, b);
}
[[nodiscard]] inline FloatW min(FloatW a, FloatW b) noexcept {
    return select(less(a, b), a, b);
}

inline void transpose4(FloatW& r0, FloatW& r1, FloatW& r2,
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

inline void set_lane(float& value, std::size_t, float x) noexcept {
    value = x;
}
[[nodiscard]] inline float get_lane(const float& value, std::size_t) noexcept {
    return value;
}

[[nodiscard]] inline float max(float a, float b) noexcept {
    return a > b ? a : b;
}
[[nodiscard]] inline float min(float a, float b) noexcept {
    return a < b ? a : b;
}
[[nodiscard]] inline float sqrt(float a) noexcept {
    return std::sqrt(a);
}
[[nodiscard]] inline bool greater(float a, float b) noexcept {
    return a > b;
}
[[nodiscard]] inline bool less(float a, float b) noexcept {
    return a < b;
}
[[nodiscard]] inline bool less_equal(float a, float b) noexcept {
    return a <= b;
}
[[nodiscard]] inline bool not_equal(float a, float b) noexcept {
    return a != b;
}
[[nodiscard]] inline bool both(bool a, bool b) noexcept {
    return a && b;
}
[[nodiscard]] inline float select(bool mask, float yes, float no) noexcept {
    return mask ? yes : no;
}
[[nodiscard]] inline bool any(bool mask) noexcept {
    return mask;
}

template <class F> inline constexpr std::size_t width_of = lane_width;
template <> inline constexpr std::size_t width_of<float> = 1;

} // namespace voxel::simd
