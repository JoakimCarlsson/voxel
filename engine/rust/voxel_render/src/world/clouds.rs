//! The noise textures the clouds sample and the weather map that shapes them.

use crate::device::Gpu;
use crate::frame::WeatherMap;

/// Side of the shape noise in texels.
pub const SHAPE_SIZE: u32 = 128;

/// Side of the detail noise in texels.
pub const DETAIL_SIZE: u32 = 32;

/// Side of the generated weather noise in texels.
pub const WEATHER_SIZE: u32 = 512;

/// Format of every noise texture.
pub const NOISE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A texture and its view.
pub struct Noise {
    /// The texture.
    texture: wgpu::Texture,
    /// A view of it.
    pub view: wgpu::TextureView,
}

impl Noise {
    /// Creates a noise texture of `size` texels, with `depth` layers when three dimensional.
    fn new(device: &wgpu::Device, label: &str, size: (u32, u32, u32), volume: bool) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: size.2,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: if volume {
                wgpu::TextureDimension::D3
            } else {
                wgpu::TextureDimension::D2
            },
            format: NOISE_FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view }
    }
}

/// The shape, detail and weather noise and the sampler that reads them.
pub struct CloudNoise {
    /// The three dimensional noise that shapes clouds.
    pub shape: Noise,
    /// The three dimensional noise that erodes their edges.
    pub detail: Noise,
    /// The coverage and type map.
    pub weather: Noise,
    /// Repeating linear sampler.
    pub sampler: wgpu::Sampler,
    /// The key of the weather map the texture was made from; none for
    /// generated noise.
    source: Option<u64>,
    /// Size of the weather texture.
    weather_extent: (u32, u32),
    /// Whether the shape and detail noise still have to be generated.
    pub needs_shapes: bool,
    /// Whether the weather noise has to be generated.
    pub needs_weather: bool,
    /// How many times a texture was replaced.
    pub generation: u32,
}

impl CloudNoise {
    /// Creates the noise textures, empty until generated.
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            shape: Noise::new(
                device,
                "cloud shape",
                (SHAPE_SIZE, SHAPE_SIZE, SHAPE_SIZE),
                true,
            ),
            detail: Noise::new(
                device,
                "cloud detail",
                (DETAIL_SIZE, DETAIL_SIZE, DETAIL_SIZE),
                true,
            ),
            weather: Noise::new(
                device,
                "cloud weather",
                (WEATHER_SIZE, WEATHER_SIZE, 1),
                false,
            ),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("cloud sampler"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                address_mode_w: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            source: None,
            weather_extent: (WEATHER_SIZE, WEATHER_SIZE),
            needs_shapes: true,
            needs_weather: true,
            generation: 0,
        }
    }

    /// Follows the authored weather map: uploads it, or falls back to
    /// generated noise when there is none. Returns whether the texture was replaced.
    pub fn sync_weather(&mut self, gpu: &Gpu, map: Option<&WeatherMap<'_>>) -> bool {
        if self.source == map.map(|map| map.key) {
            return false;
        }
        let authored = map.filter(|map| {
            map.width > 0 && map.height > 0 && map.pixels.len() >= expected_bytes(map)
        });
        let extent = authored.map_or((WEATHER_SIZE, WEATHER_SIZE), |map| (map.width, map.height));
        let replaced = extent != self.weather_extent;
        if replaced {
            self.weather = Noise::new(&gpu.device, "cloud weather", (extent.0, extent.1, 1), false);
            self.weather_extent = extent;
            self.generation += 1;
        }
        match authored {
            Some(map) => {
                self.upload_weather(gpu, map);
                self.needs_weather = false;
            }
            None => self.needs_weather = true,
        }
        self.source = map.map(|map| map.key);
        replaced
    }

    /// Copies an authored map into the weather texture.
    fn upload_weather(&self, gpu: &Gpu, map: &WeatherMap<'_>) {
        gpu.queue.write_texture(
            self.weather.texture.as_image_copy(),
            &map.pixels[..expected_bytes(map)],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(map.width * 4),
                rows_per_image: Some(map.height),
            },
            wgpu::Extent3d {
                width: map.width,
                height: map.height,
                depth_or_array_layers: 1,
            },
        );
    }
}

/// The bytes a weather map of its size holds.
fn expected_bytes(map: &WeatherMap<'_>) -> usize {
    map.width as usize * map.height as usize * 4
}
