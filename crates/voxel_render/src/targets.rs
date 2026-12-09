//! Every offscreen image the world passes read and write, recreated when the
//! target size changes.

/// Levels of the bloom pyramid.
pub const BLOOM_LEVELS: usize = 5;

/// Resolution divisor of the visibility passes.
const VISIBILITY_SCALE: u32 = 2;

/// Resolution divisor of the cloud passes.
const CLOUD_SCALE: u32 = 2;

/// Cloud cells along a side of a tile of the cloud mask: the cells one
/// workgroup of the cloud march covers.
pub const CLOUD_TILE: u32 = 8;

/// A texture, kept alive by the view the passes bind it through.
pub struct Image {
    /// A view of all of the texture.
    pub view: wgpu::TextureView,
}

/// The ways an image is used.
#[derive(Clone, Copy)]
enum Role {
    /// Written by a raster pass, read by compute passes.
    Attachment,
    /// Written by a compute pass, read by compute and raster passes.
    Storage,
    /// Written by both kinds of pass.
    Both,
}

impl Role {
    /// The usages the role needs.
    fn usages(self) -> wgpu::TextureUsages {
        let sampled = wgpu::TextureUsages::TEXTURE_BINDING;
        match self {
            Self::Attachment => sampled | wgpu::TextureUsages::RENDER_ATTACHMENT,
            Self::Storage => sampled | wgpu::TextureUsages::STORAGE_BINDING,
            Self::Both => {
                sampled
                    | wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT
            }
        }
    }
}

/// Creates a two dimensional image.
fn image(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> Image {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.0.max(1),
            height: size.1.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Image { view }
}

/// Size of an image `divisor` times smaller than `size`, rounded up.
fn scaled(size: (u32, u32), divisor: u32) -> (u32, u32) {
    (
        size.0.div_ceil(divisor).max(1),
        size.1.div_ceil(divisor).max(1),
    )
}

/// Two images that swap roles every frame.
pub struct Pair {
    /// The images, indexed by frame parity.
    images: [Image; 2],
}

impl Pair {
    /// The image written on frames of `parity`, and read on the other parity.
    pub fn current(&self, parity: usize) -> &Image {
        &self.images[parity & 1]
    }

    /// The image the previous frame wrote.
    pub fn previous(&self, parity: usize) -> &Image {
        &self.images[(parity & 1) ^ 1]
    }
}

/// Builds a pair of images.
fn pair(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    role: Role,
) -> Pair {
    Pair {
        images: [
            image(device, label, size, format, role.usages()),
            image(device, label, size, format, role.usages()),
        ],
    }
}

/// Every image of the world passes at one target size.
pub struct Targets {
    /// Target size in pixels.
    pub extent: (u32, u32),
    /// Half resolution size of the visibility passes.
    pub visibility_extent: (u32, u32),
    /// Half resolution size of the cloud passes.
    pub cloud_extent: (u32, u32),
    /// World position and view distance of the primary surface.
    pub position: Image,
    /// Linear albedo and emissive intensity.
    pub albedo: Image,
    /// Grid and face of the primary surface.
    pub surface: Image,
    /// Roughness and metallic.
    pub material: Image,
    /// Depth of the primary surface.
    pub depth: Image,
    /// This frame's traced light at half resolution: the direct light and
    /// the share of the ambient light that arrives.
    pub light_noisy: Image,
    /// The denoised light of this frame and the last.
    pub light_history: Pair,
    /// View distance and surface identity of the light history.
    pub light_history_meta: Pair,
    /// The denoised light the composite reads.
    pub light: Image,
    /// Premultiplied particle radiance and transmittance.
    pub particles: Image,
    /// What each half resolution pixel mirrors, and how much of it shows.
    pub reflection: Image,
    /// The reflections of this frame and the last.
    pub reflection_history: Pair,
    /// Radiance and transmittance of the sharp particle layer.
    pub weather_layer: Image,
    /// The water surface in front of each pixel: view distance, the X and Z
    /// of its normal and the depth of the water column; zero where none is.
    pub water_surface: Image,
    /// The water's velocity along X and Z, the ripple clock and one.
    pub water_flow: Image,
    /// This frame's traced fog light at half resolution, with the reach of
    /// each ray beside it.
    pub fog_noisy: Image,
    /// The denoised fog light of this frame and the last.
    pub fog_history: Pair,
    /// The denoised fog light the composite reads.
    pub fog_light: Image,
    /// One for each tile of the cloud image that shows sky.
    pub cloud_mask: Image,
    /// This frame's cloud light.
    pub cloud_light: Image,
    /// This frame's cloud sky visibility.
    pub cloud_sky_visibility: Image,
    /// Accumulated cloud light.
    pub cloud_history_light: Pair,
    /// Accumulated cloud sky visibility.
    pub cloud_history_visibility: Pair,
    /// The cloud light the composite upsamples.
    pub cloud_resolved_light: Image,
    /// The cloud sky visibility the composite upsamples.
    pub cloud_resolved_visibility: Image,
    /// This frame's HDR colour.
    pub color_current: Image,
    /// The tinted share of what lies behind a glass sample that passes through
    /// it, with one in `a` on glass samples.
    pub glass_tint: Image,
    /// The fog and particle light in front of a glass sample.
    pub glass_front: Image,
    /// This frame's HDR colour with the glass checkerboard resolved.
    pub color_resolved: Image,
    /// One where the history holds nothing of what the pixel sees.
    pub disocclusion: Image,
    /// Accumulated HDR colour.
    pub color_history: Pair,
    /// Surface identity of the colour history.
    pub color_meta: Pair,
    /// The colour with its depth of field blur radius.
    pub dof_input: Image,
    /// The colour after motion blur and depth of field.
    pub post_color: Image,
    /// The bloom downsample levels.
    pub bloom_down: Vec<Image>,
    /// The bloom upsample levels.
    pub bloom_up: Vec<Image>,
    /// The bloom with its streak, which the tone map adds to the image.
    pub bloom_streak: Image,
}

impl Targets {
    /// Creates every image for a target of `extent` pixels.
    pub fn new(device: &wgpu::Device, extent: (u32, u32)) -> Self {
        use wgpu::TextureFormat::{
            Depth32Float, R32Uint, Rg8Unorm, Rg32Uint, Rgba16Float, Rgba32Float, Rgba32Uint,
        };
        let visibility_extent = scaled(extent, VISIBILITY_SCALE);
        let cloud_extent = scaled(extent, CLOUD_SCALE);
        let hdr =
            |label: &str, size, role: Role| image(device, label, size, Rgba16Float, role.usages());
        let bloom_extent = |level: usize| scaled(extent, 2 << level);
        Self {
            extent,
            visibility_extent,
            cloud_extent,
            position: image(
                device,
                "position",
                extent,
                Rgba32Float,
                Role::Attachment.usages(),
            ),
            albedo: hdr("albedo", extent, Role::Attachment),
            surface: image(
                device,
                "surface",
                extent,
                R32Uint,
                Role::Attachment.usages(),
            ),
            material: image(
                device,
                "material",
                extent,
                Rg8Unorm,
                Role::Attachment.usages(),
            ),
            depth: image(
                device,
                "depth",
                extent,
                Depth32Float,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ),
            light_noisy: hdr("light noisy", visibility_extent, Role::Storage),
            light_history: pair(
                device,
                "light history",
                visibility_extent,
                Rgba16Float,
                Role::Storage,
            ),
            light_history_meta: pair(
                device,
                "light history meta",
                visibility_extent,
                Rgba32Uint,
                Role::Storage,
            ),
            light: hdr("light", visibility_extent, Role::Storage),
            particles: hdr("particles", extent, Role::Both),
            reflection: hdr("reflection", visibility_extent, Role::Storage),
            reflection_history: pair(
                device,
                "reflection history",
                visibility_extent,
                Rgba16Float,
                Role::Storage,
            ),
            weather_layer: hdr("weather layer", extent, Role::Both),
            water_surface: hdr("water surface", extent, Role::Both),
            water_flow: hdr("water flow", extent, Role::Both),
            fog_noisy: hdr("fog noisy", visibility_extent, Role::Storage),
            fog_history: pair(
                device,
                "fog history",
                visibility_extent,
                Rgba16Float,
                Role::Storage,
            ),
            fog_light: hdr("fog light", visibility_extent, Role::Storage),
            cloud_mask: image(
                device,
                "cloud mask",
                scaled(cloud_extent, CLOUD_TILE),
                R32Uint,
                Role::Storage.usages(),
            ),
            cloud_light: hdr("cloud light", cloud_extent, Role::Storage),
            cloud_sky_visibility: hdr("cloud sky visibility", cloud_extent, Role::Storage),
            cloud_history_light: pair(
                device,
                "cloud history light",
                cloud_extent,
                Rgba16Float,
                Role::Storage,
            ),
            cloud_history_visibility: pair(
                device,
                "cloud history visibility",
                cloud_extent,
                Rgba16Float,
                Role::Storage,
            ),
            cloud_resolved_light: hdr("cloud resolved light", cloud_extent, Role::Storage),
            cloud_resolved_visibility: hdr(
                "cloud resolved visibility",
                cloud_extent,
                Role::Storage,
            ),
            color_current: hdr("color current", extent, Role::Storage),
            glass_tint: hdr("glass tint", extent, Role::Storage),
            glass_front: hdr("glass front", extent, Role::Storage),
            color_resolved: hdr("color resolved", extent, Role::Storage),
            disocclusion: image(
                device,
                "disocclusion",
                extent,
                R32Uint,
                Role::Storage.usages(),
            ),
            color_history: pair(device, "color history", extent, Rgba16Float, Role::Storage),
            color_meta: pair(device, "color meta", extent, Rg32Uint, Role::Storage),
            dof_input: hdr("dof input", extent, Role::Storage),
            post_color: hdr("post color", extent, Role::Storage),
            bloom_down: (0..BLOOM_LEVELS)
                .map(|level| hdr("bloom down", bloom_extent(level), Role::Storage))
                .collect(),
            bloom_up: (0..BLOOM_LEVELS - 1)
                .map(|level| hdr("bloom up", bloom_extent(level), Role::Storage))
                .collect(),
            bloom_streak: hdr("bloom streak", bloom_extent(0), Role::Storage),
        }
    }

    /// The size of bloom level `level` in pixels.
    pub fn bloom_extent(&self, level: usize) -> (u32, u32) {
        scaled(self.extent, 2 << level)
    }
}
