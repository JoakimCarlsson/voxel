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

/** Per-lane comparison result for FloatW. */
struct MaskW {
    uint32x4_t v;
};

/** Four floats processed together. */
struct FloatW {
    float32x4_t v;

    /** Creates a vector of zeros. */
    FloatW() noexcept : v(vdupq_n_f32(0.0F)) {}
    /** Creates a vector with every lane set to s. */
    explicit FloatW(float s) noexcept : v(vdupq_n_f32(s)) {}
    /** Wraps a native vector. */
    explicit FloatW(float32x4_t raw) noexcept : v(raw) {}
    /** Creates a vector from four lane values. */
    FloatW(float a, float b, float c, float d) noexcept {
        const float lanes[4] = {a, b, c, d};
        v = vld1q_f32(lanes);
    }
};

/**
 * @brief Reads one lane.
 * @param value Vector.
 * @param index Lane index.
 * @return The lane value.
 */
[[nodiscard]] VOXEL_INLINE float get_lane(const FloatW& value,
                                          std::size_t index) noexcept {
    float lanes[4];
    vst1q_f32(lanes, value.v);
    return lanes[index];
}

/**
 * @brief Writes one lane.
 * @param value Vector to modify.
 * @param index Lane index.
 * @param x New lane value.
 */
VOXEL_INLINE void set_lane(FloatW& value, std::size_t index, float x) noexcept {
    float lanes[4];
    vst1q_f32(lanes, value.v);
    lanes[index] = x;
    value.v = vld1q_f32(lanes);
}

/**
 * @brief Adds two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise sum.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator+(FloatW a, FloatW b) noexcept {
    return FloatW{vaddq_f32(a.v, b.v)};
}
/**
 * @brief Subtracts two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise difference.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a, FloatW b) noexcept {
    return FloatW{vsubq_f32(a.v, b.v)};
}
/**
 * @brief Multiplies two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise product.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, FloatW b) noexcept {
    return FloatW{vmulq_f32(a.v, b.v)};
}
/**
 * @brief Divides two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise quotient.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator/(FloatW a, FloatW b) noexcept {
    return FloatW{vdivq_f32(a.v, b.v)};
}
/**
 * @brief Negates every lane.
 * @param a Vector.
 * @return Negated vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a) noexcept {
    return FloatW{vnegq_f32(a.v)};
}
/**
 * @brief Multiplies every lane by a scalar.
 * @param a Four-lane vector.
 * @param s Scalar factor.
 * @return Scaled vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, float s) noexcept {
    return a * FloatW{s};
}
/**
 * @brief Multiplies every lane by a scalar.
 * @param s Scalar factor.
 * @param a Four-lane vector.
 * @return Scaled vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator*(float s, FloatW a) noexcept {
    return FloatW{s} * a;
}

/**
 * @brief Compares a with b (a > b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW greater(FloatW a, FloatW b) noexcept {
    return MaskW{vcgtq_f32(a.v, b.v)};
}
/**
 * @brief Compares a with b (a < b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW less(FloatW a, FloatW b) noexcept {
    return MaskW{vcltq_f32(a.v, b.v)};
}
/**
 * @brief Compares a with b (a <= b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW less_equal(FloatW a, FloatW b) noexcept {
    return MaskW{vcleq_f32(a.v, b.v)};
}
/**
 * @brief Compares a with b (a != b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW not_equal(FloatW a, FloatW b) noexcept {
    return MaskW{vmvnq_u32(vceqq_f32(a.v, b.v))};
}
/**
 * @brief Combines two masks with logical and.
 * @param a First mask.
 * @param b Second mask.
 * @return Mask set where both are set.
 */
[[nodiscard]] VOXEL_INLINE MaskW both(MaskW a, MaskW b) noexcept {
    return MaskW{vandq_u32(a.v, b.v)};
}
/**
 * @brief Chooses between two values per lane.
 * @param mask Selects yes where set.
 * @param yes Value for set lanes.
 * @param no Value for clear lanes.
 * @return The blended value.
 */
[[nodiscard]] VOXEL_INLINE FloatW select(MaskW mask, FloatW yes,
                                         FloatW no) noexcept {
    return FloatW{vbslq_f32(mask.v, yes.v, no.v)};
}
/**
 * @brief Tests whether any lane of a mask is set.
 * @param mask Mask to test.
 * @return True when at least one lane is set.
 */
[[nodiscard]] VOXEL_INLINE bool any(MaskW mask) noexcept {
    return vmaxvq_u32(mask.v) != 0U;
}

/**
 * @brief Takes the square root of every lane.
 * @param a Operand.
 * @return Lane-wise square root.
 */
[[nodiscard]] VOXEL_INLINE FloatW sqrt(FloatW a) noexcept {
    return FloatW{vsqrtq_f32(a.v)};
}

/**
 * @brief Loads four consecutive floats.
 * @param source Pointer to four readable floats; alignment is not required.
 * @return Vector of the four values.
 */
[[nodiscard]] VOXEL_INLINE FloatW load4(const float* source) noexcept {
    return FloatW{vld1q_f32(source)};
}

/**
 * @brief Stores four lanes as consecutive floats.
 * @param destination Pointer to four writable floats; alignment is not
 * required.
 * @param value Vector to store.
 */
VOXEL_INLINE void store4(float* destination, FloatW value) noexcept {
    vst1q_f32(destination, value.v);
}

#elif defined(VOXEL_SIMD_VECTOR_EXTENSIONS)

/** Native four-float vector. */
using RawFloats = float __attribute__((vector_size(16)));
/** Native four-lane comparison mask. */
using RawMask = int __attribute__((vector_size(16)));

/** Per-lane comparison result for FloatW. */
struct MaskW {
    RawMask v;
};

/** Four floats processed together. */
struct FloatW {
    RawFloats v;

    /** Creates a vector of zeros. */
    FloatW() noexcept : v{0.0F, 0.0F, 0.0F, 0.0F} {}
    /** Creates a vector with every lane set to s. */
    explicit FloatW(float s) noexcept : v{s, s, s, s} {}
    /** Wraps a native vector. */
    explicit FloatW(RawFloats raw) noexcept : v(raw) {}
    /** Creates a vector from four lane values. */
    FloatW(float a, float b, float c, float d) noexcept : v{a, b, c, d} {}
};

/**
 * @brief Reads one lane.
 * @param value Vector.
 * @param index Lane index.
 * @return The lane value.
 */
[[nodiscard]] VOXEL_INLINE float get_lane(const FloatW& value,
                                          std::size_t index) noexcept {
    return value.v[index];
}

/**
 * @brief Writes one lane.
 * @param value Vector to modify.
 * @param index Lane index.
 * @param x New lane value.
 */
VOXEL_INLINE void set_lane(FloatW& value, std::size_t index, float x) noexcept {
    value.v[index] = x;
}

/**
 * @brief Adds two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise sum.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator+(FloatW a, FloatW b) noexcept {
    return FloatW{a.v + b.v};
}
/**
 * @brief Subtracts two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise difference.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a, FloatW b) noexcept {
    return FloatW{a.v - b.v};
}
/**
 * @brief Multiplies two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise product.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, FloatW b) noexcept {
    return FloatW{a.v * b.v};
}
/**
 * @brief Divides two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise quotient.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator/(FloatW a, FloatW b) noexcept {
    return FloatW{a.v / b.v};
}
/**
 * @brief Negates every lane.
 * @param a Vector.
 * @return Negated vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a) noexcept {
    return FloatW{-a.v};
}
/**
 * @brief Multiplies every lane by a scalar.
 * @param a Four-lane vector.
 * @param s Scalar factor.
 * @return Scaled vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, float s) noexcept {
    return a * FloatW{s};
}
/**
 * @brief Multiplies every lane by a scalar.
 * @param s Scalar factor.
 * @param a Four-lane vector.
 * @return Scaled vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator*(float s, FloatW a) noexcept {
    return FloatW{s} * a;
}

/**
 * @brief Compares a with b (a > b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW greater(FloatW a, FloatW b) noexcept {
    return MaskW{a.v > b.v};
}
/**
 * @brief Compares a with b (a < b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW less(FloatW a, FloatW b) noexcept {
    return MaskW{a.v < b.v};
}
/**
 * @brief Compares a with b (a <= b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW less_equal(FloatW a, FloatW b) noexcept {
    return MaskW{a.v <= b.v};
}
/**
 * @brief Compares a with b (a != b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW not_equal(FloatW a, FloatW b) noexcept {
    return MaskW{a.v != b.v};
}
/**
 * @brief Combines two masks with logical and.
 * @param a First mask.
 * @param b Second mask.
 * @return Mask set where both are set.
 */
[[nodiscard]] VOXEL_INLINE MaskW both(MaskW a, MaskW b) noexcept {
    return MaskW{a.v & b.v};
}
/**
 * @brief Chooses between two values per lane.
 * @param mask Selects yes where set.
 * @param yes Value for set lanes.
 * @param no Value for clear lanes.
 * @return The blended value.
 */
[[nodiscard]] VOXEL_INLINE FloatW select(MaskW mask, FloatW yes,
                                         FloatW no) noexcept {
    return FloatW{mask.v ? yes.v : no.v};
}
/**
 * @brief Tests whether any lane of a mask is set.
 * @param mask Mask to test.
 * @return True when at least one lane is set.
 */
[[nodiscard]] VOXEL_INLINE bool any(MaskW mask) noexcept {
    return (mask.v[0] | mask.v[1] | mask.v[2] | mask.v[3]) != 0;
}

/**
 * @brief Takes the square root of every lane.
 * @param a Operand.
 * @return Lane-wise square root.
 */
[[nodiscard]] VOXEL_INLINE FloatW sqrt(FloatW a) noexcept {
    return FloatW{std::sqrt(a.v[0]), std::sqrt(a.v[1]), std::sqrt(a.v[2]),
                  std::sqrt(a.v[3])};
}

/**
 * @brief Loads four consecutive floats.
 * @param source Pointer to four readable floats; alignment is not required.
 * @return Vector of the four values.
 */
[[nodiscard]] VOXEL_INLINE FloatW load4(const float* source) noexcept {
    RawFloats raw;
    __builtin_memcpy(&raw, source, sizeof(raw));
    return FloatW{raw};
}

/**
 * @brief Stores four lanes as consecutive floats.
 * @param destination Pointer to four writable floats; alignment is not
 * required.
 * @param value Vector to store.
 */
VOXEL_INLINE void store4(float* destination, FloatW value) noexcept {
    __builtin_memcpy(destination, &value.v, sizeof(value.v));
}

#else

/** Per-lane comparison result for FloatW. */
struct MaskW {
    bool lanes[4];
};

/** Four floats processed together. */
struct FloatW {
    float lanes[4];

    /** Creates a vector of zeros. */
    FloatW() noexcept : lanes{0.0F, 0.0F, 0.0F, 0.0F} {}
    /** Creates a vector with every lane set to s. */
    explicit FloatW(float s) noexcept : lanes{s, s, s, s} {}
    /** Creates a vector from four lane values. */
    FloatW(float a, float b, float c, float d) noexcept : lanes{a, b, c, d} {}
};

/**
 * @brief Reads one lane.
 * @param value Vector.
 * @param index Lane index.
 * @return The lane value.
 */
[[nodiscard]] VOXEL_INLINE float get_lane(const FloatW& value,
                                          std::size_t index) noexcept {
    return value.lanes[index];
}

/**
 * @brief Writes one lane.
 * @param value Vector to modify.
 * @param index Lane index.
 * @param x New lane value.
 */
VOXEL_INLINE void set_lane(FloatW& value, std::size_t index, float x) noexcept {
    value.lanes[index] = x;
}

/**
 * @brief Applies a binary operation to each lane pair.
 * @param a Left operand.
 * @param b Right operand.
 * @param op Callable taking two floats and returning a float.
 * @return Lane-wise result.
 */
template <class Op>
/**
 * @brief Applies a binary operation to each lane pair.
 * @param a Left operand.
 * @param b Right operand.
 * @param op Callable taking two floats and returning a float.
 * @return Lane-wise result.
 */
[[nodiscard]] VOXEL_INLINE FloatW map2(FloatW a, FloatW b, Op op) noexcept {
    FloatW out;
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = op(a.lanes[i], b.lanes[i]);
    }
    return out;
}

/**
 * @brief Applies a comparison to each lane pair.
 * @param a Left operand.
 * @param b Right operand.
 * @param op Callable taking two floats and returning bool.
 * @return Lane-wise mask.
 */
template <class Op>
/**
 * @brief Applies a comparison to each lane pair.
 * @param a Left operand.
 * @param b Right operand.
 * @param op Callable taking two floats and returning bool.
 * @return Lane-wise mask.
 */
[[nodiscard]] VOXEL_INLINE MaskW compare(FloatW a, FloatW b, Op op) noexcept {
    MaskW out{};
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = op(a.lanes[i], b.lanes[i]);
    }
    return out;
}

/**
 * @brief Adds two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise sum.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator+(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x + y; });
}
/**
 * @brief Subtracts two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise difference.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x - y; });
}
/**
 * @brief Multiplies two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise product.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x * y; });
}
/**
 * @brief Divides two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise quotient.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator/(FloatW a, FloatW b) noexcept {
    return map2(a, b, [](float x, float y) { return x / y; });
}
/**
 * @brief Negates every lane.
 * @param a Vector.
 * @return Negated vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator-(FloatW a) noexcept {
    return map2(a, a, [](float x, float) { return -x; });
}
/**
 * @brief Multiplies every lane by a scalar.
 * @param a Four-lane vector.
 * @param s Scalar factor.
 * @return Scaled vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator*(FloatW a, float s) noexcept {
    return a * FloatW{s};
}
/**
 * @brief Multiplies every lane by a scalar.
 * @param s Scalar factor.
 * @param a Four-lane vector.
 * @return Scaled vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW operator*(float s, FloatW a) noexcept {
    return FloatW{s} * a;
}
/**
 * @brief Compares a with b (a > b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW greater(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x > y; });
}
/**
 * @brief Compares a with b (a < b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW less(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x < y; });
}
/**
 * @brief Compares a with b (a <= b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW less_equal(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x <= y; });
}
/**
 * @brief Compares a with b (a != b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW not_equal(FloatW a, FloatW b) noexcept {
    return compare(a, b, [](float x, float y) { return x != y; });
}
/**
 * @brief Combines two masks with logical and.
 * @param a First mask.
 * @param b Second mask.
 * @return Mask set where both are set.
 */
[[nodiscard]] VOXEL_INLINE MaskW both(MaskW a, MaskW b) noexcept {
    MaskW out{};
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = a.lanes[i] && b.lanes[i];
    }
    return out;
}
/**
 * @brief Chooses between two values per lane.
 * @param mask Selects yes where set.
 * @param yes Value for set lanes.
 * @param no Value for clear lanes.
 * @return The blended value.
 */
[[nodiscard]] VOXEL_INLINE FloatW select(MaskW mask, FloatW yes,
                                         FloatW no) noexcept {
    FloatW out;
    for (std::size_t i = 0; i < 4; ++i) {
        out.lanes[i] = mask.lanes[i] ? yes.lanes[i] : no.lanes[i];
    }
    return out;
}
/**
 * @brief Tests whether any lane of a mask is set.
 * @param mask Mask to test.
 * @return True when at least one lane is set.
 */
[[nodiscard]] VOXEL_INLINE bool any(MaskW mask) noexcept {
    return mask.lanes[0] || mask.lanes[1] || mask.lanes[2] || mask.lanes[3];
}
/**
 * @brief Takes the square root of every lane.
 * @param a Operand.
 * @return Lane-wise square root.
 */
[[nodiscard]] VOXEL_INLINE FloatW sqrt(FloatW a) noexcept {
    return map2(a, a, [](float x, float) { return std::sqrt(x); });
}
/**
 * @brief Loads four consecutive floats.
 * @param source Pointer to four readable floats; alignment is not required.
 * @return Vector of the four values.
 */
[[nodiscard]] VOXEL_INLINE FloatW load4(const float* source) noexcept {
    return FloatW{source[0], source[1], source[2], source[3]};
}
/**
 * @brief Stores four lanes as consecutive floats.
 * @param destination Pointer to four writable floats; alignment is not
 * required.
 * @param value Vector to store.
 */
VOXEL_INLINE void store4(float* destination, FloatW value) noexcept {
    for (std::size_t i = 0; i < 4; ++i) {
        destination[i] = value.lanes[i];
    }
}

#endif

#if defined(VOXEL_SIMD_WIDE8)

/** Native eight-float vector. */
using RawFloats8 = float __attribute__((vector_size(32)));
/** Native eight-lane comparison mask. */
using RawMask8 = int __attribute__((vector_size(32)));

/** Per-lane comparison result for FloatW8. */
struct alignas(32) MaskW8 {
    RawMask8 v;
};

/** Eight floats processed together. */
struct alignas(32) FloatW8 {
    RawFloats8 v;

    /** Creates a vector of zeros. */
    VOXEL_INLINE FloatW8() noexcept : v{} {}
    /** Creates a vector with every lane set to s. */
    VOXEL_INLINE explicit FloatW8(float s) noexcept
        : v{s, s, s, s, s, s, s, s} {}
    /** Wraps a native vector. */
    VOXEL_INLINE explicit FloatW8(const RawFloats8& raw) noexcept : v(raw) {}
    /** Joins two four-lane vectors, lo in lanes 0 to 3 and hi in lanes 4 to 7.
     */
    VOXEL_INLINE FloatW8(FloatW lo, FloatW hi) noexcept
        : v{lo.v[0], lo.v[1], lo.v[2], lo.v[3],
            hi.v[0], hi.v[1], hi.v[2], hi.v[3]} {}
};

/**
 * @brief Reads one lane.
 * @param value Vector.
 * @param index Lane index.
 * @return The lane value.
 */
[[nodiscard]] VOXEL_INLINE float get_lane(const FloatW8& value,
                                          std::size_t index) noexcept {
    return value.v[index];
}

/**
 * @brief Writes one lane.
 * @param value Vector to modify.
 * @param index Lane index.
 * @param x New lane value.
 */
VOXEL_INLINE void set_lane(FloatW8& value, std::size_t index,
                           float x) noexcept {
    value.v[index] = x;
}

/**
 * @brief Adds two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise sum.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 operator+(FloatW8 a, FloatW8 b) noexcept {
    return FloatW8{a.v + b.v};
}
/**
 * @brief Subtracts two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise difference.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 operator-(FloatW8 a, FloatW8 b) noexcept {
    return FloatW8{a.v - b.v};
}
/**
 * @brief Multiplies two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise product.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 operator*(FloatW8 a, FloatW8 b) noexcept {
    return FloatW8{a.v * b.v};
}
/**
 * @brief Divides two vectors lane by lane.
 * @param a Left operand.
 * @param b Right operand.
 * @return Lane-wise quotient.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 operator/(FloatW8 a, FloatW8 b) noexcept {
    return FloatW8{a.v / b.v};
}
/**
 * @brief Negates every lane.
 * @param a Vector.
 * @return Negated vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 operator-(FloatW8 a) noexcept {
    return FloatW8{-a.v};
}
/**
 * @brief Multiplies every lane by a scalar.
 * @param a Eight-lane vector.
 * @param s Scalar factor.
 * @return Scaled vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 operator*(FloatW8 a, float s) noexcept {
    return a * FloatW8{s};
}
/**
 * @brief Multiplies every lane by a scalar.
 * @param s Scalar factor.
 * @param a Eight-lane vector.
 * @return Scaled vector.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 operator*(float s, FloatW8 a) noexcept {
    return FloatW8{s} * a;
}

/**
 * @brief Compares a with b (a > b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW8 greater(FloatW8 a, FloatW8 b) noexcept {
    return MaskW8{a.v > b.v};
}
/**
 * @brief Compares a with b (a < b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW8 less(FloatW8 a, FloatW8 b) noexcept {
    return MaskW8{a.v < b.v};
}
/**
 * @brief Compares a with b (a <= b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW8 less_equal(FloatW8 a, FloatW8 b) noexcept {
    return MaskW8{a.v <= b.v};
}
/**
 * @brief Compares a with b (a != b).
 * @param a Left operand.
 * @param b Right operand.
 * @return Per-lane mask of the comparison.
 */
[[nodiscard]] VOXEL_INLINE MaskW8 not_equal(FloatW8 a, FloatW8 b) noexcept {
    return MaskW8{a.v != b.v};
}
/**
 * @brief Combines two masks with logical and.
 * @param a First mask.
 * @param b Second mask.
 * @return Mask set where both are set.
 */
[[nodiscard]] VOXEL_INLINE MaskW8 both(MaskW8 a, MaskW8 b) noexcept {
    return MaskW8{a.v & b.v};
}
/**
 * @brief Chooses between two values per lane.
 * @param mask Selects yes where set.
 * @param yes Value for set lanes.
 * @param no Value for clear lanes.
 * @return The blended value.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 select(MaskW8 mask, FloatW8 yes,
                                          FloatW8 no) noexcept {
    return FloatW8{mask.v ? yes.v : no.v};
}
/**
 * @brief Tests whether any lane of a mask is set.
 * @param mask Mask to test.
 * @return True when at least one lane is set.
 */
[[nodiscard]] VOXEL_INLINE bool any(MaskW8 mask) noexcept {
    return (mask.v[0] | mask.v[1] | mask.v[2] | mask.v[3] | mask.v[4] |
            mask.v[5] | mask.v[6] | mask.v[7]) != 0;
}
/**
 * @brief Takes the square root of every lane.
 * @param a Operand.
 * @return Lane-wise square root.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 sqrt(FloatW8 a) noexcept {
    FloatW8 out;
    for (std::size_t i = 0; i < 8; ++i) {
        out.v[i] = std::sqrt(a.v[i]);
    }
    return out;
}
/**
 * @brief Takes the larger value per lane.
 * @param a First operand.
 * @param b Second operand.
 * @return a where a > b, otherwise b.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 max(FloatW8 a, FloatW8 b) noexcept {
    return select(greater(a, b), a, b);
}
/**
 * @brief Takes the smaller value per lane.
 * @param a First operand.
 * @param b Second operand.
 * @return a where a < b, otherwise b.
 */
[[nodiscard]] VOXEL_INLINE FloatW8 min(FloatW8 a, FloatW8 b) noexcept {
    return select(less(a, b), a, b);
}

#endif

/**
 * @brief Takes the larger value per lane.
 * @param a First operand.
 * @param b Second operand.
 * @return a where a > b, otherwise b.
 */
[[nodiscard]] VOXEL_INLINE FloatW max(FloatW a, FloatW b) noexcept {
    return select(greater(a, b), a, b);
}
/**
 * @brief Takes the smaller value per lane.
 * @param a First operand.
 * @param b Second operand.
 * @return a where a < b, otherwise b.
 */
[[nodiscard]] VOXEL_INLINE FloatW min(FloatW a, FloatW b) noexcept {
    return select(less(a, b), a, b);
}

/**
 * @brief Transposes a 4x4 block of floats held as four row vectors.
 * @param r0 First row, replaced by the first column.
 * @param r1 Second row, replaced by the second column.
 * @param r2 Third row, replaced by the third column.
 * @param r3 Fourth row, replaced by the fourth column.
 */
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

/**
 * @brief Writes the value, ignoring the lane index.
 * @param value Scalar to overwrite.
 * @param index Ignored.
 * @param x New value.
 */
VOXEL_INLINE void set_lane(float& value, std::size_t, float x) noexcept {
    value = x;
}
/**
 * @brief Reads the value, ignoring the lane index.
 * @param value Scalar.
 * @param index Ignored.
 * @return The value.
 */
[[nodiscard]] VOXEL_INLINE float get_lane(const float& value,
                                          std::size_t) noexcept {
    return value;
}

/**
 * @brief Takes the larger value per lane.
 * @param a First operand.
 * @param b Second operand.
 * @return a where a > b, otherwise b.
 */
[[nodiscard]] VOXEL_INLINE float max(float a, float b) noexcept {
    return a > b ? a : b;
}
/**
 * @brief Takes the smaller value per lane.
 * @param a First operand.
 * @param b Second operand.
 * @return a where a < b, otherwise b.
 */
[[nodiscard]] VOXEL_INLINE float min(float a, float b) noexcept {
    return a < b ? a : b;
}
/**
 * @brief Takes the square root of every lane.
 * @param a Operand.
 * @return Lane-wise square root.
 */
[[nodiscard]] VOXEL_INLINE float sqrt(float a) noexcept {
    return std::sqrt(a);
}
/**
 * @brief Compares a with b (a > b).
 * @param a Left operand.
 * @param b Right operand.
 * @return The comparison result.
 */
[[nodiscard]] VOXEL_INLINE bool greater(float a, float b) noexcept {
    return a > b;
}
/**
 * @brief Compares a with b (a < b).
 * @param a Left operand.
 * @param b Right operand.
 * @return The comparison result.
 */
[[nodiscard]] VOXEL_INLINE bool less(float a, float b) noexcept {
    return a < b;
}
/**
 * @brief Compares a with b (a <= b).
 * @param a Left operand.
 * @param b Right operand.
 * @return The comparison result.
 */
[[nodiscard]] VOXEL_INLINE bool less_equal(float a, float b) noexcept {
    return a <= b;
}
/**
 * @brief Compares a with b (a != b).
 * @param a Left operand.
 * @param b Right operand.
 * @return The comparison result.
 */
[[nodiscard]] VOXEL_INLINE bool not_equal(float a, float b) noexcept {
    return a != b;
}
/**
 * @brief Combines two masks with logical and.
 * @param a First mask.
 * @param b Second mask.
 * @return Mask set where both are set.
 */
[[nodiscard]] VOXEL_INLINE bool both(bool a, bool b) noexcept {
    return a && b;
}
/**
 * @brief Chooses between two values per lane.
 * @param mask Selects yes where set.
 * @param yes Value for set lanes.
 * @param no Value for clear lanes.
 * @return The blended value.
 */
[[nodiscard]] VOXEL_INLINE float select(bool mask, float yes,
                                        float no) noexcept {
    return mask ? yes : no;
}
/**
 * @brief Tests whether any lane of a mask is set.
 * @param mask Mask to test.
 * @return True when at least one lane is set.
 */
[[nodiscard]] VOXEL_INLINE bool any(bool mask) noexcept {
    return mask;
}

/** Number of lanes in a value type F. */
template <class F> inline constexpr std::size_t width_of = lane_width;
template <> inline constexpr std::size_t width_of<float> = 1;
#if defined(VOXEL_SIMD_WIDE8)
template <> inline constexpr std::size_t width_of<FloatW8> = 8;
#endif

} // namespace voxel::simd
