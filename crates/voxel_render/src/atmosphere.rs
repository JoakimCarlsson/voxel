//! The sky model on the CPU: the atmosphere parameters the frame block carries,
//! the transmittance towards a light, the sky radiance and the ambient light
//! averaged over the physical sky, in the operation order of the C++ model this
//! replaced. The C++ facade reaches it through `voxel_native`.

use voxel_math::{Vec3, cpp_clamp, cpp_max};

use crate::frame::{Atmosphere, Light, RenderFrame};
use crate::math::Color;

/// Planet radius of the default atmosphere in kilometres.
pub const GROUND_KM: f32 = 6360.0;

/// Radius of the top of the default atmosphere in kilometres.
pub const TOP_KM: f32 = 6460.0;

/// Rayleigh scattering per kilometre at sea level.
pub const RAYLEIGH_SCATTERING: Vec3 = Vec3::new(5.802e-3, 13.558e-3, 33.1e-3);

/// Rayleigh scale height in kilometres.
pub const RAYLEIGH_HEIGHT_KM: f32 = 8.0;

/// Mie scattering per kilometre at sea level.
pub const MIE_SCATTERING: f32 = 3.996e-3;

/// Mie extinction per kilometre at sea level.
pub const MIE_EXTINCTION: f32 = 4.440e-3;

/// Mie scale height in kilometres.
pub const MIE_HEIGHT_KM: f32 = 1.2;

/// Mie phase anisotropy.
pub const MIE_G: f32 = 0.8;

/// Ozone absorption per kilometre at the layer's peak.
pub const OZONE_ABSORPTION: Vec3 = Vec3::new(0.650e-3, 1.881e-3, 0.085e-3);

/// Altitude of the ozone peak in kilometres.
const OZONE_CENTRE_KM: f32 = 25.0;

/// Half width of the ozone layer in kilometres.
const OZONE_HALF_WIDTH_KM: f32 = 15.0;

/// Lowest viewer altitude in kilometres.
const MIN_ALTITUDE_KM: f32 = 0.001;

/// Gain standing in for multiple scattering.
const SKY_GAIN: f32 = 6.0;

/// Steps of a view ray.
const VIEW_STEPS: i32 = 16;

/// Steps of a ray towards a light.
const LIGHT_STEPS: i32 = 6;

/// Steps of the transmittance from the viewer.
const TRANSMITTANCE_STEPS: i32 = 32;

/// Smallest angular radius a light fades over, in radians.
const MIN_FADE_RADIUS: f32 = 0.01;

/// Directions the sky ambient averages.
const AMBIENT_DIRECTIONS: i32 = 32;

/// Share of the ambient light that comes from the sky rather than the ground.
const AMBIENT_SKY_WEIGHT: f32 = 0.75;

/// One over pi.
const INVERSE_PI: f32 = std::f32::consts::FRAC_1_PI;

/// A directional light as the sky model sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct SkyLight {
    /// Direction toward the light.
    pub direction: Vec3,
    /// Unattenuated radiance.
    pub radiance: Vec3,
    /// Angular radius in radians.
    pub angular_radius: f32,
}

impl SkyLight {
    /// Converts a frame light, its direction turned toward the light.
    pub fn of(light: &Light) -> Self {
        Self::from_parts(
            light.direction,
            light.color,
            light.energy,
            light.source_radius,
        )
    }

    /// Converts a light's direction of travel, colour, energy and tangent of
    /// its angular radius, its direction turned toward the light.
    pub fn from_parts(direction: Vec3, color: Color, energy: f32, source_radius: f32) -> Self {
        Self {
            direction: -direction,
            radiance: color.to_vec3() * energy,
            angular_radius: source_radius.atan(),
        }
    }
}

/// Planet, scattering and viewer parameters of the sky model, in kilometres.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct AtmosphereParameters {
    /// Viewer altitude.
    pub altitude_km: f32,
    /// Mie haze scale.
    pub haze: f32,
    /// Albedo of the ground.
    pub ground_albedo: Vec3,
    /// Planet radius.
    pub ground_km: f32,
    /// Radius of the top of the atmosphere.
    pub top_km: f32,
    /// Rayleigh scattering per kilometre.
    pub rayleigh: Vec3,
    /// Rayleigh scale height.
    pub rayleigh_height_km: f32,
    /// Mie scattering per kilometre.
    pub mie_scattering: f32,
    /// Mie extinction per kilometre.
    pub mie_extinction: f32,
    /// Mie scale height.
    pub mie_height_km: f32,
    /// Mie anisotropy.
    pub mie_g: f32,
    /// Ozone absorption per kilometre.
    pub ozone: Vec3,
}

impl Default for AtmosphereParameters {
    /// Returns the default atmosphere seen from the lowest altitude.
    fn default() -> Self {
        Self {
            altitude_km: MIN_ALTITUDE_KM,
            haze: 1.0,
            ground_albedo: Vec3::ZERO,
            ground_km: GROUND_KM,
            top_km: TOP_KM,
            rayleigh: RAYLEIGH_SCATTERING,
            rayleigh_height_km: RAYLEIGH_HEIGHT_KM,
            mie_scattering: MIE_SCATTERING,
            mie_extinction: MIE_EXTINCTION,
            mie_height_km: MIE_HEIGHT_KM,
            mie_g: MIE_G,
            ozone: OZONE_ABSORPTION,
        }
    }
}

/// Relative Rayleigh, Mie and ozone densities at one altitude.
struct Density {
    /// Rayleigh density.
    rayleigh: f32,
    /// Mie density.
    mie: f32,
    /// Ozone density.
    ozone: f32,
}

/// The component-wise product of two vectors.
fn multiply(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z)
}

/// The component-wise exponential.
fn exp_of(a: Vec3) -> Vec3 {
    Vec3::new(a.x.exp(), a.y.exp(), a.z.exp())
}

/// A height in metres in kilometres, at least the lowest altitude.
pub fn altitude_km(height_meters: f32) -> f32 {
    cpp_max(height_meters * 0.001, MIN_ALTITUDE_KM)
}

impl AtmosphereParameters {
    /// Builds the parameters from the frame's authored atmosphere, haze and
    /// ground colour, and the camera's altitude.
    pub fn of_frame(frame: &RenderFrame<'_>) -> Self {
        let environment = &frame.environment;
        Self::from_parts(
            frame.camera.map_or(0.0, |camera| camera.position.y),
            environment.sky_haze,
            environment.sky_ground,
            &environment.atmosphere,
        )
    }

    /// Builds the parameters from the camera's height in metres, the haze, the
    /// ground colour and the authored atmosphere.
    pub fn from_parts(camera_height: f32, haze: f32, ground: Color, authored: &Atmosphere) -> Self {
        let ground_km = authored.planet_radius * 0.001;
        Self {
            altitude_km: altitude_km(camera_height),
            haze,
            ground_albedo: Vec3::new(ground.r, ground.g, ground.b),
            ground_km,
            top_km: ground_km + authored.height * 0.001,
            rayleigh: Vec3::new(
                RAYLEIGH_SCATTERING.x * authored.rayleigh.r,
                RAYLEIGH_SCATTERING.y * authored.rayleigh.g,
                RAYLEIGH_SCATTERING.z * authored.rayleigh.b,
            ),
            rayleigh_height_km: authored.rayleigh_height * 0.001,
            mie_height_km: authored.mie_height * 0.001,
            mie_g: authored.mie_anisotropy,
            ozone: OZONE_ABSORPTION * authored.ozone,
            ..Self::default()
        }
    }

    /// Transmittance along a direction from the viewer to the top of the
    /// atmosphere; zero when the ray hits the ground.
    pub fn transmittance(&self, direction: Vec3) -> Vec3 {
        self.transmittance_from(
            self.view_origin(),
            direction.normalize(),
            TRANSMITTANCE_STEPS,
        )
    }

    /// Transmittance toward a light, smoothly faded to zero as the light sinks
    /// below the horizon by its angular radius.
    pub fn sun_transmittance(&self, light: &SkyLight) -> Vec3 {
        let radius = cpp_max(light.angular_radius, MIN_FADE_RADIUS);
        let elevation = cpp_clamp(light.direction.y, -1.0, 1.0);
        let t = cpp_clamp((elevation + radius) / (2.0 * radius), 0.0, 1.0);
        let coverage = t * t * (3.0 - 2.0 * t);
        if coverage <= 0.0 {
            return Vec3::ZERO;
        }
        let mut direction = light.direction;
        direction.y = cpp_max(direction.y, 0.0);
        self.transmittance(direction) * coverage
    }

    /// Densities at an altitude: exponential falloff for Rayleigh and Mie, a
    /// triangle for ozone.
    fn density_at(&self, altitude_km: f32) -> Density {
        Density {
            rayleigh: (-altitude_km / self.rayleigh_height_km).exp(),
            mie: (-altitude_km / self.mie_height_km).exp(),
            ozone: cpp_max(
                0.0,
                1.0 - (altitude_km - OZONE_CENTRE_KM).abs() / OZONE_HALF_WIDTH_KM,
            ),
        }
    }

    /// The extinction of the given densities, Mie scaled by haze.
    fn extinction_of(&self, density: &Density) -> Vec3 {
        let mie = self.mie_extinction * self.haze * density.mie;
        self.rayleigh * density.rayleigh + Vec3::new(mie, mie, mie) + self.ozone * density.ozone
    }

    /// The extinction at a point relative to the planet centre.
    fn extinction_at(&self, point: Vec3) -> Vec3 {
        self.extinction_of(&self.density_at(point.length() - self.ground_km))
    }

    /// Distance along a ray to the ground, or -1 when it points up or misses;
    /// `radius` is the origin's distance from the centre and `mu` the cosine
    /// from the zenith.
    fn ground_distance(&self, radius: f32, mu: f32) -> f32 {
        if mu >= 0.0 {
            return -1.0;
        }
        let height = radius - self.ground_km;
        let projected = radius * mu;
        let discriminant = projected * projected - height * (radius + self.ground_km);
        if discriminant < 0.0 {
            return -1.0;
        }
        -projected - discriminant.sqrt()
    }

    /// Distance along a ray to the top of the atmosphere, never negative.
    fn top_distance(&self, radius: f32, mu: f32) -> f32 {
        let projected = radius * mu;
        let discriminant = projected * projected + (self.top_km - radius) * (self.top_km + radius);
        cpp_max(-projected + cpp_max(discriminant, 0.0).sqrt(), 0.0)
    }

    /// Integrates extinction along a segment in `steps` midpoint steps.
    fn optical_depth(&self, origin: Vec3, direction: Vec3, distance: f32, steps: i32) -> Vec3 {
        let step = distance / steps as f32;
        let mut depth = Vec3::ZERO;
        for index in 0..steps {
            let point = origin + direction * (step * (index as f32 + 0.5));
            depth += self.extinction_at(point) * step;
        }
        depth
    }

    /// Transmittance from a point to the top of the atmosphere; zero when the
    /// ground blocks the way.
    fn transmittance_from(&self, origin: Vec3, direction: Vec3, steps: i32) -> Vec3 {
        let radius = origin.length();
        let mu = origin.dot(direction) / radius;
        if self.ground_distance(radius, mu) >= 0.0 {
            return Vec3::ZERO;
        }
        exp_of(-self.optical_depth(origin, direction, self.top_distance(radius, mu), steps))
    }

    /// The viewer above the planet centre on +Y.
    fn view_origin(&self) -> Vec3 {
        Vec3::new(0.0, self.ground_km + self.altitude_km, 0.0)
    }

    /// Irradiance on an upward ground normal at a point, from every light
    /// through the atmosphere.
    fn ground_irradiance(&self, point: Vec3, lights: &[SkyLight]) -> Vec3 {
        let normal = point.normalize();
        let mut irradiance = Vec3::ZERO;
        for light in lights {
            let cosine = cpp_max(normal.dot(light.direction), 0.0);
            if cosine <= 0.0 {
                continue;
            }
            irradiance += multiply(
                light.radiance,
                self.transmittance_from(point, light.direction, LIGHT_STEPS),
            ) * cosine;
        }
        irradiance
    }

    /// Sky radiance along a direction: single scattering of every light, plus
    /// the lit ground when the ray meets it.
    pub fn radiance(&self, lights: &[SkyLight], direction: Vec3) -> Vec3 {
        let direction = direction.normalize();
        let origin = self.view_origin();
        let radius = origin.y;
        let mu = direction.y;
        let ground = self.ground_distance(radius, mu);
        let hits_ground = ground >= 0.0;
        let distance = if hits_ground {
            ground
        } else {
            self.top_distance(radius, mu)
        };
        let mut transmittance = Vec3::new(1.0, 1.0, 1.0);
        let mut radiance = Vec3::ZERO;
        let mut previous = 0.0;
        for index in 0..VIEW_STEPS {
            let u = (index + 1) as f32 / VIEW_STEPS as f32;
            let t = distance * u * u;
            let step = t - previous;
            let point = origin + direction * (previous + step * 0.5);
            previous = t;
            let density = self.density_at(point.length() - self.ground_km);
            let extinction = self.extinction_of(&density);
            let mut scattering = Vec3::ZERO;
            for light in lights {
                let cosine = direction.dot(light.direction);
                let lit = multiply(
                    light.radiance,
                    self.transmittance_from(point, light.direction, LIGHT_STEPS),
                );
                let mie =
                    self.mie_scattering * self.haze * density.mie * mie_phase(cosine, self.mie_g);
                scattering += multiply(
                    lit,
                    self.rayleigh * (density.rayleigh * rayleigh_phase(cosine))
                        + Vec3::new(mie, mie, mie),
                );
            }
            let step_transmittance = exp_of(-extinction * step);
            let absorbed = Vec3::new(
                (1.0 - step_transmittance.x) / cpp_max(extinction.x, 1e-9),
                (1.0 - step_transmittance.y) / cpp_max(extinction.y, 1e-9),
                (1.0 - step_transmittance.z) / cpp_max(extinction.z, 1e-9),
            );
            radiance += multiply(multiply(transmittance, scattering), absorbed);
            transmittance = multiply(transmittance, step_transmittance);
        }
        radiance *= SKY_GAIN;
        if hits_ground {
            let point = origin + direction * distance;
            radiance += multiply(
                transmittance,
                multiply(self.ground_albedo, self.ground_irradiance(point, lights)) * INVERSE_PI,
            );
        }
        radiance
    }

    /// The ambient radiance: the sky averaged over the sphere, blended with the
    /// lit ground.
    pub fn ambient(&self, lights: &[SkyLight]) -> Vec3 {
        let golden_angle = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
        let mut sky = Vec3::ZERO;
        for index in 0..AMBIENT_DIRECTIONS {
            let y = (index as f32 + 0.5) / AMBIENT_DIRECTIONS as f32;
            let ring = (1.0 - y * y).sqrt();
            let angle = golden_angle * index as f32;
            sky += self.radiance(lights, Vec3::new(ring * angle.cos(), y, ring * angle.sin()));
        }
        sky = sky / AMBIENT_DIRECTIONS as f32;
        let ground_point = self.view_origin();
        let ground_light = self.ground_irradiance(ground_point, lights) * INVERSE_PI + sky;
        let ground = multiply(self.ground_albedo, ground_light);
        sky * AMBIENT_SKY_WEIGHT + ground * (1.0 - AMBIENT_SKY_WEIGHT)
    }
}

/// The Rayleigh phase function of the cosine of the scattering angle.
fn rayleigh_phase(mu: f32) -> f32 {
    3.0 / (16.0 * std::f32::consts::PI) * (1.0 + mu * mu)
}

/// The Cornette-Shanks Mie phase function.
fn mie_phase(mu: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denominator = 1.0 + g2 - 2.0 * g * mu;
    3.0 / (8.0 * std::f32::consts::PI) * (1.0 - g2) * (1.0 + mu * mu)
        / ((2.0 + g2) * denominator * denominator.sqrt())
}
