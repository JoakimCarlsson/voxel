//! The structural integrity of voxel bodies.
//!
//! A body that is held in place and that destruction has touched is
//! watched: the load it carries, its own weight and that of what rests on
//! it, is worked out again whenever it has lost voxels or what rests on it
//! has changed, and where it carries more than it can it breaks. A loose
//! body that lands hard is looked at once as it lands: resting on the
//! points it touches, under its weight times what stopping it takes, it
//! breaks where it cannot bear that.
//!
//! The host works the load out away from the thread that steps the scene.
//! The scene starts the work in one pass and collects it a fixed number of
//! steps later, so what breaks and when follows from the steps alone.

use voxel_math::Vec3;
use voxel_slot::Handle;

use super::destruction::Pass;
use super::{Bodies, Body, Failure, Host, Kind};

/// Physics steps between starting the work on a structure and collecting
/// it.
const LATENCY: u64 = 6;

/// The most structures that are worked on at once.
const OUTSTANDING: usize = 3;

/// Kilograms the touching points of a loose body and what it struck have to
/// stop between them for the body to be looked at as it lands.
const LANDING_MASS: f32 = 2000.0;

/// Metres a second a loose body has to close at to be looked at as it
/// lands.
const LANDING_SPEED: f32 = 2.0;

/// Cubic metres the box of a loose body has to hold to be looked at as it
/// lands: a smaller one is a block or two and has nothing to break at.
const LANDING_ROOM: f32 = 27.0;

/// How many times its weight more a body bears as it lands for every metre
/// a second it closes at: what stopping it in 0.15 s under the gravity of
/// the earth takes.
const LANDING_PRESS: f32 = 0.68;

/// The most times its weight a body is taken to bear as it lands.
const LANDING_WEIGHT: f32 = 8.0;

/// Physics steps after a body was looked at as it landed before it is
/// looked at again.
const LANDING_REST: u64 = 30;

/// Pieces of work a landing is given before it is let be.
const LANDING_TRIES: u32 = 6;

/// A point a body touched another at in a step.
#[derive(Clone, Copy, Debug)]
pub(super) struct Touch {
    /// The body; an invalid handle for what is no voxel body.
    pub(super) body: Handle,
    /// The point, in world space.
    pub(super) point: Vec3,
    /// How fast the two closed.
    pub(super) speed: f32,
    /// Kilograms the two stopped between them at all their points.
    pub(super) mass: f32,
    /// Cubic metres the box of the body holds.
    pub(super) room: f32,
}

/// A loose body that is looked at as it lands.
#[derive(Clone, Copy, Debug)]
pub(super) struct Landing {
    /// The body.
    body: Handle,
    /// The number the work in progress was started under, and the step
    /// whose pass collects it; none once the host keeps the breaks.
    ticket: Option<(u64, u64)>,
    /// Pieces of work started so far.
    tries: u32,
}

/// What the work on a structure came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settling {
    /// The structure holds as it is.
    Settled,
    /// The load is not worked out yet.
    Working,
    /// The structure gave way; the host keeps where, for
    /// [`Host::add_structure_breaks`].
    Broken,
}

/// A held body whose structure is followed.
#[derive(Clone, Copy, Debug)]
pub(super) struct Watch {
    /// The body.
    body: Handle,
    /// The number the work in progress was started under, and the step
    /// whose pass collects it.
    ticket: Option<(u64, u64)>,
    /// Whether the body lost voxels, or its load is not worked out, since
    /// the last work was started.
    dirty: bool,
    /// Whether the host keeps breaks of the body that no pass has taken.
    broken: bool,
    /// Whether a pass has cracked the body where those breaks run.
    cracked: bool,
}

/// Whether a body is held in place, so that it carries load.
fn held(body: &Body) -> bool {
    body.kind == Kind::Static && (body.anchor_below >= 0 || body.anchor_sides)
}

impl Bodies {
    /// Starts watching the structure of a body that is about to be damaged,
    /// when it is held in place and not watched yet. The host notes the
    /// body as it is, before the damage, as what it is built like.
    pub(super) fn watch_structure<H: Host>(&mut self, host: &mut H, handle: Handle) {
        let Some(&body) = self.table.get(handle).filter(|body| held(body)) else {
            return;
        };
        if self.watches.iter().any(|watch| watch.body == handle) {
            return;
        }
        host.watch_structure(&body);
        self.watches.push(Watch {
            body: handle,
            ticket: None,
            dirty: true,
            broken: false,
            cracked: false,
        });
    }

    /// Notes that a body lost voxels, so that the load of its structure is
    /// worked out again.
    pub(super) fn structure_changed(&mut self, handle: Handle) {
        if let Some(watch) = self.watches.iter_mut().find(|watch| watch.body == handle) {
            watch.dirty = true;
        }
    }

    /// Whether the host keeps breaks of a structure that no pass has taken.
    pub(super) fn structure_breaks_wait(&self) -> bool {
        self.watches.iter().any(|watch| watch.broken)
            || self.landings.iter().any(|landing| landing.ticket.is_none())
    }

    /// Starts looking at the loose bodies that land hard among those of
    /// `touches`, the touching points of the step: a dynamic body whose box
    /// holds [`LANDING_ROOM`], that closed at [`LANDING_SPEED`] with what it
    /// stopped [`LANDING_MASS`] against, that is neither being looked at nor
    /// was within [`LANDING_REST`] steps, and whose fracture is not being
    /// worked out. It rests on the points it touched.
    pub(super) fn start_landings<H: Host>(&mut self, host: &mut H, pass: &Pass, touches: &[Touch]) {
        let step = self.physics_step;
        self.landed.retain(|&(_, at)| step - at < LANDING_REST);
        for (place, touch) in touches.iter().enumerate() {
            let handle = touch.body;
            if touches[..place].iter().any(|before| before.body == handle) {
                continue;
            }
            let Some(&body) = self
                .table
                .get(handle)
                .filter(|body| body.kind == Kind::Dynamic)
            else {
                continue;
            };
            let own = || touches.iter().filter(|touch| touch.body == handle);
            let speed = own().map(|touch| touch.speed).fold(0.0, f32::max);
            let mass = own().map(|touch| touch.mass).fold(0.0, f32::max);
            let outstanding = self.outstanding();
            if touch.room < LANDING_ROOM
                || !touch.room.is_finite()
                || speed < LANDING_SPEED
                || mass < LANDING_MASS
                || outstanding >= OUTSTANDING
                || pass.is_busy(handle)
                || self.landings.iter().any(|landing| landing.body == handle)
                || self.landed.iter().any(|&(landed, _)| landed == handle)
            {
                continue;
            }
            let pose = host.pose(&body).transform;
            let into = pose.basis.transposed();
            let supports: Vec<Vec3> = own()
                .map(|touch| into * (touch.point - pose.origin))
                .collect();
            let weight = (1.0 + speed * LANDING_PRESS).min(LANDING_WEIGHT);
            if let Some(ticket) = host.start_landing(&body, Some((&supports, weight))) {
                self.landed.push((handle, step));
                self.landings.push(Landing {
                    body: handle,
                    ticket: Some((ticket, step + LATENCY)),
                    tries: 1,
                });
            }
        }
    }

    /// How many pieces of work on structures and landings are in progress.
    fn outstanding(&self) -> usize {
        self.watches
            .iter()
            .filter(|watch| watch.ticket.is_some())
            .count()
            + self
                .landings
                .iter()
                .filter(|landing| landing.ticket.is_some())
                .count()
    }

    /// Collects the work on the landings that is due. A landing whose body
    /// holds is forgotten, one that is not worked out is worked on again, up
    /// to [`LANDING_TRIES`] times, and the breaks of one whose body gave way
    /// wait with the host for a pass to sever them.
    fn settle_landings<H: Host>(&mut self, host: &mut H) {
        let step = self.physics_step;
        let mut landings = std::mem::take(&mut self.landings);
        landings.retain_mut(|landing| {
            let body = self
                .table
                .get(landing.body)
                .filter(|body| body.kind == Kind::Dynamic);
            let Some((ticket, due)) = landing.ticket else {
                return body.is_some();
            };
            if due > step && body.is_some() {
                return true;
            }
            let found = host.collect_structure(ticket, body);
            let Some(body) = body else {
                return false;
            };
            match found {
                Settling::Broken => {
                    host.end_landing(body);
                    landing.ticket = None;
                    true
                }
                Settling::Working if landing.tries < LANDING_TRIES => {
                    landing.tries += 1;
                    landing.ticket = host
                        .start_landing(body, None)
                        .map(|ticket| (ticket, step + LATENCY));
                    landing.ticket.is_some()
                }
                Settling::Working | Settling::Settled => {
                    host.end_landing(body);
                    false
                }
            }
        });
        self.landings = landings;
    }

    /// Collects the work on structures that is due and starts the work on
    /// those that changed, at most [`OUTSTANDING`] at once, in the order the
    /// bodies were first damaged. A structure that gave way is worked on
    /// further at once, without the bonds that broke, while its breaks wait
    /// for a pass to sever them: a break runs on at the pace of the work,
    /// not of the fractures. A body that is gone or no longer held is
    /// forgotten.
    pub(super) fn settle_structures<H: Host>(&mut self, host: &mut H) {
        let step = self.physics_step;
        self.settle_landings(host);
        let noted: Vec<Body> = self
            .watches
            .iter()
            .filter_map(|watch| {
                self.table
                    .get(watch.body)
                    .filter(|body| held(body))
                    .copied()
            })
            .collect();
        if !noted.is_empty() {
            host.note_structure_loads(&noted);
        }
        let mut watches = std::mem::take(&mut self.watches);
        watches.retain_mut(|watch| {
            let body = self.table.get(watch.body).filter(|body| held(body));
            if let Some((ticket, due)) = watch.ticket
                && (due <= step || body.is_none())
            {
                watch.ticket = None;
                match host.collect_structure(ticket, body) {
                    Settling::Settled => {}
                    Settling::Working => watch.dirty = true,
                    Settling::Broken => {
                        watch.broken = true;
                        watch.dirty = true;
                    }
                }
            }
            body.is_some()
        });
        let mut outstanding = watches
            .iter()
            .filter(|watch| watch.ticket.is_some())
            .count()
            + self
                .landings
                .iter()
                .filter(|landing| landing.ticket.is_some())
                .count();
        for watch in &mut watches {
            if outstanding >= OUTSTANDING {
                break;
            }
            if watch.ticket.is_some() {
                continue;
            }
            let Some(body) = self.table.get(watch.body) else {
                continue;
            };
            watch.dirty |= host.structure_load_changed(body);
            if !watch.dirty {
                continue;
            }
            if let Some(ticket) = host.start_structure(body) {
                watch.ticket = Some((ticket, step + LATENCY));
                watch.dirty = false;
                outstanding += 1;
            }
        }
        self.watches = watches;
    }

    /// Hands the breaks the host keeps of each structure that gave way to
    /// the damage of its body in `pass`, for the fracture of the pass to
    /// sever, which takes the slow lane. A held structure is cracked first:
    /// the pass that finds it broken hands only the cracks of its breaks,
    /// which show where it is about to come apart, and the next pass the
    /// body is free in hands the breaks, so it lets go the time of the slow
    /// lane after it cracked. A body whose fracture is being worked out
    /// keeps its breaks for a later pass.
    pub(super) fn break_structures<H: Host>(
        &mut self,
        host: &mut H,
        pass: &mut Pass,
    ) -> Result<(), Failure> {
        for index in 0..self.watches.len() {
            let watch = self.watches[index];
            if !watch.broken || pass.is_busy(watch.body) {
                continue;
            }
            let Some(&body) = self.table.get(watch.body) else {
                continue;
            };
            let Some(damage) = pass.damage_of(watch.body) else {
                continue;
            };
            damage.take_slow_lane();
            if !watch.cracked {
                host.add_structure_cracks(damage.slot(), body.grid)?;
                self.watches[index].cracked = true;
                continue;
            }
            host.add_structure_breaks(damage.slot(), body.grid)?;
            self.watches[index].broken = false;
            self.watches[index].cracked = false;
        }
        let mut landings = std::mem::take(&mut self.landings);
        let mut failure = None;
        landings.retain(|landing| {
            if landing.ticket.is_some() || pass.is_busy(landing.body) || failure.is_some() {
                return true;
            }
            let Some(&body) = self.table.get(landing.body) else {
                return false;
            };
            let Some(damage) = pass.damage_of(landing.body) else {
                return true;
            };
            damage.take_slow_lane();
            failure = host.add_structure_breaks(damage.slot(), body.grid).err();
            false
        });
        self.landings = landings;
        failure.map_or(Ok(()), Err)
    }
}
