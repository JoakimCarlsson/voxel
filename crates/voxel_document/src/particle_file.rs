//! The `.particles` file: an authored particle effect.

use voxel_math::Vec3;

use crate::guid::Guid;
use crate::json::{self, Value};
use crate::property::{AssetReference, Color};
use crate::property_json::{
    read_asset_reference, read_color, read_numbers, read_vec3, write_asset_reference, write_color,
    write_vec3,
};

/// The version every particle effect file is written at and read at.
pub const PARTICLE_FORMAT_VERSION: u32 = 1;
/// The format name stored in a particle effect file.
const FORMAT: &str = "voxel.particles";
/// The most particles an effect may emit at once.
pub const MAX_AMOUNT: u32 = 65536;
/// The most particles a sub emitter may emit at once.
pub const SUB_EMITTER_MAX_AMOUNT: u32 = 1024;
/// The longest side of a field in metres.
pub const FIELD_MAX_EXTENT: f32 = 256.0;
/// The greatest density of a field.
pub const FIELD_MAX_DENSITY: f32 = 1024.0;
/// The most points a curve may have.
pub const CURVE_MAX_POINTS: usize = 32;
/// The most stops a gradient may have.
pub const GRADIENT_MAX_STOPS: usize = 16;
/// The number of randomised parameters.
pub const PARAMETER_COUNT: usize = 12;

/// Defines an enumeration with its serialised keys.
macro_rules! keyed_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident = $key:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        #[repr(u8)]
        pub enum $name {
            $(
                $(#[$vmeta])*
                $variant,
            )+
        }

        impl $name {
            /// Every value with its serialised key, in declaration order.
            const KEYS: &'static [(Self, &'static str)] = &[$((Self::$variant, $key)),+];

            /// The serialised key.
            pub fn key(self) -> &'static str {
                Self::KEYS
                    .iter()
                    .find(|(value, _)| *value == self)
                    .map_or(Self::KEYS[0].1, |(_, key)| key)
            }

            /// The value a key names.
            pub fn from_key(key: &str) -> Option<Self> {
                Self::KEYS
                    .iter()
                    .find(|(_, candidate)| *candidate == key)
                    .map(|(value, _)| *value)
            }

            /// The value a wire code names.
            pub fn from_code(code: u8) -> Option<Self> {
                Self::KEYS
                    .iter()
                    .map(|(value, _)| *value)
                    .find(|value| *value as u8 == code)
            }
        }
    };
}

keyed_enum! {
    /// The volume particles are born in.
    EmissionShape {
        /// A single point.
        #[default]
        Point = "point",
        /// The inside of a sphere.
        Sphere = "sphere",
        /// The surface of a sphere.
        SphereSurface = "sphere_surface",
        /// A box.
        Box = "box",
        /// A ring.
        Ring = "ring",
    }
}

keyed_enum! {
    /// What happens when a particle hits something.
    CollisionMode {
        /// Particles pass through.
        #[default]
        Disabled = "disabled",
        /// Particles bounce.
        Rigid = "rigid",
        /// Particles disappear.
        HideOnContact = "hide_on_contact",
    }
}

keyed_enum! {
    /// When a sub emitter fires.
    SubEmitterMode {
        /// Never.
        #[default]
        Disabled = "disabled",
        /// Continuously.
        Constant = "constant",
        /// When a particle dies.
        AtEnd = "at_end",
        /// When a particle collides.
        AtCollision = "at_collision",
    }
}

keyed_enum! {
    /// The image a particle is drawn with.
    Sprite {
        /// A soft blob.
        #[default]
        Soft = "soft",
        /// A hard disc.
        Disc = "disc",
        /// A smoke puff.
        Smoke = "smoke",
        /// A cube.
        Cube = "cube",
        /// A streak.
        Streak = "streak",
        /// A ring.
        Ring = "ring",
        /// A ragged tongue of flame.
        Flame = "flame",
    }
}

keyed_enum! {
    /// How a particle faces the camera.
    Billboard {
        /// Towards the camera.
        #[default]
        Camera = "camera",
        /// Along its velocity.
        Velocity = "velocity",
        /// Flat.
        Horizontal = "horizontal",
    }
}

keyed_enum! {
    /// How a particle is lit.
    Shading {
        /// Not lit.
        #[default]
        Unlit = "unlit",
        /// Lit.
        Lit = "lit",
        /// As a volume.
        Volumetric = "volumetric",
        /// Analytically.
        Analytic = "analytic",
    }
}

keyed_enum! {
    /// The render layer of a particle.
    Layer {
        /// With the scene.
        #[default]
        Scene = "scene",
        /// Sharp, after the scene.
        Sharp = "sharp",
    }
}

keyed_enum! {
    /// What a field does under cover.
    FieldCover {
        /// Ignores cover.
        Ignore = "ignore",
        /// Stops under cover.
        #[default]
        Stop = "stop",
    }
}

keyed_enum! {
    /// How particles blend with the scene.
    Blend {
        /// Alpha blending.
        #[default]
        Alpha = "alpha",
        /// Additive blending.
        Additive = "additive",
    }
}

keyed_enum! {
    /// How a curve is interpolated.
    CurveInterpolation {
        /// A straight line.
        #[default]
        Linear = "linear",
        /// A smoothstep.
        Smooth = "smooth",
    }
}

/// The key of every randomised parameter, in the order of the parameter array.
pub const PARAMETER_KEYS: [&str; PARAMETER_COUNT] = [
    "initial_velocity",
    "angular_velocity",
    "orbit_velocity",
    "radial_velocity",
    "linear_acceleration",
    "radial_acceleration",
    "tangential_acceleration",
    "damping",
    "angle",
    "scale",
    "hue_variation",
    "turbulence_influence",
];

/// The index of the initial velocity parameter.
const INITIAL_VELOCITY: usize = 0;
/// The index of the scale parameter.
const SCALE: usize = 9;

/// A point of a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurvePoint {
    /// The position along the lifetime.
    pub offset: f32,
    /// The value there.
    pub value: f32,
}

/// A curve over the lifetime of a particle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    /// How points are interpolated.
    pub interpolation: CurveInterpolation,
    /// The points sorted by offset.
    pub points: Vec<CurvePoint>,
}

/// A colour with an alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleColor {
    /// The colour.
    pub color: Color,
    /// The opacity.
    pub alpha: f32,
}

/// A stop of a gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    /// The position along the lifetime.
    pub offset: f32,
    /// The value there.
    pub value: ParticleColor,
}

/// A colour gradient over the lifetime of a particle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gradient {
    /// The stops sorted by offset.
    pub stops: Vec<GradientStop>,
}

/// A randomised parameter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parameter {
    /// The least value.
    pub minimum: f32,
    /// The greatest value.
    pub maximum: f32,
    /// How the value changes over the lifetime.
    pub curve: Curve,
}

/// The emission volume.
#[derive(Clone, Debug, PartialEq)]
pub struct Emission {
    /// The shape.
    pub shape: EmissionShape,
    /// The offset of the volume.
    pub offset: Vec3,
    /// The radius of a sphere.
    pub sphere_radius: f32,
    /// The extents of a box.
    pub box_extents: Vec3,
    /// The axis of a ring.
    pub ring_axis: Vec3,
    /// The radius of a ring.
    pub ring_radius: f32,
    /// The inner radius of a ring.
    pub ring_inner_radius: f32,
    /// The height of a ring.
    pub ring_height: f32,
}

impl Default for Emission {
    /// A point.
    fn default() -> Self {
        Self {
            shape: EmissionShape::Point,
            offset: Vec3::default(),
            sphere_radius: 1.0,
            box_extents: Vec3::new(1.0, 1.0, 1.0),
            ring_axis: Vec3::new(0.0, 1.0, 0.0),
            ring_radius: 1.0,
            ring_inner_radius: 0.0,
            ring_height: 0.0,
        }
    }
}

/// Turbulence.
#[derive(Clone, Debug, PartialEq)]
pub struct Turbulence {
    /// Whether it is on.
    pub enabled: bool,
    /// The strength.
    pub strength: f32,
    /// The scale.
    pub scale: f32,
    /// The speed it moves at.
    pub speed: Vec3,
    /// The random variation of the speed.
    pub speed_random: f32,
}

impl Default for Turbulence {
    /// Off, with the engine's default shape.
    fn default() -> Self {
        Self {
            enabled: false,
            strength: 1.0,
            scale: 4.0,
            speed: Vec3::new(0.0, 0.5, 0.0),
            speed_random: 0.2,
        }
    }
}

/// Collision.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Collision {
    /// What happens on contact.
    pub mode: CollisionMode,
    /// The friction.
    pub friction: f32,
    /// The bounce.
    pub bounce: f32,
    /// Whether the particle size counts.
    pub use_scale: bool,
}

/// The sub emitter.
#[derive(Clone, Debug, PartialEq)]
pub struct SubEmitter {
    /// When it fires.
    pub mode: SubEmitterMode,
    /// The effect it emits.
    pub effect: AssetReference,
    /// How often it fires under constant mode.
    pub frequency: f32,
    /// How many particles it emits.
    pub amount: u32,
    /// Whether it inherits the velocity.
    pub keep_velocity: bool,
}

impl Default for SubEmitter {
    /// Disabled, emitting one particle.
    fn default() -> Self {
        Self {
            mode: SubEmitterMode::Disabled,
            effect: AssetReference::default(),
            frequency: 4.0,
            amount: 1,
            keep_velocity: false,
        }
    }
}

/// How particles are drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Draw {
    /// The image.
    pub sprite: Sprite,
    /// How it faces the camera.
    pub billboard: Billboard,
    /// How it is lit.
    pub shading: Shading,
    /// How it blends.
    pub blend: Blend,
    /// The render layer.
    pub layer: Layer,
    /// The size.
    pub size: f32,
    /// The brightness.
    pub energy: f32,
    /// The emission.
    pub emission: f32,
    /// The stretch along the velocity.
    pub velocity_stretch: f32,
    /// The distance over which it fades near surfaces.
    pub soft_distance: f32,
    /// The density.
    pub density: f32,
    /// The share of ambient light.
    pub ambient_share: f32,
    /// The scattering anisotropy.
    pub scatter_anisotropy: f32,
    /// The scattering floor.
    pub scatter_floor: f32,
    /// Whether it shadows itself.
    pub self_shadow: bool,
    /// Whether it receives shadows.
    pub receive_shadows: bool,
    /// Whether it casts shadows.
    pub cast_shadows: bool,
}

impl Default for Draw {
    /// A soft, unlit sprite.
    fn default() -> Self {
        Self {
            sprite: Sprite::Soft,
            billboard: Billboard::Camera,
            shading: Shading::Unlit,
            blend: Blend::Alpha,
            layer: Layer::Scene,
            size: 0.25,
            energy: 1.0,
            emission: 0.0,
            velocity_stretch: 0.0,
            soft_distance: 0.25,
            density: 4.0,
            ambient_share: 0.6,
            scatter_anisotropy: 0.7,
            scatter_floor: 0.1,
            self_shadow: true,
            receive_shadows: true,
            cast_shadows: true,
        }
    }
}

/// A stateless field of particles.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Whether the field is on.
    pub enabled: bool,
    /// The extents of the field.
    pub extents: Vec3,
    /// The density.
    pub density: f32,
    /// The velocity.
    pub velocity: Vec3,
    /// The random variation of speed.
    pub speed_random: f32,
    /// The random variation of size.
    pub size_random: f32,
    /// The sway.
    pub sway: Vec3,
    /// The sway frequency.
    pub sway_frequency: f32,
    /// The twinkle.
    pub twinkle: f32,
    /// The twinkle rate.
    pub twinkle_rate: f32,
    /// The opacity.
    pub alpha: f32,
    /// The fade at the edges.
    pub edge_fade: f32,
    /// Where the fade near the camera starts.
    pub near_fade_start: f32,
    /// Where the fade near the camera ends.
    pub near_fade_end: f32,
    /// The least size in pixels.
    pub minimum_pixels: f32,
    /// What happens under cover.
    pub cover: FieldCover,
    /// The share of particles that make an impact.
    pub impact_ratio: f32,
}

impl Default for Field {
    /// A disabled field of falling particles.
    fn default() -> Self {
        Self {
            enabled: false,
            extents: Vec3::new(40.0, 32.0, 40.0),
            density: 1.0,
            velocity: Vec3::new(0.0, -9.0, 0.0),
            speed_random: 0.15,
            size_random: 0.0,
            sway: Vec3::default(),
            sway_frequency: 1.0,
            twinkle: 0.0,
            twinkle_rate: 1.0,
            alpha: 1.0,
            edge_fade: 0.3,
            near_fade_start: 0.3,
            near_fade_end: 1.2,
            minimum_pixels: 1.4,
            cover: FieldCover::Stop,
            impact_ratio: 0.1,
        }
    }
}

/// Gas behaviour.
#[derive(Clone, Debug, PartialEq)]
pub struct Gas {
    /// Whether it is on.
    pub enabled: bool,
    /// The spacing of the cells.
    pub spacing: f32,
    /// The pressure.
    pub pressure: f32,
    /// The viscosity.
    pub viscosity: f32,
    /// The stirring.
    pub stir: f32,
}

impl Default for Gas {
    /// Off, with the engine's default behaviour.
    fn default() -> Self {
        Self {
            enabled: false,
            spacing: 0.8,
            pressure: 1.5,
            viscosity: 0.5,
            stir: 1.0,
        }
    }
}

/// A light that follows the effect.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    /// Whether it is on.
    pub enabled: bool,
    /// The colour.
    pub color: Color,
    /// The brightness.
    pub energy: f32,
    /// The range.
    pub range: f32,
    /// The size.
    pub size: f32,
    /// The flicker.
    pub flicker: f32,
    /// Whether it casts shadows.
    pub shadow: bool,
}

impl Default for Light {
    /// Off, warm.
    fn default() -> Self {
        Self {
            enabled: false,
            color: Color::new(1.0, 0.6, 0.3),
            energy: 2.0,
            range: 4.0,
            size: 0.1,
            flicker: 0.0,
            shadow: true,
        }
    }
}

/// An authored particle effect.
#[derive(Clone, Debug, PartialEq)]
pub struct ParticleEffect {
    /// The asset identity from the sidecar.
    pub id: Guid,
    /// How many particles live at once.
    pub amount: u32,
    /// The lifetime in seconds.
    pub lifetime: f32,
    /// Whether the effect plays once.
    pub one_shot: bool,
    /// The seconds to simulate before the first frame.
    pub preprocess: f32,
    /// How much of the amount is emitted at once.
    pub explosiveness: f32,
    /// The randomness of the emission times.
    pub randomness: f32,
    /// The randomness of the lifetimes.
    pub lifetime_randomness: f32,
    /// Whether particles move with the emitter.
    pub local_coords: bool,
    /// The emission volume.
    pub emission: Emission,
    /// The direction particles are emitted along.
    pub direction: Vec3,
    /// The spread in degrees.
    pub spread_degrees: f32,
    /// The flatness of the spread.
    pub flatness: f32,
    /// The share of the emitter's velocity particles inherit.
    pub inherit_velocity: f32,
    /// The gravity.
    pub gravity: Vec3,
    /// The influence of wind.
    pub wind_influence: f32,
    /// The randomised parameters, in the order of [`PARAMETER_KEYS`].
    pub parameters: [Parameter; PARAMETER_COUNT],
    /// The colour.
    pub color: Color,
    /// The colour over the lifetime.
    pub color_ramp: Gradient,
    /// The colour at birth.
    pub color_initial_ramp: Gradient,
    /// The opacity over the lifetime.
    pub alpha_curve: Curve,
    /// The turbulence.
    pub turbulence: Turbulence,
    /// The collision.
    pub collision: Collision,
    /// The gas behaviour.
    pub gas: Gas,
    /// The sub emitter.
    pub sub_emitter: SubEmitter,
    /// How particles are drawn.
    pub draw: Draw,
    /// The field.
    pub field: Field,
    /// The light.
    pub light: Light,
}

impl Default for ParticleEffect {
    /// A sixteen particle effect with the engine's default look.
    fn default() -> Self {
        let mut parameters: [Parameter; PARAMETER_COUNT] = Default::default();
        for index in [SCALE, INITIAL_VELOCITY] {
            parameters[index] = Parameter {
                minimum: 1.0,
                maximum: 1.0,
                curve: Curve::default(),
            };
        }
        Self {
            id: Guid::NONE,
            amount: 16,
            lifetime: 1.0,
            one_shot: false,
            preprocess: 0.0,
            explosiveness: 0.0,
            randomness: 0.0,
            lifetime_randomness: 0.0,
            local_coords: false,
            emission: Emission::default(),
            direction: Vec3::new(0.0, 1.0, 0.0),
            spread_degrees: 45.0,
            flatness: 0.0,
            inherit_velocity: 0.0,
            gravity: Vec3::new(0.0, -9.8, 0.0),
            wind_influence: 0.0,
            parameters,
            color: Color::default(),
            color_ramp: Gradient::default(),
            color_initial_ramp: Gradient::default(),
            alpha_curve: Curve::default(),
            turbulence: Turbulence::default(),
            collision: Collision::default(),
            gas: Gas::default(),
            sub_emitter: SubEmitter::default(),
            draw: Draw::default(),
            field: Field::default(),
            light: Light::default(),
        }
    }
}

/// Reads an enumeration stored as a key; `fallback` when the field is absent.
fn read_enum<T>(
    source: &Value,
    field: &str,
    fallback: T,
    from_key: impl Fn(&str) -> Option<T>,
) -> Result<T, String> {
    let Some(value) = source.find(field) else {
        return Ok(fallback);
    };
    let text = value.as_str().unwrap_or("");
    from_key(text).ok_or_else(|| format!("unknown {field} \"{text}\""))
}

/// Reads a non-negative count: negative or non-numeric values give zero and
/// values above the limit give the limit plus one, so validation can reject them.
fn count_of(source: &Value, field: &str, fallback: u32, limit: u32) -> u32 {
    let value = source.number_or(field, f64::from(fallback));
    if value.is_nan() || value < 0.0 {
        return 0;
    }
    value.min(f64::from(limit) + 1.0) as u32
}

/// Reads a float field.
fn float_of(source: &Value, key: &str, fallback: f32) -> f32 {
    source.number_or(key, f64::from(fallback)) as f32
}

/// Reads a vector field; `fallback` when it is absent.
fn vec3_of(source: &Value, key: &str, fallback: Vec3) -> Result<Vec3, String> {
    source
        .find(key)
        .map_or(Ok(fallback), |value| read_vec3(Some(value)))
}

/// Writes a float.
fn number(value: f32) -> Value {
    Value::Number(f64::from(value))
}

/// Orders by position, keeping the order of equal ones.
fn by_offset(left: f32, right: f32) -> std::cmp::Ordering {
    left.partial_cmp(&right)
        .unwrap_or(std::cmp::Ordering::Equal)
}

/// Writes a curve.
fn write_curve(curve: &Curve) -> Value {
    let points = curve
        .points
        .iter()
        .map(|point| Value::Array(vec![number(point.offset), number(point.value)]))
        .collect();
    let mut result = Value::object();
    result.set("interpolation", Value::text(curve.interpolation.key()));
    result.set("points", Value::Array(points));
    result
}

/// Reads a curve and sorts its points by offset.
fn read_curve(source: Option<&Value>) -> Result<Curve, String> {
    let mut curve = Curve::default();
    let Some(source) = source.filter(|found| matches!(found, Value::Object(_))) else {
        return Ok(curve);
    };
    curve.interpolation = read_enum(
        source,
        "interpolation",
        CurveInterpolation::Linear,
        CurveInterpolation::from_key,
    )?;
    if let Some(points) = source.find("points").filter(|found| found.is_array()) {
        for row in points.items() {
            let [offset, value] = read_numbers::<2>(Some(row))?;
            curve.points.push(CurvePoint { offset, value });
        }
    }
    curve
        .points
        .sort_by(|left, right| by_offset(left.offset, right.offset));
    Ok(curve)
}

/// Writes a gradient.
fn write_gradient(gradient: &Gradient) -> Value {
    Value::Array(
        gradient
            .stops
            .iter()
            .map(|stop| {
                let mut row = Value::object();
                row.set("offset", number(stop.offset));
                row.set("color", write_color(stop.value.color));
                row.set("alpha", number(stop.value.alpha));
                row
            })
            .collect(),
    )
}

/// Reads a gradient and sorts its stops by offset.
fn read_gradient(source: Option<&Value>) -> Result<Gradient, String> {
    let mut gradient = Gradient::default();
    let Some(source) = source.filter(|found| found.is_array()) else {
        return Ok(gradient);
    };
    for row in source.items() {
        gradient.stops.push(GradientStop {
            offset: float_of(row, "offset", 0.0),
            value: ParticleColor {
                color: read_color(row.find("color"))?,
                alpha: float_of(row, "alpha", 1.0),
            },
        });
    }
    gradient
        .stops
        .sort_by(|left, right| by_offset(left.offset, right.offset));
    Ok(gradient)
}

/// Writes a randomised parameter.
fn write_parameter(parameter: &Parameter) -> Value {
    let mut result = Value::object();
    result.set("minimum", number(parameter.minimum));
    result.set("maximum", number(parameter.maximum));
    result.set("curve", write_curve(&parameter.curve));
    result
}

/// Reads a randomised parameter; `base` when the source is absent.
fn read_parameter(source: Option<&Value>, base: &Parameter) -> Result<Parameter, String> {
    let Some(source) = source.filter(|found| matches!(found, Value::Object(_))) else {
        return Ok(base.clone());
    };
    Ok(Parameter {
        minimum: float_of(source, "minimum", base.minimum),
        maximum: float_of(source, "maximum", base.maximum),
        curve: read_curve(source.find("curve"))?,
    })
}

/// Writes the emission volume.
fn write_emission(emission: &Emission) -> Value {
    let mut result = Value::object();
    result.set("shape", Value::text(emission.shape.key()));
    result.set("offset", write_vec3(emission.offset));
    result.set("sphere_radius", number(emission.sphere_radius));
    result.set("box_extents", write_vec3(emission.box_extents));
    result.set("ring_axis", write_vec3(emission.ring_axis));
    result.set("ring_radius", number(emission.ring_radius));
    result.set("ring_inner_radius", number(emission.ring_inner_radius));
    result.set("ring_height", number(emission.ring_height));
    result
}

/// Reads the emission volume.
fn read_emission(source: Option<&Value>) -> Result<Emission, String> {
    let mut emission = Emission::default();
    let Some(source) = source else {
        return Ok(emission);
    };
    emission.shape = read_enum(
        source,
        "shape",
        EmissionShape::Point,
        EmissionShape::from_key,
    )?;
    emission.offset = vec3_of(source, "offset", emission.offset)?;
    emission.sphere_radius = float_of(source, "sphere_radius", emission.sphere_radius);
    emission.box_extents = vec3_of(source, "box_extents", emission.box_extents)?;
    emission.ring_axis = vec3_of(source, "ring_axis", emission.ring_axis)?;
    emission.ring_radius = float_of(source, "ring_radius", emission.ring_radius);
    emission.ring_inner_radius = float_of(source, "ring_inner_radius", emission.ring_inner_radius);
    emission.ring_height = float_of(source, "ring_height", emission.ring_height);
    Ok(emission)
}

/// Writes turbulence.
fn write_turbulence(turbulence: &Turbulence) -> Value {
    let mut result = Value::object();
    result.set("enabled", Value::Bool(turbulence.enabled));
    result.set("strength", number(turbulence.strength));
    result.set("scale", number(turbulence.scale));
    result.set("speed", write_vec3(turbulence.speed));
    result.set("speed_random", number(turbulence.speed_random));
    result
}

/// Reads turbulence.
fn read_turbulence(source: Option<&Value>) -> Result<Turbulence, String> {
    let mut turbulence = Turbulence::default();
    let Some(source) = source else {
        return Ok(turbulence);
    };
    turbulence.enabled = source.bool_or("enabled", false);
    turbulence.strength = float_of(source, "strength", turbulence.strength);
    turbulence.scale = float_of(source, "scale", turbulence.scale);
    turbulence.speed = vec3_of(source, "speed", turbulence.speed)?;
    turbulence.speed_random = float_of(source, "speed_random", turbulence.speed_random);
    Ok(turbulence)
}

/// Writes collision.
fn write_collision(collision: &Collision) -> Value {
    let mut result = Value::object();
    result.set("mode", Value::text(collision.mode.key()));
    result.set("friction", number(collision.friction));
    result.set("bounce", number(collision.bounce));
    result.set("use_scale", Value::Bool(collision.use_scale));
    result
}

/// Reads collision.
fn read_collision(source: Option<&Value>) -> Result<Collision, String> {
    let mut collision = Collision::default();
    let Some(source) = source else {
        return Ok(collision);
    };
    collision.mode = read_enum(
        source,
        "mode",
        CollisionMode::Disabled,
        CollisionMode::from_key,
    )?;
    collision.friction = float_of(source, "friction", collision.friction);
    collision.bounce = float_of(source, "bounce", collision.bounce);
    collision.use_scale = source.bool_or("use_scale", false);
    Ok(collision)
}

/// Writes the sub emitter.
fn write_sub_emitter(sub_emitter: &SubEmitter) -> Value {
    let mut result = Value::object();
    result.set("mode", Value::text(sub_emitter.mode.key()));
    result.set("effect", write_asset_reference(&sub_emitter.effect));
    result.set("frequency", number(sub_emitter.frequency));
    result.set("amount", Value::Number(f64::from(sub_emitter.amount)));
    result.set("keep_velocity", Value::Bool(sub_emitter.keep_velocity));
    result
}

/// Reads the sub emitter; an amount over the limit is kept so validation reports it.
fn read_sub_emitter(source: Option<&Value>) -> Result<SubEmitter, String> {
    let mut sub_emitter = SubEmitter::default();
    let Some(source) = source else {
        return Ok(sub_emitter);
    };
    sub_emitter.mode = read_enum(
        source,
        "mode",
        SubEmitterMode::Disabled,
        SubEmitterMode::from_key,
    )?;
    sub_emitter.effect = read_asset_reference(source.find("effect"))?;
    sub_emitter.frequency = float_of(source, "frequency", sub_emitter.frequency);
    sub_emitter.amount = count_of(source, "amount", 1, SUB_EMITTER_MAX_AMOUNT);
    sub_emitter.keep_velocity = source.bool_or("keep_velocity", false);
    Ok(sub_emitter)
}

/// Writes the drawing settings.
fn write_draw(draw: &Draw) -> Value {
    let mut result = Value::object();
    result.set("sprite", Value::text(draw.sprite.key()));
    result.set("billboard", Value::text(draw.billboard.key()));
    result.set("shading", Value::text(draw.shading.key()));
    result.set("blend", Value::text(draw.blend.key()));
    result.set("layer", Value::text(draw.layer.key()));
    result.set("size", number(draw.size));
    result.set("energy", number(draw.energy));
    result.set("emission", number(draw.emission));
    result.set("velocity_stretch", number(draw.velocity_stretch));
    result.set("soft_distance", number(draw.soft_distance));
    result.set("density", number(draw.density));
    result.set("ambient_share", number(draw.ambient_share));
    result.set("scatter_anisotropy", number(draw.scatter_anisotropy));
    result.set("scatter_floor", number(draw.scatter_floor));
    result.set("self_shadow", Value::Bool(draw.self_shadow));
    result.set("receive_shadows", Value::Bool(draw.receive_shadows));
    result.set("cast_shadows", Value::Bool(draw.cast_shadows));
    result
}

/// Reads the drawing settings.
fn read_draw(source: Option<&Value>) -> Result<Draw, String> {
    let mut draw = Draw::default();
    let Some(source) = source else {
        return Ok(draw);
    };
    draw.sprite = read_enum(source, "sprite", Sprite::Soft, Sprite::from_key)?;
    draw.billboard = read_enum(source, "billboard", Billboard::Camera, Billboard::from_key)?;
    draw.shading = read_enum(source, "shading", Shading::Unlit, Shading::from_key)?;
    draw.blend = read_enum(source, "blend", Blend::Alpha, Blend::from_key)?;
    draw.layer = read_enum(source, "layer", Layer::Scene, Layer::from_key)?;
    draw.size = float_of(source, "size", draw.size);
    draw.energy = float_of(source, "energy", draw.energy);
    draw.emission = float_of(source, "emission", draw.emission);
    draw.velocity_stretch = float_of(source, "velocity_stretch", draw.velocity_stretch);
    draw.soft_distance = float_of(source, "soft_distance", draw.soft_distance);
    draw.density = float_of(source, "density", draw.density);
    draw.ambient_share = float_of(source, "ambient_share", draw.ambient_share);
    draw.scatter_anisotropy = float_of(source, "scatter_anisotropy", draw.scatter_anisotropy);
    draw.scatter_floor = float_of(source, "scatter_floor", draw.scatter_floor);
    draw.self_shadow = source.bool_or("self_shadow", draw.self_shadow);
    draw.receive_shadows = source.bool_or("receive_shadows", draw.receive_shadows);
    draw.cast_shadows = source.bool_or("cast_shadows", draw.cast_shadows);
    Ok(draw)
}

/// Writes the field settings.
fn write_field(field: &Field) -> Value {
    let mut result = Value::object();
    result.set("enabled", Value::Bool(field.enabled));
    result.set("extents", write_vec3(field.extents));
    result.set("density", number(field.density));
    result.set("velocity", write_vec3(field.velocity));
    result.set("speed_random", number(field.speed_random));
    result.set("size_random", number(field.size_random));
    result.set("sway", write_vec3(field.sway));
    result.set("sway_frequency", number(field.sway_frequency));
    result.set("twinkle", number(field.twinkle));
    result.set("twinkle_rate", number(field.twinkle_rate));
    result.set("alpha", number(field.alpha));
    result.set("edge_fade", number(field.edge_fade));
    result.set("near_fade_start", number(field.near_fade_start));
    result.set("near_fade_end", number(field.near_fade_end));
    result.set("minimum_pixels", number(field.minimum_pixels));
    result.set("cover", Value::text(field.cover.key()));
    result.set("impact_ratio", number(field.impact_ratio));
    result
}

/// Reads the field settings.
fn read_field(source: Option<&Value>) -> Result<Field, String> {
    let mut field = Field::default();
    let Some(source) = source else {
        return Ok(field);
    };
    field.enabled = source.bool_or("enabled", false);
    field.extents = vec3_of(source, "extents", field.extents)?;
    field.density = float_of(source, "density", field.density);
    field.velocity = vec3_of(source, "velocity", field.velocity)?;
    field.speed_random = float_of(source, "speed_random", field.speed_random);
    field.size_random = float_of(source, "size_random", field.size_random);
    field.sway = vec3_of(source, "sway", field.sway)?;
    field.sway_frequency = float_of(source, "sway_frequency", field.sway_frequency);
    field.twinkle = float_of(source, "twinkle", field.twinkle);
    field.twinkle_rate = float_of(source, "twinkle_rate", field.twinkle_rate);
    field.alpha = float_of(source, "alpha", field.alpha);
    field.edge_fade = float_of(source, "edge_fade", field.edge_fade);
    field.near_fade_start = float_of(source, "near_fade_start", field.near_fade_start);
    field.near_fade_end = float_of(source, "near_fade_end", field.near_fade_end);
    field.minimum_pixels = float_of(source, "minimum_pixels", field.minimum_pixels);
    field.cover = read_enum(source, "cover", FieldCover::Stop, FieldCover::from_key)?;
    field.impact_ratio = float_of(source, "impact_ratio", field.impact_ratio);
    Ok(field)
}

/// Writes the gas settings.
fn write_gas(gas: &Gas) -> Value {
    let mut result = Value::object();
    result.set("enabled", Value::Bool(gas.enabled));
    result.set("spacing", number(gas.spacing));
    result.set("pressure", number(gas.pressure));
    result.set("viscosity", number(gas.viscosity));
    result.set("stir", number(gas.stir));
    result
}

/// Reads the gas settings.
fn read_gas(source: Option<&Value>) -> Gas {
    let mut gas = Gas::default();
    let Some(source) = source else {
        return gas;
    };
    gas.enabled = source.bool_or("enabled", false);
    gas.spacing = float_of(source, "spacing", gas.spacing);
    gas.pressure = float_of(source, "pressure", gas.pressure);
    gas.viscosity = float_of(source, "viscosity", gas.viscosity);
    gas.stir = float_of(source, "stir", gas.stir);
    gas
}

/// Writes the light settings.
fn write_light(light: &Light) -> Value {
    let mut result = Value::object();
    result.set("enabled", Value::Bool(light.enabled));
    result.set("color", write_color(light.color));
    result.set("energy", number(light.energy));
    result.set("range", number(light.range));
    result.set("size", number(light.size));
    result.set("flicker", number(light.flicker));
    result.set("shadow", Value::Bool(light.shadow));
    result
}

/// Reads the light settings.
fn read_light(source: Option<&Value>) -> Result<Light, String> {
    let mut light = Light::default();
    let Some(source) = source else {
        return Ok(light);
    };
    light.enabled = source.bool_or("enabled", false);
    if let Some(color) = source.find("color") {
        light.color = read_color(Some(color))?;
    }
    light.energy = float_of(source, "energy", light.energy);
    light.range = float_of(source, "range", light.range);
    light.size = float_of(source, "size", light.size);
    light.flicker = float_of(source, "flicker", light.flicker);
    light.shadow = source.bool_or("shadow", light.shadow);
    Ok(light)
}

/// Serialises a particle effect file.
pub fn write_particle_text(effect: &ParticleEffect) -> String {
    let mut parameters = Value::object();
    for (key, parameter) in PARAMETER_KEYS.iter().zip(&effect.parameters) {
        parameters.set(*key, write_parameter(parameter));
    }
    let mut document = Value::object();
    document.set("format", Value::text(FORMAT));
    document.set(
        "format_version",
        Value::Number(f64::from(PARTICLE_FORMAT_VERSION)),
    );
    document.set("amount", Value::Number(f64::from(effect.amount)));
    document.set("lifetime", number(effect.lifetime));
    document.set("one_shot", Value::Bool(effect.one_shot));
    document.set("preprocess", number(effect.preprocess));
    document.set("explosiveness", number(effect.explosiveness));
    document.set("randomness", number(effect.randomness));
    document.set("lifetime_randomness", number(effect.lifetime_randomness));
    document.set("local_coords", Value::Bool(effect.local_coords));
    document.set("emission", write_emission(&effect.emission));
    document.set("direction", write_vec3(effect.direction));
    document.set("spread_degrees", number(effect.spread_degrees));
    document.set("flatness", number(effect.flatness));
    document.set("inherit_velocity", number(effect.inherit_velocity));
    document.set("gravity", write_vec3(effect.gravity));
    document.set("wind_influence", number(effect.wind_influence));
    document.set("parameters", parameters);
    document.set("color", write_color(effect.color));
    document.set("color_ramp", write_gradient(&effect.color_ramp));
    document.set(
        "color_initial_ramp",
        write_gradient(&effect.color_initial_ramp),
    );
    document.set("alpha_curve", write_curve(&effect.alpha_curve));
    document.set("turbulence", write_turbulence(&effect.turbulence));
    document.set("collision", write_collision(&effect.collision));
    document.set("gas", write_gas(&effect.gas));
    document.set("sub_emitter", write_sub_emitter(&effect.sub_emitter));
    document.set("draw", write_draw(&effect.draw));
    document.set("field", write_field(&effect.field));
    document.set("light", write_light(&effect.light));
    json::write(&document)
}

/// Parses a particle effect file; the identity is left unset.
pub fn read_particle_text(source: &str) -> Result<ParticleEffect, String> {
    let document = json::parse(source)?;
    let found = document.string_or_empty("format");
    if found != FORMAT {
        return Err(format!("not a {FORMAT} effect (found \"{found}\")"));
    }
    let version = document.number_or("format_version", 0.0) as u32;
    if version != PARTICLE_FORMAT_VERSION {
        return Err(format!(
            "{FORMAT} format version {version} is not supported; version {PARTICLE_FORMAT_VERSION} is required"
        ));
    }
    let mut effect = ParticleEffect::default();
    effect.amount = count_of(&document, "amount", effect.amount, MAX_AMOUNT);
    effect.lifetime = float_of(&document, "lifetime", effect.lifetime);
    effect.one_shot = document.bool_or("one_shot", false);
    effect.preprocess = float_of(&document, "preprocess", effect.preprocess);
    effect.explosiveness = float_of(&document, "explosiveness", effect.explosiveness);
    effect.randomness = float_of(&document, "randomness", effect.randomness);
    effect.lifetime_randomness =
        float_of(&document, "lifetime_randomness", effect.lifetime_randomness);
    effect.local_coords = document.bool_or("local_coords", false);
    effect.emission = read_emission(document.find("emission"))?;
    effect.direction = vec3_of(&document, "direction", effect.direction)?;
    effect.spread_degrees = float_of(&document, "spread_degrees", effect.spread_degrees);
    effect.flatness = float_of(&document, "flatness", effect.flatness);
    effect.inherit_velocity = float_of(&document, "inherit_velocity", effect.inherit_velocity);
    effect.gravity = vec3_of(&document, "gravity", effect.gravity)?;
    effect.wind_influence = float_of(&document, "wind_influence", effect.wind_influence);
    let parameters = document.find("parameters");
    for (index, key) in PARAMETER_KEYS.iter().enumerate() {
        let entry = parameters.and_then(|found| found.find(key));
        let base = effect.parameters[index].clone();
        effect.parameters[index] = read_parameter(entry, &base)?;
    }
    if let Some(color) = document.find("color") {
        effect.color = read_color(Some(color))?;
    }
    effect.color_ramp = read_gradient(document.find("color_ramp"))?;
    effect.color_initial_ramp = read_gradient(document.find("color_initial_ramp"))?;
    effect.alpha_curve = read_curve(document.find("alpha_curve"))?;
    effect.turbulence = read_turbulence(document.find("turbulence"))?;
    effect.collision = read_collision(document.find("collision"))?;
    effect.gas = read_gas(document.find("gas"));
    effect.sub_emitter = read_sub_emitter(document.find("sub_emitter"))?;
    effect.draw = read_draw(document.find("draw"))?;
    effect.field = read_field(document.find("field"))?;
    effect.light = read_light(document.find("light"))?;
    Ok(effect)
}

/// Whether a value lies in the closed interval.
fn inside(value: f32, low: f32, high: f32) -> bool {
    value >= low && value <= high
}

/// Whether a value lies in [0, 1].
fn fraction(value: f32) -> bool {
    inside(value, 0.0, 1.0)
}

/// Checks a curve's point count, offsets and values.
fn check_curve(curve: &Curve, name: &str, problems: &mut Vec<String>) {
    if curve.points.len() > CURVE_MAX_POINTS {
        problems.push(format!("{name} has more than {CURVE_MAX_POINTS} points"));
    }
    for point in &curve.points {
        if point.offset < 0.0 || point.offset > 1.0 {
            problems.push(format!("{name} has a point outside the lifetime [0, 1]"));
            return;
        }
        if !point.value.is_finite() {
            problems.push(format!("{name} has a non-finite value"));
            return;
        }
    }
}

/// Checks a gradient's stop count and offsets.
fn check_gradient(gradient: &Gradient, name: &str, problems: &mut Vec<String>) {
    if gradient.stops.len() > GRADIENT_MAX_STOPS {
        problems.push(format!("{name} has more than {GRADIENT_MAX_STOPS} stops"));
    }
    for stop in &gradient.stops {
        if stop.offset < 0.0 || stop.offset > 1.0 {
            problems.push(format!("{name} has a stop outside [0, 1]"));
            return;
        }
    }
}

/// The length of a vector as the engine computes it.
fn length(vector: Vec3) -> f32 {
    vector.length()
}

/// Checks the field settings; a disabled field is not checked.
fn check_field(effect: &ParticleEffect, problems: &mut Vec<String>) {
    let field = &effect.field;
    if !field.enabled {
        return;
    }
    if [field.extents.x, field.extents.y, field.extents.z]
        .iter()
        .any(|extent| !inside(*extent, 1.0, FIELD_MAX_EXTENT))
    {
        problems.push(format!(
            "field extents must lie in [1, {}]",
            FIELD_MAX_EXTENT as i32
        ));
    }
    if field.density.is_nan() || field.density <= 0.0 || field.density > FIELD_MAX_DENSITY {
        problems.push(format!(
            "field density must lie in (0, {}]",
            FIELD_MAX_DENSITY as i32
        ));
    }
    for (name, value) in [
        ("field speed_random", field.speed_random),
        ("field size_random", field.size_random),
        ("field twinkle", field.twinkle),
        ("field alpha", field.alpha),
        ("field edge_fade", field.edge_fade),
        ("field impact_ratio", field.impact_ratio),
    ] {
        if !fraction(value) {
            problems.push(format!("{name} must lie in [0, 1]"));
        }
    }
    if field.sway_frequency < 0.0
        || field.twinkle_rate < 0.0
        || field.minimum_pixels < 0.0
        || field.near_fade_start < 0.0
        || field.near_fade_end < field.near_fade_start
    {
        problems.push(
            "field frequencies, pixel width and near fade must not be negative and the near fade must end after it starts"
                .to_owned(),
        );
    }
    if field.sway.x < 0.0 || field.sway.y < 0.0 || field.sway.z < 0.0 {
        problems.push("field sway must not be negative".to_owned());
    }
    if length(field.velocity).is_nan() || length(field.velocity) >= 200.0 {
        problems.push("field velocity must stay under 200 m/s".to_owned());
    }
}

/// The problems of a particle effect, each as a sentence.
pub fn validate_particle(effect: &ParticleEffect) -> Vec<String> {
    let mut problems = Vec::new();
    if effect.amount == 0 {
        problems.push("amount must be at least 1".to_owned());
    }
    if effect.amount > MAX_AMOUNT {
        problems.push(format!("amount exceeds {MAX_AMOUNT}"));
    }
    if effect.lifetime.is_nan() || effect.lifetime <= 0.0 {
        problems.push("lifetime must be positive".to_owned());
    }
    if effect.preprocess < 0.0 {
        problems.push("preprocess must not be negative".to_owned());
    }
    for (name, value) in [
        ("explosiveness", effect.explosiveness),
        ("randomness", effect.randomness),
        ("lifetime_randomness", effect.lifetime_randomness),
        ("flatness", effect.flatness),
    ] {
        if !fraction(value) {
            problems.push(format!("{name} must lie in [0, 1]"));
        }
    }
    if !(effect.spread_degrees >= 0.0 && effect.spread_degrees <= 180.0) {
        problems.push("spread_degrees must lie in [0, 180]".to_owned());
    }
    if length(effect.direction) <= 0.0 {
        problems.push("direction must not be zero".to_owned());
    }
    for (key, parameter) in PARAMETER_KEYS.iter().zip(&effect.parameters) {
        if parameter.maximum.is_nan()
            || parameter.minimum.is_nan()
            || parameter.maximum < parameter.minimum
        {
            problems.push(format!("{key} has a maximum below its minimum"));
        }
        check_curve(&parameter.curve, key, &mut problems);
    }
    check_curve(&effect.alpha_curve, "alpha_curve", &mut problems);
    check_gradient(&effect.color_ramp, "color_ramp", &mut problems);
    check_gradient(
        &effect.color_initial_ramp,
        "color_initial_ramp",
        &mut problems,
    );
    let emission = &effect.emission;
    if emission.sphere_radius < 0.0
        || emission.ring_radius < 0.0
        || emission.ring_inner_radius < 0.0
        || emission.ring_height < 0.0
    {
        problems.push("emission sizes must not be negative".to_owned());
    }
    if emission.ring_inner_radius > emission.ring_radius {
        problems.push("ring_inner_radius exceeds ring_radius".to_owned());
    }
    if emission.shape == EmissionShape::Ring && length(emission.ring_axis) <= 0.0 {
        problems.push("ring_axis must not be zero".to_owned());
    }
    if effect.turbulence.enabled && effect.turbulence.scale <= 0.0 {
        problems.push("turbulence scale must be positive".to_owned());
    }
    if !fraction(effect.collision.friction) {
        problems.push("collision friction must lie in [0, 1]".to_owned());
    }
    if !fraction(effect.collision.bounce) {
        problems.push("collision bounce must lie in [0, 1]".to_owned());
    }
    let sub = &effect.sub_emitter;
    if sub.mode != SubEmitterMode::Disabled {
        if !sub.effect.asset.valid() {
            problems.push("the sub emitter references no effect".to_owned());
        } else if effect.id.valid() && sub.effect.asset == effect.id {
            problems.push("the sub emitter references this effect".to_owned());
        }
        if sub.amount == 0 || sub.amount > SUB_EMITTER_MAX_AMOUNT {
            problems.push(format!(
                "the sub emitter amount must lie in [1, {SUB_EMITTER_MAX_AMOUNT}]"
            ));
        }
        if sub.mode == SubEmitterMode::Constant && sub.frequency <= 0.0 {
            problems.push("the sub emitter frequency must be positive".to_owned());
        }
        if sub.mode == SubEmitterMode::AtCollision
            && !effect.field.enabled
            && effect.collision.mode == CollisionMode::Disabled
        {
            problems
                .push("the sub emitter fires on collision but collision is disabled".to_owned());
        }
    }
    if effect.draw.size <= 0.0 {
        problems.push("draw size must be positive".to_owned());
    }
    if effect.draw.energy < 0.0
        || effect.draw.emission < 0.0
        || effect.draw.density < 0.0
        || effect.draw.soft_distance < 0.0
        || effect.draw.velocity_stretch < 0.0
    {
        problems.push("draw values must not be negative".to_owned());
    }
    if effect.draw.ambient_share < 0.0 || effect.draw.scatter_floor < 0.0 {
        problems.push("draw lighting values must not be negative".to_owned());
    }
    if !inside(effect.draw.scatter_anisotropy, 0.0, 0.99) {
        problems.push("scatter_anisotropy must lie in [0, 0.99]".to_owned());
    }
    check_field(effect, &mut problems);
    let gas = &effect.gas;
    if gas.enabled {
        if gas.spacing.is_nan() || gas.spacing <= 0.0 || gas.pressure.is_nan() || gas.pressure < 0.0
        {
            problems.push("gas needs a positive spacing and a non-negative pressure".to_owned());
        }
        if !fraction(gas.viscosity) || !fraction(gas.stir) {
            problems.push("gas viscosity and stir must lie in [0, 1]".to_owned());
        }
    }
    let light = &effect.light;
    if light.enabled {
        if light.energy.is_nan()
            || light.energy < 0.0
            || light.range.is_nan()
            || light.range <= 0.0
            || light.size.is_nan()
            || light.size < 0.0
        {
            problems.push(
                "the light needs a positive range and non-negative energy and size".to_owned(),
            );
        }
        if !fraction(light.flicker) {
            problems.push("light flicker must lie in [0, 1]".to_owned());
        }
    }
    problems
}
