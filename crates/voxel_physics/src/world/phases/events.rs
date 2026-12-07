//! Contact events and impact samples gathered after the solve.
#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "raw pointers into the shared body and contact arrays that the stage decomposition keeps disjoint"
)]

use crate::contact::events;
use crate::contact::graph;
use crate::parallel::blocks;
use crate::parallel::shared;
use crate::world;
use std::ops::Range;

use crate::contact::Contact;

/// Touching contacts per block when gathering events.
const GRAIN: usize = 512;

/// Records the events and impacts of the touching contacts of a block, in
/// order.
///
/// Sound because the touching ids are distinct and each block holds its own
/// range of them, so no two blocks reach the same contact.
fn gather_block(
    contacts: &shared::Slice<Contact>,
    ids: &[u32],
    range: Range<usize>,
) -> events::Block {
    let mut block = events::Block::default();
    for &id in &ids[range] {
        events::record_touching(unsafe { contacts.get_mut(id as usize) }, &mut block);
    }
    block
}

impl world::World {
    /// Gathers the ended, persisted and sleeping contact events and the
    /// impact samples of the step. Touching contacts are listed colour by
    /// colour and processed in blocks, on the pool when there are at least two
    /// blocks of them, whose outputs are concatenated in block order, which is
    /// graph order.
    pub(crate) fn collect_contact_events(&mut self) {
        self.touching_ids.clear();
        for color in 0..graph::COLOR_COUNT {
            self.touching_ids
                .extend_from_slice(self.contacts.graph.contacts(color));
        }
        let contacts = shared::Slice::new(&mut self.contacts.contacts);
        let ids = &self.touching_ids;
        let pool = world::step_pool(&self.task_pool, self.awake_bodies.len());
        let blocks = blocks::map(pool, ids.len(), GRAIN, |range| {
            gather_block(&contacts, ids, range)
        });
        self.contact_events.clear();
        self.impacts.clear();
        self.contact_events.extend_from_slice(&self.ended_events);
        self.awake_points = 0;
        for block in blocks {
            self.awake_points += block.points;
            self.contact_events.extend(block.events);
            self.impacts.extend(block.impacts);
        }
        for set in &self.sleeping_sets {
            self.contact_events.extend_from_slice(&set.events);
        }
    }
}
