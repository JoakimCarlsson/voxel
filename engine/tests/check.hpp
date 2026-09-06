#pragma once

#include <cmath>
#include <cstdio>
#include <voxel/math.hpp>

namespace voxel::test {

inline int& failures() noexcept {
    static int count = 0;
    return count;
}

inline void report(bool passed, const char* expression, const char* file,
                   int line) noexcept {
    if (!passed) {
        ++failures();
        std::fprintf(stderr, "%s:%d: check failed: %s\n", file, line,
                     expression);
    }
}

[[nodiscard]] inline bool approx(float a, float b,
                                 float tolerance = 1e-4F) noexcept {
    return std::fabs(a - b) <= tolerance;
}

[[nodiscard]] inline bool approx(Vec3 a, Vec3 b,
                                 float tolerance = 1e-4F) noexcept {
    return approx(a.x, b.x, tolerance) && approx(a.y, b.y, tolerance) &&
           approx(a.z, b.z, tolerance);
}

[[nodiscard]] inline bool approx(Vec2 a, Vec2 b,
                                 float tolerance = 1e-4F) noexcept {
    return approx(a.x, b.x, tolerance) && approx(a.y, b.y, tolerance);
}

template <class Exception, class Callable> bool throws(Callable&& callable) {
    try {
        callable();
    } catch (const Exception&) {
        return true;
    } catch (...) {
        return false;
    }
    return false;
}

} // namespace voxel::test

#define VOXEL_CHECK(expression)                                                \
    ::voxel::test::report(static_cast<bool>(expression), #expression,          \
                          __FILE__, __LINE__)
