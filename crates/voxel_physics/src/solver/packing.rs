//! Packing the scalar constraints of each colour into bundles, one contact per
//! lane.
//!
//! The members of a colour fill the bundles in entry order. A bundle with
//! fewer members than lanes keeps its empty lanes zeroed, on the dummy body
//! slot and with no contact. A bundle solves as many points as its largest
//! member has.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "raw pointers into the shared body and contact arrays that the stage decomposition keeps disjoint"
)]

use crate::contact::graph;
use crate::lane;
use crate::lane::Lane;
use crate::parallel::blocks;
use crate::parallel::shared;
use voxel_tasks::Pool;

use crate::solver::{ContactConstraint, NULL_INDEX, ScalarConstraint, zip_constraint_values};

/// Bundles per block when packing over the pool.
const PACK_GRAIN: usize = 32;

/// Constraints below which packing stays on the calling thread.
const PARALLEL_THRESHOLD: usize = 512;

/// Where the bundles of each colour come from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BundleLayout<'a> {
    /// First scalar constraint of each colour, and the end of the last colour
    /// below the overflow colour.
    pub color_start: &'a [usize; graph::OVERFLOW_COLOR as usize + 1],
    /// First bundle of each colour, and the bundle count at the end.
    pub bundle_start: &'a [usize; graph::OVERFLOW_COLOR as usize + 1],
    /// Body slot that stands in for the body of an empty lane.
    pub dummy_body: u32,
}

/// Returns the first bundle of each colour for bundles of `lanes` contacts,
/// given the first constraint of each colour.
pub(crate) fn bundle_starts(
    color_start: &[usize; graph::OVERFLOW_COLOR as usize + 1],
    lanes: usize,
) -> [usize; graph::OVERFLOW_COLOR as usize + 1] {
    let mut starts = [0; graph::OVERFLOW_COLOR as usize + 1];
    for color in 0..graph::OVERFLOW_COLOR as usize {
        let members = color_start[color + 1] - color_start[color];
        starts[color + 1] = starts[color] + members.div_ceil(lanes);
    }
    starts
}

/// Packs up to `N` constraints into one bundle.
pub(super) fn pack_bundle<F: Lane, const N: usize>(
    members: &[ScalarConstraint],
    dummy_body: u32,
) -> ContactConstraint<F, N> {
    let mut staged = ContactConstraint::<lane::Array<N>, N> {
        body_a: [dummy_body; N],
        body_b: [dummy_body; N],
        contact: [NULL_INDEX; N],
        ..ContactConstraint::default()
    };
    for (lane, source) in members.iter().enumerate() {
        staged.body_a[lane] = source.body_a[0];
        staged.body_b[lane] = source.body_b[0];
        staged.contact[lane] = source.contact[0];
        staged.point_count = staged.point_count.max(source.point_count);
        zip_constraint_values(&mut staged, source, &mut |target, value| {
            target.0[lane] = *value;
        });
    }
    let mut bundle = ContactConstraint::<F, N> {
        body_a: staged.body_a,
        body_b: staged.body_b,
        contact: staged.contact,
        point_count: staged.point_count,
        ..ContactConstraint::default()
    };
    zip_constraint_values(&mut bundle, &staged, &mut |target, value| {
        *target = F::load(&value.0);
    });
    bundle
}

/// Packs the bundles `range` of a constraint list.
fn pack_range<F: Lane, const N: usize>(
    scalars: &[ScalarConstraint],
    layout: &BundleLayout,
    storage: &mut [ContactConstraint<F, N>],
    first_bundle: usize,
) {
    for (offset, slot) in storage.iter_mut().enumerate() {
        let bundle_index = first_bundle + offset;
        let color = layout
            .bundle_start
            .partition_point(|&start| start <= bundle_index)
            - 1;
        let first = layout.color_start[color] + (bundle_index - layout.bundle_start[color]) * N;
        let last = (first + N).min(layout.color_start[color + 1]);
        *slot = pack_bundle(&scalars[first..last], layout.dummy_body);
    }
}

/// Packs every colour below the overflow colour into bundles of `N` contacts,
/// over the pool for a large solve.
///
/// The blocks write disjoint bundles and only read the scalar constraints.
/// Every bundle is written whole, so the storage keeps the bundles of the
/// last solve rather than being cleared first.
pub(crate) fn pack_bundles<F: Lane, const N: usize>(
    storage: &mut Vec<ContactConstraint<F, N>>,
    scalars: &[ScalarConstraint],
    layout: &BundleLayout,
    pool: Option<&Pool>,
) {
    let bundles = layout.bundle_start[graph::OVERFLOW_COLOR as usize];
    storage.resize(bundles, ContactConstraint::default());
    let pool = pool.filter(|_| bundles >= PARALLEL_THRESHOLD / N);
    let shared = shared::Slice::new(storage);
    blocks::run(pool, bundles, PACK_GRAIN, |range| {
        let block = unsafe { shared.range_mut(range.clone()) };
        pack_range(scalars, layout, block, range.start);
    });
}
