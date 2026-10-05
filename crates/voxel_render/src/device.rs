//! The wgpu instance, adapter, device and queue.

use std::sync::Arc;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::surface::Surface;

/// What can go wrong while bringing up the GPU or rendering a frame.
#[derive(Debug)]
pub enum RenderError {
    /// The window's handles could not be turned into a surface.
    Surface(wgpu::CreateSurfaceError),
    /// No adapter satisfies the request.
    Adapter(wgpu::RequestAdapterError),
    /// The adapter refused to create a device.
    Device(wgpu::RequestDeviceError),
    /// The surface supports no usable format with this adapter.
    UnsupportedSurface,
    /// Reading a render target back to the CPU failed.
    Readback(wgpu::BufferAsyncError),
    /// The readback finished without delivering its buffer.
    ReadbackLost,
    /// The texture's format cannot be read back as RGBA8.
    UnsupportedReadback(wgpu::TextureFormat),
}

impl std::fmt::Display for RenderError {
    /// Writes the failing step followed by wgpu's own message.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Surface(error) => write!(f, "surface creation failed: {error}"),
            Self::Adapter(error) => write!(f, "no suitable GPU adapter: {error}"),
            Self::Device(error) => write!(f, "device creation failed: {error}"),
            Self::UnsupportedSurface => write!(f, "the surface has no supported format"),
            Self::Readback(error) => write!(f, "render target readback failed: {error}"),
            Self::ReadbackLost => write!(f, "render target readback was lost"),
            Self::UnsupportedReadback(format) => {
                write!(f, "cannot read back a {format:?} texture as RGBA8")
            }
        }
    }
}

impl std::error::Error for RenderError {}

/// The GPU device and queue everything else in the renderer draws with.
pub struct Gpu {
    /// The adapter the device was created from.
    pub(crate) adapter: wgpu::Adapter,
    /// The logical device.
    pub(crate) device: wgpu::Device,
    /// The queue commands are submitted to.
    pub(crate) queue: wgpu::Queue,
    /// The optional features the device was created with.
    pub(crate) features: wgpu::Features,
}

/// The optional features the renderer uses when the adapter has them: early
/// depth testing around a shader that writes depth, and timestamps for the GPU
/// zones of a profile.
const OPTIONAL_FEATURES: wgpu::Features = wgpu::Features::SHADER_EARLY_DEPTH_TEST
    .union(wgpu::Features::TIMESTAMP_QUERY)
    .union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);

/// Most storage buffers one shader stage may bind, which the world passes need
/// for the frame group and their own buffers together.
const STORAGE_BUFFERS_PER_STAGE: u32 = 16;

impl Gpu {
    /// Creates a device with no window, for offscreen rendering.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError`] when no adapter or device is available.
    pub fn headless() -> Result<Self, RenderError> {
        let instance = new_instance();
        pollster::block_on(Self::from_instance(&instance, None))
    }

    /// Creates a device that can present to `window`, whose drawable area is
    /// `width` by `height` physical pixels, together with that surface.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError`] when the surface, adapter or device cannot be created.
    pub fn for_window<W>(
        window: Arc<W>,
        width: u32,
        height: u32,
    ) -> Result<(Self, Surface), RenderError>
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    {
        let instance = new_instance();
        let target = instance
            .create_surface(window)
            .map_err(RenderError::Surface)?;
        let gpu = pollster::block_on(Self::from_instance(&instance, Some(&target)))?;
        let surface = Surface::configure(&gpu, target, width, height)?;
        Ok((gpu, surface))
    }

    /// Requests an adapter, optionally able to present to `surface`, and a device on it.
    async fn from_instance(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, RenderError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: surface,
                ..Default::default()
            })
            .await
            .map_err(RenderError::Adapter)?;
        let features = adapter.features() & OPTIONAL_FEATURES;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("voxel device"),
                required_features: features,
                required_limits: required_limits(&adapter.limits()),
                ..Default::default()
            })
            .await
            .map_err(RenderError::Device)?;
        Ok(Self {
            adapter,
            device,
            queue,
            features,
        })
    }

    /// Blocks until the GPU has finished all work submitted so far.
    pub fn wait_idle(&self) {
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }

    /// The bytes the device's allocations use and the bytes its memory blocks
    /// reserve, when the backend reports them.
    pub fn memory_usage(&self) -> Option<(u64, u64)> {
        self.device
            .generate_allocator_report()
            .map(|report| (report.total_allocated_bytes, report.total_reserved_bytes))
    }

    /// Whether a fragment shader that writes depth can keep the early depth test.
    pub(crate) fn has_early_depth_test(&self) -> bool {
        self.features
            .contains(wgpu::Features::SHADER_EARLY_DEPTH_TEST)
    }

    /// Whether the device can time passes with timestamps written between them.
    pub(crate) fn has_timestamps(&self) -> bool {
        self.features.contains(
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
        )
    }
}

/// The limits to request from an adapter that offers `available`: the defaults
/// with the storage buffers per stage and the buffer sizes raised as far as the
/// adapter allows, so a world volume of a million cells fits one binding.
fn required_limits(available: &wgpu::Limits) -> wgpu::Limits {
    wgpu::Limits {
        max_storage_buffers_per_shader_stage: available
            .max_storage_buffers_per_shader_stage
            .min(STORAGE_BUFFERS_PER_STAGE),
        max_storage_buffer_binding_size: available.max_storage_buffer_binding_size,
        max_buffer_size: available.max_buffer_size,
        ..wgpu::Limits::default()
    }
}

/// Creates a wgpu instance honouring the `WGPU_*` environment variables.
fn new_instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env())
}
