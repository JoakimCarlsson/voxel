//! Particle fields: stateless volumes of particles that follow the viewer,
//! evaluated from a seed, an index and the carried motion of the field.

use voxel_document::Field;
use voxel_math::Vec3;

/// The period the field clock wraps at, in seconds.
pub const CLOCK_WRAP: f32 = 4096.0;
/// The number of field extents the travel wraps at.
pub const TRAVEL_CYCLES: f32 = 1024.0;
/// The number of steps per unit a particle speed factor is quantised to.
pub const SPEED_STEPS: f32 = 1024.0;
/// The ratio of the vertical sway rate to the horizontal one.
pub const SWAY_RATIO: f32 = 0.77;
/// The share of an impact candidate's period during which it is visible.
pub const IMPACT_DUTY: f32 = 0.25;
/// The height an impact is lifted above the cover it lands on.
pub const IMPACT_LIFT: f32 = 0.01;
/// The cover height that means nothing stands in a column.
pub const NO_COVER: f32 = -1.0e6;
/// Two pi, as the field wraps angles.
pub const TWO_PI: f32 = std::f32::consts::TAU;

/// The salt of the position stream.
const SALT_POSITION: u32 = 1;
/// The salt of the speed stream.
const SALT_SPEED: u32 = 4;
/// The salt of the sway phase stream.
const SALT_SWAY: u32 = 6;
/// The salt of the impact streams.
const SALT_IMPACT: u32 = 16;

/// The carried motion of a particle field between steps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FieldState {
    /// How far the field has fallen.
    pub travel: Vec3,
    /// How far the wind has moved it.
    pub drift: Vec3,
    /// The sway and twinkle phases.
    pub phase: Vec3,
    /// Seconds, wrapped at [`CLOCK_WRAP`].
    pub clock: f32,
}

/// The per frame inputs of evaluating a field: the viewer centred box, the seed
/// and the advanced field state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FieldFrame {
    /// The centre of the box, the viewer.
    pub center: Vec3,
    /// The seed of the field's random streams.
    pub seed: u32,
    /// The carried motion.
    pub state: FieldState,
}

/// The splash of one impact candidate: whether it is active, where it lands and
/// how far through its life it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FieldImpact {
    /// Whether the splash is visible.
    pub active: bool,
    /// Where it lands.
    pub position: Vec3,
    /// Progress through its life in `[0, 1)`.
    pub progress: f32,
}

/// Mixes the bits of `value` into a well distributed 32 bit hash.
pub const fn field_hash(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846c_a68b);
    value ^= value >> 16;
    value
}

/// Returns a deterministic value in `[0, 1)` for a particle from `seed`,
/// `index` and `salt`.
pub const fn field_unit(seed: u32, index: u32, salt: u32) -> f32 {
    let mixed = index
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(salt.wrapping_mul(0x85eb_ca6b))
        .wrapping_add(seed.wrapping_mul(0x27d4_eb2f));
    (field_hash(mixed) >> 8) as f32 / 16_777_216.0
}

/// Returns three independent unit values for a particle using the salts `salt`
/// to `salt + 2`.
pub const fn field_unit3(seed: u32, index: u32, salt: u32) -> Vec3 {
    Vec3::new(
        field_unit(seed, index, salt),
        field_unit(seed, index, salt + 1),
        field_unit(seed, index, salt + 2),
    )
}

/// Returns the per particle speed multiplier around 1, spread by the field's
/// speed randomness and quantised to fixed steps.
pub fn field_speed_factor(field: &Field, seed: u32, index: u32) -> f32 {
    let unit = field_unit(seed, index, SALT_SPEED);
    let factor = 1.0 + (field.speed_random * ((2.0 * unit) - 1.0));
    (factor * SPEED_STEPS).round() / SPEED_STEPS
}

/// Returns a particle's velocity: the field velocity scaled by its speed factor
/// plus `wind`.
pub fn field_velocity(field: &Field, wind: Vec3, seed: u32, index: u32) -> Vec3 {
    (field.velocity * field_speed_factor(field, seed, index)) + wind
}

/// Returns a particle's world position, its path through the field wrapped to
/// the box nearest the frame centre.
pub fn field_position(field: &Field, frame: &FieldFrame, index: u32) -> Vec3 {
    let unit = field_unit3(frame.seed, index, SALT_POSITION);
    let speed = field_speed_factor(field, frame.seed, index);
    let phases = field_unit3(frame.seed, index, SALT_SWAY) * TWO_PI;
    let state = &frame.state;
    let sway = Vec3::new(
        field.sway.x * (state.phase.x + phases.x).sin(),
        field.sway.y * ((2.0 * state.phase.x) + phases.y).sin(),
        field.sway.z * (state.phase.y + phases.z).cos(),
    );
    let box_extents = field.extents;
    let path = Vec3::new(
        (unit.x * box_extents.x) + (state.travel.x * speed) + state.drift.x + sway.x,
        (unit.y * box_extents.y) + (state.travel.y * speed) + state.drift.y + sway.y,
        (unit.z * box_extents.z) + (state.travel.z * speed) + state.drift.z + sway.z,
    );
    Vec3::new(
        path.x + (box_extents.x * ((frame.center.x - path.x) / box_extents.x).round()),
        path.y + (box_extents.y * ((frame.center.y - path.y) / box_extents.y).round()),
        path.z + (box_extents.z * ((frame.center.z - path.z) / box_extents.z).round()),
    )
}

/// Returns a fade in `[0, 1]` that falls to zero toward the box edges at
/// `offset` from the centre.
pub fn field_edge_fade(field: &Field, offset: Vec3) -> f32 {
    let reach = voxel_math::max(
        voxel_math::max(
            offset.x.abs() / (field.extents.x * 0.5),
            offset.y.abs() / (field.extents.y * 0.5),
        ),
        offset.z.abs() / (field.extents.z * 0.5),
    );
    1.0 - field_smoothstep(1.0 - field.edge_fade, 1.0, reach)
}

/// Returns a fade in `[0, 1]` that rises with `distance` from the camera
/// between the near fade start and end.
pub fn field_near_fade(field: &Field, distance: f32) -> f32 {
    field_smoothstep(field.near_fade_start, field.near_fade_end, distance)
}

/// Returns the smoothstep of `value` between `from` and `to`, a step when they
/// are equal.
pub fn field_smoothstep(from: f32, to: f32, value: f32) -> f32 {
    let t = if to > from {
        (value - from) / (to - from)
    } else if value < from {
        0.0
    } else {
        1.0
    };
    let clamped = voxel_math::clamp(t, 0.0, 1.0);
    clamped * clamped * (3.0 - (2.0 * clamped))
}

/// Wraps an angle in radians into `[0, two pi)`.
fn wrap_turns(value: f32) -> f32 {
    let result = value % TWO_PI;
    if result < 0.0 {
        result + TWO_PI
    } else {
        result
    }
}

/// Advances travel, wind drift, sway phases and the clock of `state` by
/// `seconds`.
pub fn advance_field(field: &Field, wind: Vec3, seconds: f32, state: &mut FieldState) {
    let box_extents = field.extents;
    state.travel = Vec3::new(
        (state.travel.x + (field.velocity.x * seconds)) % (box_extents.x * TRAVEL_CYCLES),
        (state.travel.y + (field.velocity.y * seconds)) % (box_extents.y * TRAVEL_CYCLES),
        (state.travel.z + (field.velocity.z * seconds)) % (box_extents.z * TRAVEL_CYCLES),
    );
    state.drift = Vec3::new(
        (state.drift.x + (wind.x * seconds)) % box_extents.x,
        (state.drift.y + (wind.y * seconds)) % box_extents.y,
        (state.drift.z + (wind.z * seconds)) % box_extents.z,
    );
    let sway = TWO_PI * field.sway_frequency * seconds;
    state.phase = Vec3::new(
        wrap_turns(state.phase.x + sway),
        wrap_turns(state.phase.y + (sway * SWAY_RATIO)),
        wrap_turns(state.phase.z + (TWO_PI * field.twinkle_rate * seconds)),
    );
    state.clock = (state.clock + seconds) % CLOCK_WRAP;
}

/// Finds where and how far along its life the splash of one impact candidate
/// is, from the field's clock and the height of the cover at the landing column
/// alone. `cover_height` takes the world x and z and returns [`NO_COVER`] where
/// nothing stands in the column.
pub fn field_impact(
    field: &Field,
    frame: &FieldFrame,
    lifetime: f32,
    candidate: u32,
    cover_height: impl Fn(f32, f32) -> f32,
) -> FieldImpact {
    let none = FieldImpact::default();
    let period =
        (lifetime / IMPACT_DUTY) * (0.75 + (0.5 * field_unit(frame.seed, candidate, SALT_IMPACT)));
    let cycles = voxel_math::max((CLOCK_WRAP / period).round(), 1.0);
    let duty = voxel_math::min(lifetime * cycles / CLOCK_WRAP, 1.0);
    let turns = ((frame.state.clock / CLOCK_WRAP) * cycles)
        + field_unit(frame.seed, candidate, SALT_IMPACT + 1);
    let whole = turns.floor();
    let within = turns - whole;
    if within >= duty {
        return none;
    }
    let cycle = (whole % cycles) as u32;
    let site = candidate ^ cycle.wrapping_mul(0x632b_e5ab);
    let unit = field_unit3(frame.seed, site, SALT_IMPACT + 2);
    let lattice_x = unit.x * field.extents.x;
    let lattice_z = unit.z * field.extents.z;
    let x =
        lattice_x + (field.extents.x * ((frame.center.x - lattice_x) / field.extents.x).round());
    let z =
        lattice_z + (field.extents.z * ((frame.center.z - lattice_z) / field.extents.z).round());
    let ground = cover_height(x, z);
    if ground <= NO_COVER {
        return none;
    }
    let y = ground + IMPACT_LIFT;
    if (y - frame.center.y).abs() > field.extents.y * 0.5 {
        return none;
    }
    FieldImpact {
        active: true,
        position: Vec3::new(x, y, z),
        progress: within / duty,
    }
}
