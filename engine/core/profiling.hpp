#pragma once

#if defined(VOXEL_PROFILER_TRACY)

#include <tracy/Tracy.hpp>

#define VOXEL_PROFILE_FRAME_MARK FrameMark
#define VOXEL_PROFILE_ZONE(m_name) ZoneScopedN(m_name)
#define VOXEL_PROFILE_FUNCTION ZoneScoped
#define VOXEL_PROFILE_PLOT(m_name, m_value) TracyPlot(m_name, m_value)
#define VOXEL_PROFILE_THREAD_NAME(m_name) tracy::SetThreadName(m_name)
#define VOXEL_PROFILE_MESSAGE(m_text) TracyMessageL(m_text)
#define VOXEL_PROFILE_AVAILABLE true
#define VOXEL_PROFILE_CONNECTED TracyIsConnected

#else

#define VOXEL_PROFILE_FRAME_MARK
#define VOXEL_PROFILE_ZONE(m_name)
#define VOXEL_PROFILE_FUNCTION
#define VOXEL_PROFILE_PLOT(m_name, m_value)
#define VOXEL_PROFILE_THREAD_NAME(m_name)
#define VOXEL_PROFILE_MESSAGE(m_text)
#define VOXEL_PROFILE_AVAILABLE false
#define VOXEL_PROFILE_CONNECTED false

#endif
