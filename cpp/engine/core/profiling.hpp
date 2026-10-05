#pragma once

#include <voxel/profiler.hpp>

#define VOXEL_PROFILE_CONCAT_INNER(m_a, m_b) m_a##m_b
#define VOXEL_PROFILE_CONCAT(m_a, m_b) VOXEL_PROFILE_CONCAT_INNER(m_a, m_b)
#define VOXEL_PROFILE_UNIQUE(m_prefix) VOXEL_PROFILE_CONCAT(m_prefix, __LINE__)
#define VOXEL_PROFILE_SCOPE(m_name)                                            \
    static const ::voxel::ProfileName VOXEL_PROFILE_UNIQUE(                    \
        voxel_profile_name_){m_name};                                          \
    const ::voxel::ProfileScope VOXEL_PROFILE_UNIQUE(voxel_profile_scope_) {   \
        VOXEL_PROFILE_UNIQUE(voxel_profile_name_)                              \
    }

#if defined(VOXEL_PROFILER_TRACY)

#include <tracy/Tracy.hpp>

#define VOXEL_PROFILE_FRAME_MARK FrameMark
#define VOXEL_PROFILE_ZONE(m_name)                                             \
    ZoneScopedN(m_name);                                                       \
    VOXEL_PROFILE_SCOPE(m_name)
#define VOXEL_PROFILE_FUNCTION                                                 \
    ZoneScoped;                                                                \
    VOXEL_PROFILE_SCOPE(__func__)
#define VOXEL_PROFILE_PLOT(m_name, m_value) TracyPlot(m_name, m_value)
#define VOXEL_PROFILE_THREAD_NAME(m_name) tracy::SetThreadName(m_name)
#define VOXEL_PROFILE_MESSAGE(m_text) TracyMessageL(m_text)
#define VOXEL_PROFILE_AVAILABLE true
#define VOXEL_PROFILE_CONNECTED TracyIsConnected

#else

#define VOXEL_PROFILE_FRAME_MARK
#define VOXEL_PROFILE_ZONE(m_name) VOXEL_PROFILE_SCOPE(m_name)
#define VOXEL_PROFILE_FUNCTION VOXEL_PROFILE_SCOPE(__func__)
#define VOXEL_PROFILE_PLOT(m_name, m_value)
#define VOXEL_PROFILE_THREAD_NAME(m_name)
#define VOXEL_PROFILE_MESSAGE(m_text)
#define VOXEL_PROFILE_AVAILABLE false
#define VOXEL_PROFILE_CONNECTED false

#endif
