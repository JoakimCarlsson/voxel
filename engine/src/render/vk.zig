//! The subset of Vulkan this engine calls, declared by hand and loaded at run
//! time.
//!
//! No Vulkan SDK, no generated bindings and no link-time dependency on
//! `vulkan-1`: `Lib.open` loads the loader shared library, and the three
//! dispatch tables below (`Lib`, `Instance`, `Device`) are filled from
//! `vkGetInstanceProcAddr` and `vkGetDeviceProcAddr`. A missing entry point is
//! an error at startup rather than a link failure at build time, so the engine
//! still builds on a machine with no Vulkan at all.
//!
//! Only what `Gpu` uses is declared. A struct here has exactly the fields the
//! specification gives it, in order, because Vulkan reads them by offset:
//! omitting a trailing field is not a shortcut, it is a wrong struct.
//!
//! # Conventions
//!
//! Dispatchable handles are opaque pointers, non-dispatchable handles are
//! `u64` with `null_handle` as the null value, matching the C API on 64-bit
//! targets.
//!
//! Every entry point returning `Result` is wrapped by `check`, which turns a
//! non-`success` code into `error.VulkanCall`. Codes that callers must branch on
//! -- `out_of_date_khr`, `suboptimal_khr`, `not_ready` -- are returned raw and
//! handled at the call site instead.
//!
//! Thread safety: none. The dispatch tables are immutable once loaded, but the
//! objects they act on are not synchronised here.
const std = @import("std");
const builtin = @import("builtin");

// -- handles -----------------------------------------------------------------

pub const Instance = opaque {};
pub const PhysicalDevice = opaque {};
pub const Device = opaque {};
pub const Queue = opaque {};
pub const CommandBuffer = opaque {};

pub const null_handle: u64 = 0;

pub const SurfaceKHR = u64;
pub const SwapchainKHR = u64;
pub const Image = u64;
pub const ImageView = u64;
pub const Buffer = u64;
pub const DeviceMemory = u64;
pub const Semaphore = u64;
pub const Fence = u64;
pub const CommandPool = u64;
pub const DescriptorPool = u64;
pub const DescriptorSet = u64;
pub const DescriptorSetLayout = u64;
pub const PipelineLayout = u64;
pub const Pipeline = u64;
pub const ShaderModule = u64;
pub const QueryPool = u64;

pub const DeviceSize = u64;
pub const Flags = u32;
pub const Bool32 = u32;

// -- results -----------------------------------------------------------------

pub const Result = enum(i32) {
    success = 0,
    not_ready = 1,
    timeout = 2,
    event_set = 3,
    event_reset = 4,
    incomplete = 5,
    error_out_of_host_memory = -1,
    error_out_of_device_memory = -2,
    error_initialization_failed = -3,
    error_device_lost = -4,
    error_memory_map_failed = -5,
    error_layer_not_present = -6,
    error_extension_not_present = -7,
    error_feature_not_present = -8,
    error_incompatible_driver = -9,
    error_too_many_objects = -10,
    error_format_not_supported = -11,
    error_fragmented_pool = -12,
    error_unknown = -13,
    error_out_of_pool_memory = -1000069000,
    error_surface_lost_khr = -1000000000,
    error_native_window_in_use_khr = -1000000001,
    suboptimal_khr = 1000001003,
    error_out_of_date_khr = -1000001004,
    _,
};

/// Every way bringing up or driving the renderer can fail.
///
/// `error.VulkanCall` carries no detail by itself; `lastFailure` names the call
/// and result behind the most recent one.
pub const Error = error{
    VulkanLoaderMissing,
    VulkanEntryPointMissing,
    VulkanCall,
    NoSuitableDevice,
    NoPresentableFormat,
    SwapchainUnsupportedUsage,
    OutOfMemory,
};

/// The Vulkan call that failed, for the error message. Set by `check`, read by
/// `lastFailure`; there is one Vulkan context per process.
var last_result: Result = .success;
var last_call: []const u8 = "";

/// Turn a non-success result into an error, remembering what failed.
///
/// Codes a caller is expected to branch on are not routed through here; see the
/// module header.
pub fn check(call: []const u8, r: Result) error{VulkanCall}!void {
    if (r == .success) return;
    last_result = r;
    last_call = call;
    return error.VulkanCall;
}

/// The call and result behind the most recent `error.VulkanCall`.
pub fn lastFailure() struct { call: []const u8, result: Result } {
    return .{ .call = last_call, .result = last_result };
}

// -- enums and bit flags -----------------------------------------------------

pub const StructureType = enum(u32) {
    application_info = 0,
    instance_create_info = 1,
    device_queue_create_info = 2,
    device_create_info = 3,
    submit_info = 4,
    memory_allocate_info = 5,
    buffer_create_info = 12,
    image_create_info = 14,
    image_view_create_info = 15,
    shader_module_create_info = 16,
    pipeline_shader_stage_create_info = 18,
    compute_pipeline_create_info = 29,
    pipeline_layout_create_info = 30,
    descriptor_set_layout_create_info = 32,
    descriptor_pool_create_info = 33,
    descriptor_set_allocate_info = 34,
    write_descriptor_set = 35,
    command_pool_create_info = 39,
    command_buffer_allocate_info = 40,
    command_buffer_begin_info = 42,
    buffer_memory_barrier = 44,
    image_memory_barrier = 45,
    memory_barrier = 46,
    fence_create_info = 8,
    semaphore_create_info = 9,
    query_pool_create_info = 11,
    swapchain_create_info_khr = 1000001000,
    present_info_khr = 1000001001,
    win32_surface_create_info_khr = 1000009000,
    _,
};

pub const Format = enum(u32) {
    undefined = 0,
    r8g8b8a8_unorm = 37,
    r8g8b8a8_srgb = 43,
    b8g8r8a8_unorm = 44,
    b8g8r8a8_srgb = 50,
    a2b10g10r10_unorm_pack32 = 64,
    _,
};

pub const ColorSpaceKHR = enum(u32) {
    srgb_nonlinear_khr = 0,
    _,
};

pub const PresentModeKHR = enum(u32) {
    immediate_khr = 0,
    mailbox_khr = 1,
    fifo_khr = 2,
    fifo_relaxed_khr = 3,
    _,
};

pub const ImageLayout = enum(u32) {
    undefined = 0,
    general = 1,
    transfer_src_optimal = 6,
    transfer_dst_optimal = 7,
    present_src_khr = 1000001002,
    _,
};

pub const ImageType = enum(u32) { @"1d" = 0, @"2d" = 1, @"3d" = 2, _ };
pub const ImageViewType = enum(u32) { @"1d" = 0, @"2d" = 1, @"3d" = 2, _ };
pub const ImageTiling = enum(u32) { optimal = 0, linear = 1, _ };
pub const SharingMode = enum(u32) { exclusive = 0, concurrent = 1, _ };
pub const CommandBufferLevel = enum(u32) { primary = 0, secondary = 1, _ };
pub const PipelineBindPoint = enum(u32) { graphics = 0, compute = 1, _ };
pub const QueryType = enum(u32) { occlusion = 0, pipeline_statistics = 1, timestamp = 2, _ };
pub const DescriptorType = enum(u32) {
    storage_image = 3,
    storage_buffer = 7,
    _,
};
pub const PhysicalDeviceType = enum(u32) {
    other = 0,
    integrated_gpu = 1,
    discrete_gpu = 2,
    virtual_gpu = 3,
    cpu = 4,
    _,
};

pub const queue_family_ignored: u32 = 0xFFFF_FFFF;
pub const whole_size: DeviceSize = 0xFFFF_FFFF_FFFF_FFFF;

pub const QueueFlags = struct {
    pub const graphics: Flags = 0x1;
    pub const compute: Flags = 0x2;
    pub const transfer: Flags = 0x4;
};

pub const MemoryPropertyFlags = struct {
    pub const device_local: Flags = 0x1;
    pub const host_visible: Flags = 0x2;
    pub const host_coherent: Flags = 0x4;
    pub const host_cached: Flags = 0x8;
};

pub const BufferUsageFlags = struct {
    pub const transfer_src: Flags = 0x1;
    pub const transfer_dst: Flags = 0x2;
    pub const storage_buffer: Flags = 0x20;
};

pub const ImageUsageFlags = struct {
    pub const transfer_src: Flags = 0x1;
    pub const transfer_dst: Flags = 0x2;
    pub const storage: Flags = 0x8;
};

pub const ImageAspectFlags = struct {
    pub const color: Flags = 0x1;
};

pub const PipelineStageFlags = struct {
    pub const top_of_pipe: Flags = 0x1;
    pub const transfer: Flags = 0x1000;
    pub const compute_shader: Flags = 0x800;
    pub const bottom_of_pipe: Flags = 0x2000;
    pub const host: Flags = 0x4000;
    pub const all_commands: Flags = 0x10000;
};

pub const AccessFlags = struct {
    pub const shader_read: Flags = 0x20;
    pub const shader_write: Flags = 0x40;
    pub const transfer_read: Flags = 0x800;
    pub const transfer_write: Flags = 0x1000;
};

pub const ShaderStageFlags = struct {
    pub const compute: Flags = 0x20;
};

pub const CommandBufferUsageFlags = struct {
    pub const one_time_submit: Flags = 0x1;
};

pub const CommandPoolCreateFlags = struct {
    pub const reset_command_buffer: Flags = 0x2;
};

pub const FenceCreateFlags = struct {
    pub const signaled: Flags = 0x1;
};

pub const QueryResultFlags = struct {
    pub const @"64": Flags = 0x1;
};

pub const CompositeAlphaFlagsKHR = struct {
    pub const opaque_khr: Flags = 0x1;
    pub const inherit_khr: Flags = 0x8;
};

pub const SurfaceTransformFlagsKHR = struct {
    pub const identity_khr: Flags = 0x1;
};

// -- structs -----------------------------------------------------------------

pub const Extent2D = extern struct { width: u32, height: u32 };
pub const Extent3D = extern struct { width: u32, height: u32, depth: u32 };
pub const Offset2D = extern struct { x: i32, y: i32 };
pub const Offset3D = extern struct { x: i32, y: i32, z: i32 };
pub const Rect2D = extern struct { offset: Offset2D, extent: Extent2D };

pub const ApplicationInfo = extern struct {
    s_type: StructureType = .application_info,
    p_next: ?*const anyopaque = null,
    p_application_name: ?[*:0]const u8 = null,
    application_version: u32 = 0,
    p_engine_name: ?[*:0]const u8 = null,
    engine_version: u32 = 0,
    api_version: u32 = 0,
};

pub const InstanceCreateInfo = extern struct {
    s_type: StructureType = .instance_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    p_application_info: ?*const ApplicationInfo = null,
    enabled_layer_count: u32 = 0,
    pp_enabled_layer_names: ?[*]const [*:0]const u8 = null,
    enabled_extension_count: u32 = 0,
    pp_enabled_extension_names: ?[*]const [*:0]const u8 = null,
};

pub const DeviceQueueCreateInfo = extern struct {
    s_type: StructureType = .device_queue_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    queue_family_index: u32,
    queue_count: u32,
    p_queue_priorities: [*]const f32,
};

/// `VkPhysicalDeviceFeatures`: 55 `VkBool32` fields.
///
/// Spelled as an array rather than 55 names because the engine enables none of
/// them; only its size and position in `DeviceCreateInfo` matter.
pub const PhysicalDeviceFeatures = extern struct {
    values: [55]Bool32 = @splat(0),
};

pub const DeviceCreateInfo = extern struct {
    s_type: StructureType = .device_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    queue_create_info_count: u32,
    p_queue_create_infos: [*]const DeviceQueueCreateInfo,
    enabled_layer_count: u32 = 0,
    pp_enabled_layer_names: ?[*]const [*:0]const u8 = null,
    enabled_extension_count: u32 = 0,
    pp_enabled_extension_names: ?[*]const [*:0]const u8 = null,
    p_enabled_features: ?*const PhysicalDeviceFeatures = null,
};

pub const QueueFamilyProperties = extern struct {
    queue_flags: Flags,
    queue_count: u32,
    timestamp_valid_bits: u32,
    min_image_transfer_granularity: Extent3D,
};

/// `VkPhysicalDeviceLimits`, in full.
///
/// Written out field by field rather than abbreviated to the few the engine
/// reads: the eight `VkDeviceSize` members are 8-byte aligned, so the padding
/// they introduce cannot be reproduced by counting `u32`s, and a wrong offset
/// here reads a neighbouring limit as if it were this one.
pub const PhysicalDeviceLimits = extern struct {
    max_image_dimension_1d: u32,
    max_image_dimension_2d: u32,
    max_image_dimension_3d: u32,
    max_image_dimension_cube: u32,
    max_image_array_layers: u32,
    max_texel_buffer_elements: u32,
    max_uniform_buffer_range: u32,
    max_storage_buffer_range: u32,
    max_push_constants_size: u32,
    max_memory_allocation_count: u32,
    max_sampler_allocation_count: u32,
    buffer_image_granularity: DeviceSize,
    sparse_address_space_size: DeviceSize,
    max_bound_descriptor_sets: u32,
    max_per_stage_descriptor_samplers: u32,
    max_per_stage_descriptor_uniform_buffers: u32,
    max_per_stage_descriptor_storage_buffers: u32,
    max_per_stage_descriptor_sampled_images: u32,
    max_per_stage_descriptor_storage_images: u32,
    max_per_stage_descriptor_input_attachments: u32,
    max_per_stage_resources: u32,
    max_descriptor_set_samplers: u32,
    max_descriptor_set_uniform_buffers: u32,
    max_descriptor_set_uniform_buffers_dynamic: u32,
    max_descriptor_set_storage_buffers: u32,
    max_descriptor_set_storage_buffers_dynamic: u32,
    max_descriptor_set_sampled_images: u32,
    max_descriptor_set_storage_images: u32,
    max_descriptor_set_input_attachments: u32,
    max_vertex_input_attributes: u32,
    max_vertex_input_bindings: u32,
    max_vertex_input_attribute_offset: u32,
    max_vertex_input_binding_stride: u32,
    max_vertex_output_components: u32,
    max_tessellation_generation_level: u32,
    max_tessellation_patch_size: u32,
    max_tessellation_control_per_vertex_input_components: u32,
    max_tessellation_control_per_vertex_output_components: u32,
    max_tessellation_control_per_patch_output_components: u32,
    max_tessellation_control_total_output_components: u32,
    max_tessellation_evaluation_input_components: u32,
    max_tessellation_evaluation_output_components: u32,
    max_geometry_shader_invocations: u32,
    max_geometry_input_components: u32,
    max_geometry_output_components: u32,
    max_geometry_output_vertices: u32,
    max_geometry_total_output_components: u32,
    max_fragment_input_components: u32,
    max_fragment_output_attachments: u32,
    max_fragment_dual_src_attachments: u32,
    max_fragment_combined_output_resources: u32,
    max_compute_shared_memory_size: u32,
    max_compute_work_group_count: [3]u32,
    max_compute_work_group_invocations: u32,
    max_compute_work_group_size: [3]u32,
    sub_pixel_precision_bits: u32,
    sub_texel_precision_bits: u32,
    mipmap_precision_bits: u32,
    max_draw_indexed_index_value: u32,
    max_draw_indirect_count: u32,
    max_sampler_lod_bias: f32,
    max_sampler_anisotropy: f32,
    max_viewports: u32,
    max_viewport_dimensions: [2]u32,
    viewport_bounds_range: [2]f32,
    viewport_sub_pixel_bits: u32,
    min_memory_map_alignment: usize,
    min_texel_buffer_offset_alignment: DeviceSize,
    min_uniform_buffer_offset_alignment: DeviceSize,
    min_storage_buffer_offset_alignment: DeviceSize,
    min_texel_offset: i32,
    max_texel_offset: u32,
    min_texel_gather_offset: i32,
    max_texel_gather_offset: u32,
    min_interpolation_offset: f32,
    max_interpolation_offset: f32,
    sub_pixel_interpolation_offset_bits: u32,
    max_framebuffer_width: u32,
    max_framebuffer_height: u32,
    max_framebuffer_layers: u32,
    framebuffer_color_sample_counts: Flags,
    framebuffer_depth_sample_counts: Flags,
    framebuffer_stencil_sample_counts: Flags,
    framebuffer_no_attachments_sample_counts: Flags,
    max_color_attachments: u32,
    sampled_image_color_sample_counts: Flags,
    sampled_image_integer_sample_counts: Flags,
    sampled_image_depth_sample_counts: Flags,
    sampled_image_stencil_sample_counts: Flags,
    storage_image_sample_counts: Flags,
    max_sample_mask_words: u32,
    timestamp_compute_and_graphics: Bool32,
    /// Nanoseconds a timestamp query tick represents. Zero means the queue
    /// cannot time anything.
    timestamp_period: f32,
    max_clip_distances: u32,
    max_cull_distances: u32,
    max_combined_clip_and_cull_distances: u32,
    discrete_queue_priorities: u32,
    point_size_range: [2]f32,
    line_width_range: [2]f32,
    point_size_granularity: f32,
    line_width_granularity: f32,
    strict_lines: Bool32,
    standard_sample_locations: Bool32,
    optimal_buffer_copy_offset_alignment: DeviceSize,
    optimal_buffer_copy_row_pitch_alignment: DeviceSize,
    non_coherent_atom_size: DeviceSize,
};

pub const PhysicalDeviceSparseProperties = extern struct {
    residency_standard_2d_block_shape: Bool32,
    residency_standard_2d_multisample_block_shape: Bool32,
    residency_standard_3d_block_shape: Bool32,
    residency_aligned_mip_size: Bool32,
    residency_non_resident_strict: Bool32,
};

pub const max_physical_device_name_size = 256;
pub const uuid_size = 16;

pub const PhysicalDeviceProperties = extern struct {
    api_version: u32,
    driver_version: u32,
    vendor_id: u32,
    device_id: u32,
    device_type: PhysicalDeviceType,
    device_name: [max_physical_device_name_size]u8,
    pipeline_cache_uuid: [uuid_size]u8,
    limits: PhysicalDeviceLimits,
    sparse_properties: PhysicalDeviceSparseProperties,
};

pub const MemoryType = extern struct {
    property_flags: Flags,
    heap_index: u32,
};

pub const MemoryHeap = extern struct {
    size: DeviceSize,
    flags: Flags,
};

pub const max_memory_types = 32;
pub const max_memory_heaps = 16;

pub const PhysicalDeviceMemoryProperties = extern struct {
    memory_type_count: u32,
    memory_types: [max_memory_types]MemoryType,
    memory_heap_count: u32,
    memory_heaps: [max_memory_heaps]MemoryHeap,
};

pub const MemoryRequirements = extern struct {
    size: DeviceSize,
    alignment: DeviceSize,
    memory_type_bits: u32,
};

pub const MemoryAllocateInfo = extern struct {
    s_type: StructureType = .memory_allocate_info,
    p_next: ?*const anyopaque = null,
    allocation_size: DeviceSize,
    memory_type_index: u32,
};

pub const BufferCreateInfo = extern struct {
    s_type: StructureType = .buffer_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    size: DeviceSize,
    usage: Flags,
    sharing_mode: SharingMode = .exclusive,
    queue_family_index_count: u32 = 0,
    p_queue_family_indices: ?[*]const u32 = null,
};

pub const ImageCreateInfo = extern struct {
    s_type: StructureType = .image_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    image_type: ImageType = .@"2d",
    format: Format,
    extent: Extent3D,
    mip_levels: u32 = 1,
    array_layers: u32 = 1,
    samples: Flags = 0x1,
    tiling: ImageTiling = .optimal,
    usage: Flags,
    sharing_mode: SharingMode = .exclusive,
    queue_family_index_count: u32 = 0,
    p_queue_family_indices: ?[*]const u32 = null,
    initial_layout: ImageLayout = .undefined,
};

pub const ComponentMapping = extern struct {
    r: u32 = 0,
    g: u32 = 0,
    b: u32 = 0,
    a: u32 = 0,
};

pub const ImageSubresourceRange = extern struct {
    aspect_mask: Flags,
    base_mip_level: u32 = 0,
    level_count: u32 = 1,
    base_array_layer: u32 = 0,
    layer_count: u32 = 1,
};

pub const ImageSubresourceLayers = extern struct {
    aspect_mask: Flags,
    mip_level: u32 = 0,
    base_array_layer: u32 = 0,
    layer_count: u32 = 1,
};

pub const ImageViewCreateInfo = extern struct {
    s_type: StructureType = .image_view_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    image: Image,
    view_type: ImageViewType = .@"2d",
    format: Format,
    components: ComponentMapping = .{},
    subresource_range: ImageSubresourceRange,
};

pub const ImageMemoryBarrier = extern struct {
    s_type: StructureType = .image_memory_barrier,
    p_next: ?*const anyopaque = null,
    src_access_mask: Flags,
    dst_access_mask: Flags,
    old_layout: ImageLayout,
    new_layout: ImageLayout,
    src_queue_family_index: u32 = queue_family_ignored,
    dst_queue_family_index: u32 = queue_family_ignored,
    image: Image,
    subresource_range: ImageSubresourceRange,
};

pub const BufferMemoryBarrier = extern struct {
    s_type: StructureType = .buffer_memory_barrier,
    p_next: ?*const anyopaque = null,
    src_access_mask: Flags,
    dst_access_mask: Flags,
    src_queue_family_index: u32 = queue_family_ignored,
    dst_queue_family_index: u32 = queue_family_ignored,
    buffer: Buffer,
    offset: DeviceSize = 0,
    size: DeviceSize = whole_size,
};

pub const MemoryBarrier = extern struct {
    s_type: StructureType = .memory_barrier,
    p_next: ?*const anyopaque = null,
    src_access_mask: Flags,
    dst_access_mask: Flags,
};

pub const Filter = enum(u32) { nearest = 0, linear = 1, _ };

pub const FormatFeatureFlags = struct {
    pub const storage_image: Flags = 0x2;
    pub const blit_src: Flags = 0x400;
    pub const blit_dst: Flags = 0x800;
};

pub const FormatProperties = extern struct {
    linear_tiling_features: Flags,
    optimal_tiling_features: Flags,
    buffer_features: Flags,
};

pub const ImageBlit = extern struct {
    src_subresource: ImageSubresourceLayers,
    /// Opposite corners of the source region.
    src_offsets: [2]Offset3D,
    dst_subresource: ImageSubresourceLayers,
    dst_offsets: [2]Offset3D,
};

pub const BufferCopy = extern struct {
    src_offset: DeviceSize,
    dst_offset: DeviceSize,
    size: DeviceSize,
};

pub const BufferImageCopy = extern struct {
    buffer_offset: DeviceSize = 0,
    buffer_row_length: u32 = 0,
    buffer_image_height: u32 = 0,
    image_subresource: ImageSubresourceLayers,
    image_offset: Offset3D = .{ .x = 0, .y = 0, .z = 0 },
    image_extent: Extent3D,
};

pub const CommandPoolCreateInfo = extern struct {
    s_type: StructureType = .command_pool_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    queue_family_index: u32,
};

pub const CommandBufferAllocateInfo = extern struct {
    s_type: StructureType = .command_buffer_allocate_info,
    p_next: ?*const anyopaque = null,
    command_pool: CommandPool,
    level: CommandBufferLevel = .primary,
    command_buffer_count: u32,
};

pub const CommandBufferBeginInfo = extern struct {
    s_type: StructureType = .command_buffer_begin_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    p_inheritance_info: ?*const anyopaque = null,
};

pub const SubmitInfo = extern struct {
    s_type: StructureType = .submit_info,
    p_next: ?*const anyopaque = null,
    wait_semaphore_count: u32 = 0,
    p_wait_semaphores: ?[*]const Semaphore = null,
    p_wait_dst_stage_mask: ?[*]const Flags = null,
    command_buffer_count: u32 = 0,
    p_command_buffers: ?[*]const *CommandBuffer = null,
    signal_semaphore_count: u32 = 0,
    p_signal_semaphores: ?[*]const Semaphore = null,
};

pub const FenceCreateInfo = extern struct {
    s_type: StructureType = .fence_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
};

pub const SemaphoreCreateInfo = extern struct {
    s_type: StructureType = .semaphore_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
};

pub const QueryPoolCreateInfo = extern struct {
    s_type: StructureType = .query_pool_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    query_type: QueryType,
    query_count: u32,
    pipeline_statistics: Flags = 0,
};

pub const ShaderModuleCreateInfo = extern struct {
    s_type: StructureType = .shader_module_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    code_size: usize,
    p_code: [*]const u32,
};

pub const SpecializationMapEntry = extern struct {
    constant_id: u32,
    offset: u32,
    size: usize,
};

pub const SpecializationInfo = extern struct {
    map_entry_count: u32,
    p_map_entries: [*]const SpecializationMapEntry,
    data_size: usize,
    p_data: *const anyopaque,
};

pub const PipelineShaderStageCreateInfo = extern struct {
    s_type: StructureType = .pipeline_shader_stage_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    stage: Flags,
    module: ShaderModule,
    p_name: [*:0]const u8,
    p_specialization_info: ?*const SpecializationInfo = null,
};

pub const PushConstantRange = extern struct {
    stage_flags: Flags,
    offset: u32,
    size: u32,
};

pub const PipelineLayoutCreateInfo = extern struct {
    s_type: StructureType = .pipeline_layout_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    set_layout_count: u32 = 0,
    p_set_layouts: ?[*]const DescriptorSetLayout = null,
    push_constant_range_count: u32 = 0,
    p_push_constant_ranges: ?[*]const PushConstantRange = null,
};

pub const ComputePipelineCreateInfo = extern struct {
    s_type: StructureType = .compute_pipeline_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    stage: PipelineShaderStageCreateInfo,
    layout: PipelineLayout,
    base_pipeline_handle: Pipeline = null_handle,
    base_pipeline_index: i32 = 0,
};

pub const DescriptorSetLayoutBinding = extern struct {
    binding: u32,
    descriptor_type: DescriptorType,
    descriptor_count: u32 = 1,
    stage_flags: Flags,
    p_immutable_samplers: ?*const anyopaque = null,
};

pub const DescriptorSetLayoutCreateInfo = extern struct {
    s_type: StructureType = .descriptor_set_layout_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    binding_count: u32,
    p_bindings: [*]const DescriptorSetLayoutBinding,
};

pub const DescriptorPoolSize = extern struct {
    type: DescriptorType,
    descriptor_count: u32,
};

pub const DescriptorPoolCreateInfo = extern struct {
    s_type: StructureType = .descriptor_pool_create_info,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    max_sets: u32,
    pool_size_count: u32,
    p_pool_sizes: [*]const DescriptorPoolSize,
};

pub const DescriptorSetAllocateInfo = extern struct {
    s_type: StructureType = .descriptor_set_allocate_info,
    p_next: ?*const anyopaque = null,
    descriptor_pool: DescriptorPool,
    descriptor_set_count: u32,
    p_set_layouts: [*]const DescriptorSetLayout,
};

pub const DescriptorImageInfo = extern struct {
    sampler: u64 = null_handle,
    image_view: ImageView,
    image_layout: ImageLayout,
};

pub const DescriptorBufferInfo = extern struct {
    buffer: Buffer,
    offset: DeviceSize = 0,
    range: DeviceSize = whole_size,
};

pub const WriteDescriptorSet = extern struct {
    s_type: StructureType = .write_descriptor_set,
    p_next: ?*const anyopaque = null,
    dst_set: DescriptorSet,
    dst_binding: u32,
    dst_array_element: u32 = 0,
    descriptor_count: u32 = 1,
    descriptor_type: DescriptorType,
    p_image_info: ?[*]const DescriptorImageInfo = null,
    p_buffer_info: ?[*]const DescriptorBufferInfo = null,
    p_texel_buffer_view: ?[*]const u64 = null,
};

// -- surface and swapchain ---------------------------------------------------

pub const Win32SurfaceCreateInfoKHR = extern struct {
    s_type: StructureType = .win32_surface_create_info_khr,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    hinstance: ?*anyopaque,
    hwnd: ?*anyopaque,
};

pub const SurfaceCapabilitiesKHR = extern struct {
    min_image_count: u32,
    max_image_count: u32,
    current_extent: Extent2D,
    min_image_extent: Extent2D,
    max_image_extent: Extent2D,
    max_image_array_layers: u32,
    supported_transforms: Flags,
    current_transform: Flags,
    supported_composite_alpha: Flags,
    supported_usage_flags: Flags,
};

pub const SurfaceFormatKHR = extern struct {
    format: Format,
    color_space: ColorSpaceKHR,
};

pub const SwapchainCreateInfoKHR = extern struct {
    s_type: StructureType = .swapchain_create_info_khr,
    p_next: ?*const anyopaque = null,
    flags: Flags = 0,
    surface: SurfaceKHR,
    min_image_count: u32,
    image_format: Format,
    image_color_space: ColorSpaceKHR,
    image_extent: Extent2D,
    image_array_layers: u32 = 1,
    image_usage: Flags,
    image_sharing_mode: SharingMode = .exclusive,
    queue_family_index_count: u32 = 0,
    p_queue_family_indices: ?[*]const u32 = null,
    pre_transform: Flags,
    composite_alpha: Flags,
    present_mode: PresentModeKHR,
    clipped: Bool32 = 1,
    old_swapchain: SwapchainKHR = null_handle,
};

pub const PresentInfoKHR = extern struct {
    s_type: StructureType = .present_info_khr,
    p_next: ?*const anyopaque = null,
    wait_semaphore_count: u32 = 0,
    p_wait_semaphores: ?[*]const Semaphore = null,
    swapchain_count: u32,
    p_swapchains: [*]const SwapchainKHR,
    p_image_indices: [*]const u32,
    p_results: ?[*]Result = null,
};

// -- entry points ------------------------------------------------------------

pub const PfnVoidFunction = *const fn () callconv(.c) void;
pub const PfnGetInstanceProcAddr = *const fn (?*Instance, [*:0]const u8) callconv(.c) ?PfnVoidFunction;

// 0.16's `std.DynLib` has no Windows implementation, so the three loader calls
// are declared here the same way the window's Win32 calls are.
extern "kernel32" fn LoadLibraryA(?[*:0]const u8) callconv(.winapi) ?*anyopaque;
extern "kernel32" fn FreeLibrary(*anyopaque) callconv(.winapi) i32;
extern "kernel32" fn GetProcAddress(*anyopaque, [*:0]const u8) callconv(.winapi) ?*anyopaque;

/// The loader shared library, plus the two entry points reachable without an
/// instance.
pub const Lib = struct {
    handle: Handle,
    getInstanceProcAddr: PfnGetInstanceProcAddr,
    createInstance: *const fn (*const InstanceCreateInfo, ?*const anyopaque, *?*Instance) callconv(.c) Result,

    const Handle = if (builtin.os.tag == .windows) *anyopaque else std.DynLib;

    /// Names tried in order. Only the platform's own is expected to exist.
    const candidates = switch (builtin.os.tag) {
        .windows => [_][:0]const u8{"vulkan-1.dll"},
        .macos => [_][:0]const u8{ "libvulkan.1.dylib", "libvulkan.dylib" },
        else => [_][:0]const u8{ "libvulkan.so.1", "libvulkan.so" },
    };

    pub const LoadError = error{ VulkanLoaderMissing, VulkanEntryPointMissing };

    /// Load the Vulkan loader.
    ///
    /// Errors: `error.VulkanLoaderMissing` when no loader library is installed,
    /// `error.VulkanEntryPointMissing` when one is but is unusable.
    pub fn open() LoadError!Lib {
        var handle: Handle = try openLibrary();
        errdefer closeLibrary(&handle);

        const gipa: PfnGetInstanceProcAddr = @ptrCast(
            lookup(&handle, "vkGetInstanceProcAddr") orelse return error.VulkanEntryPointMissing,
        );

        return .{
            .handle = handle,
            .getInstanceProcAddr = gipa,
            .createInstance = @ptrCast(gipa(null, "vkCreateInstance") orelse
                return error.VulkanEntryPointMissing),
        };
    }

    pub fn close(self: *Lib) void {
        closeLibrary(&self.handle);
        self.* = undefined;
    }

    fn openLibrary() LoadError!Handle {
        for (candidates) |name| {
            if (builtin.os.tag == .windows) {
                if (LoadLibraryA(name.ptr)) |h| return h;
            } else {
                return std.DynLib.open(name) catch continue;
            }
        }
        return error.VulkanLoaderMissing;
    }

    fn closeLibrary(handle: *Handle) void {
        if (builtin.os.tag == .windows) {
            _ = FreeLibrary(handle.*);
        } else {
            handle.close();
        }
    }

    fn lookup(handle: *Handle, name: [:0]const u8) ?*anyopaque {
        if (builtin.os.tag == .windows) return GetProcAddress(handle.*, name.ptr);
        return @ptrCast(handle.lookup(*anyopaque, name));
    }
};

/// Instance-level entry points, resolved from a live `Instance`.
pub const InstanceFns = struct {
    destroyInstance: *const fn (*Instance, ?*const anyopaque) callconv(.c) void,
    enumeratePhysicalDevices: *const fn (*Instance, *u32, ?[*]*PhysicalDevice) callconv(.c) Result,
    getPhysicalDeviceProperties: *const fn (*PhysicalDevice, *PhysicalDeviceProperties) callconv(.c) void,
    getPhysicalDeviceMemoryProperties: *const fn (*PhysicalDevice, *PhysicalDeviceMemoryProperties) callconv(.c) void,
    getPhysicalDeviceQueueFamilyProperties: *const fn (*PhysicalDevice, *u32, ?[*]QueueFamilyProperties) callconv(.c) void,
    getPhysicalDeviceFormatProperties: *const fn (*PhysicalDevice, Format, *FormatProperties) callconv(.c) void,
    createDevice: *const fn (*PhysicalDevice, *const DeviceCreateInfo, ?*const anyopaque, *?*Device) callconv(.c) Result,
    getDeviceProcAddr: *const fn (*Device, [*:0]const u8) callconv(.c) ?PfnVoidFunction,

    /// Null when the surface extensions were not enabled at instance creation,
    /// which is the headless case. The five that follow are the same.
    destroySurfaceKHR: ?*const fn (*Instance, SurfaceKHR, ?*const anyopaque) callconv(.c) void = null,
    getPhysicalDeviceSurfaceSupportKHR: ?*const fn (*PhysicalDevice, u32, SurfaceKHR, *Bool32) callconv(.c) Result = null,
    getPhysicalDeviceSurfaceCapabilitiesKHR: ?*const fn (*PhysicalDevice, SurfaceKHR, *SurfaceCapabilitiesKHR) callconv(.c) Result = null,
    getPhysicalDeviceSurfaceFormatsKHR: ?*const fn (*PhysicalDevice, SurfaceKHR, *u32, ?[*]SurfaceFormatKHR) callconv(.c) Result = null,
    getPhysicalDeviceSurfacePresentModesKHR: ?*const fn (*PhysicalDevice, SurfaceKHR, *u32, ?[*]PresentModeKHR) callconv(.c) Result = null,
    createWin32SurfaceKHR: ?*const fn (*Instance, *const Win32SurfaceCreateInfoKHR, ?*const anyopaque, *SurfaceKHR) callconv(.c) Result = null,

    /// Resolve every instance-level entry point.
    ///
    /// `with_surface` also resolves the surface and Win32-surface functions,
    /// which are absent unless those extensions were enabled at instance
    /// creation.
    ///
    /// Errors: `error.VulkanEntryPointMissing` if a required function is absent.
    pub fn load(lib: Lib, instance: *Instance, with_surface: bool) error{VulkanEntryPointMissing}!InstanceFns {
        var fns: InstanceFns = undefined;
        inline for (@typeInfo(InstanceFns).@"struct".fields) |field| {
            const optional = @typeInfo(field.type) == .optional;
            if (optional and !with_surface) {
                @field(fns, field.name) = null;
            } else {
                const entry = comptime "vk" ++ upperFirst(field.name);
                @field(fns, field.name) = @ptrCast(
                    lib.getInstanceProcAddr(instance, entry) orelse
                        return error.VulkanEntryPointMissing,
                );
            }
        }
        return fns;
    }
};

/// Device-level entry points, resolved from a live `Device`.
///
/// Resolving through `vkGetDeviceProcAddr` rather than the instance skips the
/// loader's dispatch trampoline on every call.
pub const DeviceFns = struct {
    destroyDevice: *const fn (*Device, ?*const anyopaque) callconv(.c) void,
    getDeviceQueue: *const fn (*Device, u32, u32, *?*Queue) callconv(.c) void,
    deviceWaitIdle: *const fn (*Device) callconv(.c) Result,
    queueSubmit: *const fn (*Queue, u32, ?[*]const SubmitInfo, Fence) callconv(.c) Result,

    createCommandPool: *const fn (*Device, *const CommandPoolCreateInfo, ?*const anyopaque, *CommandPool) callconv(.c) Result,
    destroyCommandPool: *const fn (*Device, CommandPool, ?*const anyopaque) callconv(.c) void,
    allocateCommandBuffers: *const fn (*Device, *const CommandBufferAllocateInfo, [*]*CommandBuffer) callconv(.c) Result,
    beginCommandBuffer: *const fn (*CommandBuffer, *const CommandBufferBeginInfo) callconv(.c) Result,
    endCommandBuffer: *const fn (*CommandBuffer) callconv(.c) Result,
    resetCommandBuffer: *const fn (*CommandBuffer, Flags) callconv(.c) Result,

    createFence: *const fn (*Device, *const FenceCreateInfo, ?*const anyopaque, *Fence) callconv(.c) Result,
    destroyFence: *const fn (*Device, Fence, ?*const anyopaque) callconv(.c) void,
    waitForFences: *const fn (*Device, u32, [*]const Fence, Bool32, u64) callconv(.c) Result,
    resetFences: *const fn (*Device, u32, [*]const Fence) callconv(.c) Result,
    createSemaphore: *const fn (*Device, *const SemaphoreCreateInfo, ?*const anyopaque, *Semaphore) callconv(.c) Result,
    destroySemaphore: *const fn (*Device, Semaphore, ?*const anyopaque) callconv(.c) void,

    createBuffer: *const fn (*Device, *const BufferCreateInfo, ?*const anyopaque, *Buffer) callconv(.c) Result,
    destroyBuffer: *const fn (*Device, Buffer, ?*const anyopaque) callconv(.c) void,
    getBufferMemoryRequirements: *const fn (*Device, Buffer, *MemoryRequirements) callconv(.c) void,
    bindBufferMemory: *const fn (*Device, Buffer, DeviceMemory, DeviceSize) callconv(.c) Result,
    createImage: *const fn (*Device, *const ImageCreateInfo, ?*const anyopaque, *Image) callconv(.c) Result,
    destroyImage: *const fn (*Device, Image, ?*const anyopaque) callconv(.c) void,
    getImageMemoryRequirements: *const fn (*Device, Image, *MemoryRequirements) callconv(.c) void,
    bindImageMemory: *const fn (*Device, Image, DeviceMemory, DeviceSize) callconv(.c) Result,
    createImageView: *const fn (*Device, *const ImageViewCreateInfo, ?*const anyopaque, *ImageView) callconv(.c) Result,
    destroyImageView: *const fn (*Device, ImageView, ?*const anyopaque) callconv(.c) void,
    allocateMemory: *const fn (*Device, *const MemoryAllocateInfo, ?*const anyopaque, *DeviceMemory) callconv(.c) Result,
    freeMemory: *const fn (*Device, DeviceMemory, ?*const anyopaque) callconv(.c) void,
    mapMemory: *const fn (*Device, DeviceMemory, DeviceSize, DeviceSize, Flags, *?*anyopaque) callconv(.c) Result,
    unmapMemory: *const fn (*Device, DeviceMemory) callconv(.c) void,

    createDescriptorSetLayout: *const fn (*Device, *const DescriptorSetLayoutCreateInfo, ?*const anyopaque, *DescriptorSetLayout) callconv(.c) Result,
    destroyDescriptorSetLayout: *const fn (*Device, DescriptorSetLayout, ?*const anyopaque) callconv(.c) void,
    createDescriptorPool: *const fn (*Device, *const DescriptorPoolCreateInfo, ?*const anyopaque, *DescriptorPool) callconv(.c) Result,
    destroyDescriptorPool: *const fn (*Device, DescriptorPool, ?*const anyopaque) callconv(.c) void,
    allocateDescriptorSets: *const fn (*Device, *const DescriptorSetAllocateInfo, [*]DescriptorSet) callconv(.c) Result,
    updateDescriptorSets: *const fn (*Device, u32, ?[*]const WriteDescriptorSet, u32, ?*const anyopaque) callconv(.c) void,

    createShaderModule: *const fn (*Device, *const ShaderModuleCreateInfo, ?*const anyopaque, *ShaderModule) callconv(.c) Result,
    destroyShaderModule: *const fn (*Device, ShaderModule, ?*const anyopaque) callconv(.c) void,
    createPipelineLayout: *const fn (*Device, *const PipelineLayoutCreateInfo, ?*const anyopaque, *PipelineLayout) callconv(.c) Result,
    destroyPipelineLayout: *const fn (*Device, PipelineLayout, ?*const anyopaque) callconv(.c) void,
    createComputePipelines: *const fn (*Device, u64, u32, [*]const ComputePipelineCreateInfo, ?*const anyopaque, [*]Pipeline) callconv(.c) Result,
    destroyPipeline: *const fn (*Device, Pipeline, ?*const anyopaque) callconv(.c) void,

    createQueryPool: *const fn (*Device, *const QueryPoolCreateInfo, ?*const anyopaque, *QueryPool) callconv(.c) Result,
    destroyQueryPool: *const fn (*Device, QueryPool, ?*const anyopaque) callconv(.c) void,
    getQueryPoolResults: *const fn (*Device, QueryPool, u32, u32, usize, ?*anyopaque, DeviceSize, Flags) callconv(.c) Result,

    cmdBindPipeline: *const fn (*CommandBuffer, PipelineBindPoint, Pipeline) callconv(.c) void,
    cmdBindDescriptorSets: *const fn (*CommandBuffer, PipelineBindPoint, PipelineLayout, u32, u32, [*]const DescriptorSet, u32, ?[*]const u32) callconv(.c) void,
    cmdPushConstants: *const fn (*CommandBuffer, PipelineLayout, Flags, u32, u32, *const anyopaque) callconv(.c) void,
    cmdDispatch: *const fn (*CommandBuffer, u32, u32, u32) callconv(.c) void,
    cmdPipelineBarrier: *const fn (*CommandBuffer, Flags, Flags, Flags, u32, ?[*]const MemoryBarrier, u32, ?[*]const BufferMemoryBarrier, u32, ?[*]const ImageMemoryBarrier) callconv(.c) void,
    cmdCopyBuffer: *const fn (*CommandBuffer, Buffer, Buffer, u32, [*]const BufferCopy) callconv(.c) void,
    cmdCopyBufferToImage: *const fn (*CommandBuffer, Buffer, Image, ImageLayout, u32, [*]const BufferImageCopy) callconv(.c) void,
    cmdCopyImageToBuffer: *const fn (*CommandBuffer, Image, ImageLayout, Buffer, u32, [*]const BufferImageCopy) callconv(.c) void,
    cmdBlitImage: *const fn (*CommandBuffer, Image, ImageLayout, Image, ImageLayout, u32, [*]const ImageBlit, Filter) callconv(.c) void,
    cmdFillBuffer: *const fn (*CommandBuffer, Buffer, DeviceSize, DeviceSize, u32) callconv(.c) void,
    cmdResetQueryPool: *const fn (*CommandBuffer, QueryPool, u32, u32) callconv(.c) void,
    cmdWriteTimestamp: *const fn (*CommandBuffer, Flags, QueryPool, u32) callconv(.c) void,

    createSwapchainKHR: *const fn (*Device, *const SwapchainCreateInfoKHR, ?*const anyopaque, *SwapchainKHR) callconv(.c) Result,
    destroySwapchainKHR: *const fn (*Device, SwapchainKHR, ?*const anyopaque) callconv(.c) void,
    getSwapchainImagesKHR: *const fn (*Device, SwapchainKHR, *u32, ?[*]Image) callconv(.c) Result,
    acquireNextImageKHR: *const fn (*Device, SwapchainKHR, u64, Semaphore, Fence, *u32) callconv(.c) Result,
    queuePresentKHR: *const fn (*Queue, *const PresentInfoKHR) callconv(.c) Result,

    /// Resolve every device-level entry point.
    ///
    /// Errors: `error.VulkanEntryPointMissing`.
    pub fn load(
        ifns: InstanceFns,
        device: *Device,
        with_swapchain: bool,
    ) error{VulkanEntryPointMissing}!DeviceFns {
        var fns: DeviceFns = undefined;
        inline for (@typeInfo(DeviceFns).@"struct".fields) |field| {
            const name = comptime "vk" ++ upperFirst(field.name);
            const is_swapchain = comptime std.mem.endsWith(u8, field.name, "SwapchainKHR") or
                std.mem.eql(u8, field.name, "acquireNextImageKHR") or
                std.mem.eql(u8, field.name, "queuePresentKHR") or
                std.mem.eql(u8, field.name, "getSwapchainImagesKHR");
            if (is_swapchain and !with_swapchain) {
                @field(fns, field.name) = @ptrCast(unreachable_entry_point);
            } else {
                @field(fns, field.name) = @ptrCast(
                    ifns.getDeviceProcAddr(device, name) orelse return error.VulkanEntryPointMissing,
                );
            }
        }
        return fns;
    }
};

/// Placeholder for a swapchain entry point on a headless device.
///
/// A missing swapchain extension must not stop the device coming up for
/// offscreen rendering, and `Gpu` never reaches a present path without a
/// surface, so the pointer is left unusable rather than the load failing.
const unreachable_entry_point: *const anyopaque = @ptrFromInt(@alignOf(usize));

/// `"createDevice"` -> `"CreateDevice"`, so a field name yields its Vulkan
/// entry-point name without repeating the string.
fn upperFirst(comptime name: []const u8) []const u8 {
    comptime {
        var out = name[0..name.len].*;
        out[0] = std.ascii.toUpper(out[0]);
        const frozen = out;
        return &frozen;
    }
}

/// `VK_MAKE_API_VERSION`.
pub fn apiVersion(major: u32, minor: u32, patch: u32) u32 {
    return (major << 22) | (minor << 12) | patch;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

// The loaders' bodies are `inline for`s over their own fields, so nothing
// analyses them until something calls them -- which no test can do without a
// driver. Taking their addresses forces it, which is the difference between a
// wrong entry-point signature failing here and failing only in `zig build`.
test "the dispatch tables compile" {
    _ = &InstanceFns.load;
    _ = &DeviceFns.load;
    _ = &Lib.open;
}

test "entry point names derive from field names" {
    try testing.expectEqualStrings("CreateDevice", comptime upperFirst("createDevice"));
    try testing.expectEqualStrings(
        "GetPhysicalDeviceSurfaceSupportKHR",
        comptime upperFirst("getPhysicalDeviceSurfaceSupportKHR"),
    );
}

// The driver reads these by offset, so a dropped field corrupts silently
// instead of crashing.
test "struct layouts match the specification" {
    try testing.expectEqual(@as(usize, 8), @sizeOf(Extent2D));
    try testing.expectEqual(@as(usize, 12), @sizeOf(Extent3D));
    try testing.expectEqual(@as(usize, 24), @sizeOf(MemoryRequirements));
    try testing.expectEqual(@as(usize, 24), @sizeOf(QueueFamilyProperties));
    try testing.expectEqual(@as(usize, 504), @sizeOf(PhysicalDeviceLimits));
    try testing.expectEqual(@as(usize, 52), @sizeOf(SurfaceCapabilitiesKHR));
    try testing.expectEqual(@as(usize, 8), @sizeOf(SurfaceFormatKHR));
    try testing.expectEqual(@as(usize, 20), @sizeOf(PhysicalDeviceSparseProperties));
}

test "api version packs as the macro does" {
    try testing.expectEqual(@as(u32, 0x0040_0000), apiVersion(1, 0, 0));
    try testing.expectEqual(@as(u32, 0x0040_3000), apiVersion(1, 3, 0));
}
