//! Contact events and impact samples produced by a step.

use crate::shape;
use voxel_math::{Vec3, select_max};

use crate::body::{RigidHandle, StaticHandle};
use crate::contact::Contact;

/// Stage of a contact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    /// The contact started touching this step.
    #[default]
    Began,
    /// The contact kept touching.
    Persisted,
    /// The contact stopped touching.
    Ended,
}

/// A contact beginning or ending between two bodies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Event {
    /// Stage of the contact.
    pub phase: Phase,
    /// First rigid body, when the first shape is rigid.
    pub rigid_a: RigidHandle,
    /// First static body, when the first shape is static.
    pub static_a: StaticHandle,
    /// Second rigid body, when the second shape is rigid.
    pub rigid_b: RigidHandle,
    /// Second static body, when the second shape is static.
    pub static_b: StaticHandle,
    /// World position of the first contact point.
    pub point: Vec3,
    /// World normal from the first shape to the second.
    pub normal: Vec3,
    /// Normal impulse of the first point.
    pub impulse: f32,
    /// Closing speed along the normal.
    pub closing_speed: f32,
}

/// Impact data for one touching manifold point, gathered for impact
/// reporting and read by voxel destruction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Impact {
    /// First shape of the contact.
    pub shape_a: shape::Ref,
    /// Second shape of the contact.
    pub shape_b: shape::Ref,
    /// World position of the manifold point.
    pub point: Vec3,
    /// Contact normal from the first shape to the second.
    pub normal: Vec3,
    /// Approach speed along the normal.
    pub closing_speed: f32,
    /// Largest normal impulse the point carried.
    pub impulse: f32,
}

/// Per-block output of contact event collection.
#[derive(Clone, Debug, Default)]
pub(crate) struct Block {
    /// Events of the touching contacts of the block.
    pub events: Vec<Event>,
    /// Impact samples of the touching contacts of the block.
    pub impacts: Vec<Impact>,
    /// Manifold points of the touching contacts of the block.
    pub points: u32,
}

/// Builds the public event describing a contact. A contact that is not
/// touching ends; a touching one persists when `persisted` is set or it was
/// touching before, and begins otherwise. The first manifold point supplies
/// the point, impulse and closing speed.
pub(crate) fn describe(contact: &Contact, persisted: bool) -> Event {
    let phase = if !contact.touching {
        Phase::Ended
    } else if persisted || contact.was_touching {
        Phase::Persisted
    } else {
        Phase::Began
    };
    let mut event = Event {
        phase,
        rigid_a: contact.shape_a.rigid,
        static_a: contact.shape_a.fixed,
        rigid_b: contact.shape_b.rigid,
        static_b: contact.shape_b.fixed,
        normal: contact.manifold.normal,
        ..Event::default()
    };
    if contact.manifold.point_count > 0 {
        let first = &contact.manifold.points[0];
        event.point = first.point;
        event.impulse = first.peak_normal_impulse;
        event.closing_speed = select_max(-first.relative_velocity, 0.0);
    }
    event
}

/// Records the event and impact samples of one touching contact and marks it
/// as having touched. The event is built before the flag changes, so a new
/// contact reports as begun.
pub(crate) fn record_touching(contact: &mut Contact, block: &mut Block) {
    block.events.push(describe(contact, false));
    contact.was_touching = true;
    block.points += contact.manifold.point_count;
    for index in 0..contact.manifold.point_count as usize {
        let point = &contact.manifold.points[index];
        if point.peak_normal_impulse > 0.0 {
            block.impacts.push(Impact {
                shape_a: contact.shape_a,
                shape_b: contact.shape_b,
                point: point.point,
                normal: contact.manifold.normal,
                closing_speed: select_max(-point.relative_velocity, 0.0),
                impulse: point.peak_normal_impulse,
            });
        }
    }
}
