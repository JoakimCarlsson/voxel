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

use crate::contact::Contact;

/// Touching contacts per block when gathering events.
const GRAIN: usize = 512;

/// Records the events and impacts of the touching contacts of a block, in
/// order: the events into `events`, one for each contact, and the impacts
/// into the block returned.
///
/// Sound because the touching ids are distinct and each block holds its own
/// range of them, so no two blocks reach the same contact.
fn gather_block(
    contacts: &shared::Slice<Contact>,
    ids: &[u32],
    events: &mut [events::Event],
) -> events::Block {
    let mut block = events::Block::default();
    for (&id, event) in ids.iter().zip(events) {
        *event = events::record_touching(unsafe { contacts.get_mut(id as usize) }, &mut block);
    }
    block
}

impl world::World {
    /// Gathers the ended, persisted and sleeping contact events and the
    /// impact samples of the step. Touching contacts are listed colour by
    /// colour and processed in blocks, on the pool when there are at least two
    /// blocks of them. A block writes the events of its contacts where they
    /// belong in the list and keeps its impacts, which are then copied, a
    /// block at a time, to where they belong, so both lists are in graph
    /// order.
    ///
    /// Sound because each block writes its own range of the events, and each
    /// copy its own range of the impacts.
    pub(crate) fn collect_contact_events(&mut self) {
        self.touching_ids.clear();
        for color in 0..graph::COLOR_COUNT {
            self.touching_ids
                .extend_from_slice(self.contacts.graph.contacts(color));
        }
        let contacts = shared::Slice::new(&mut self.contacts.contacts);
        let ids = &self.touching_ids;
        let pool = world::step_pool(&self.task_pool, self.awake_bodies.len(), self.busy);
        let ended = self.ended_events.len();
        let sleeping: usize = self.sleeping_sets.iter().map(|set| set.events.len()).sum();
        self.contact_events
            .resize(ended + ids.len() + sleeping, events::Event::default());
        self.contact_events[..ended].copy_from_slice(&self.ended_events);
        let touching = shared::Slice::new(&mut self.contact_events[ended..ended + ids.len()]);
        let blocks = blocks::map(pool, ids.len(), GRAIN, |range| {
            let events = unsafe { touching.range_mut(range.clone()) };
            gather_block(&contacts, &ids[range], events)
        });
        let mut written = ended + ids.len();
        for set in &self.sleeping_sets {
            self.contact_events[written..written + set.events.len()].copy_from_slice(&set.events);
            written += set.events.len();
        }
        self.awake_points = 0;
        let mut starts = Vec::with_capacity(blocks.len());
        let mut total = 0;
        for block in &blocks {
            self.awake_points += block.points;
            starts.push(total);
            total += block.impacts.len();
        }
        self.impacts.resize(total, events::Impact::default());
        let impacts = shared::Slice::new(&mut self.impacts);
        blocks::run_split(pool, blocks.len(), 1, |range| {
            for index in range {
                let from = &blocks[index].impacts;
                let to = unsafe { impacts.range_mut(starts[index]..starts[index] + from.len()) };
                to.copy_from_slice(from);
            }
        });
    }
}
