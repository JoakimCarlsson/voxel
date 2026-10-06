//! The per-contact narrowphase step: recycle or rebuild the manifold, then mix
//! the surface properties of the two shapes.

use crate::collision;
use crate::contact::recycle;
use crate::material;
use voxel_math::select_max;

use crate::collision::collide_boxes;
use crate::contact::Contact;

/// Mixes the surface properties of two materials into a contact: friction is
/// the geometric mean, restitution and rolling resistance the larger value.
pub fn mix_materials(contact: &mut Contact, a: &material::Material, b: &material::Material) {
    contact.friction = (a.friction * b.friction).sqrt();
    contact.restitution = select_max(a.restitution, b.restitution);
    contact.rolling_resistance = select_max(a.rolling_resistance, b.rolling_resistance);
}

/// Brings a contact up to date for the current poses of its two boxes. The
/// previous manifold is recycled when `recycling_enabled` and the boxes barely
/// moved, and otherwise rebuilt by the box narrowphase and cached. The contact
/// is then marked touching when its manifold has points, and its friction,
/// restitution and rolling resistance are mixed from the two materials.
/// Returns true when the manifold was recycled.
///
/// The caller decides, from the result and the contact's `linked` flag,
/// whether the touching state changed; it also tests the fat boxes of the two
/// proxies for overlap first and skips this function when they do not.
pub fn refresh_manifold(
    contact: &mut Contact,
    poses: &recycle::Poses,
    materials: (&material::Material, &material::Material),
    tolerances: &collision::Tolerances,
    recycling_enabled: bool,
) -> bool {
    let recycled = recycling_enabled && recycle::try_reuse(contact, poses, tolerances);
    if !recycled {
        collide_boxes(&poses.a, &poses.b, tolerances, &mut contact.manifold);
        recycle::cache_poses(contact, poses);
    }
    contact.touching = contact.manifold.point_count > 0;
    mix_materials(contact, materials.0, materials.1);
    recycled
}
