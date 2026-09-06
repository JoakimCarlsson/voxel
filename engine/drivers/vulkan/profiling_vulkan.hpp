#pragma once

#if defined(VOXEL_PROFILER_TRACY)

#include <tracy/TracyVulkan.hpp>

#define VOXEL_PROFILE_GPU_CONTEXT(m_physical_device, m_device, m_queue,        \
                                  m_command_buffer)                            \
    TracyVkContext(m_physical_device, m_device, m_queue, m_command_buffer)
#define VOXEL_PROFILE_GPU_CONTEXT_NAME(m_context, m_name, m_size)              \
    TracyVkContextName(m_context, m_name, m_size)
#define VOXEL_PROFILE_GPU_DESTROY(m_context) TracyVkDestroy(m_context)
#define VOXEL_PROFILE_GPU_ZONE(m_context, m_command_buffer, m_name)            \
    TracyVkZone(m_context, m_command_buffer, m_name)
#define VOXEL_PROFILE_GPU_COLLECT(m_context, m_command_buffer)                 \
    TracyVkCollect(m_context, m_command_buffer)

#else

#define VOXEL_PROFILE_GPU_CONTEXT(m_physical_device, m_device, m_queue,        \
                                  m_command_buffer)                            \
    nullptr
#define VOXEL_PROFILE_GPU_CONTEXT_NAME(m_context, m_name, m_size)
#define VOXEL_PROFILE_GPU_DESTROY(m_context)
#define VOXEL_PROFILE_GPU_ZONE(m_context, m_command_buffer, m_name)
#define VOXEL_PROFILE_GPU_COLLECT(m_context, m_command_buffer)

#endif
