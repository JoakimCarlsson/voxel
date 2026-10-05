//! The persistent constraint graph: contacts coloured so that the contacts of
//! one colour share no dynamic body and can be solved in any order.
#![allow(
    clippy::expect_used,
    reason = "the swap-removed lists are never empty while they hold a member, the same invariant the indexing around them relies on"
)]

use crate::contact::NULL_LINK;

/// Number of colours, the last of which is the overflow list.
pub const COLOR_COUNT: u32 = 24;

/// Colour that holds contacts for which no other colour was free. It is solved
/// first and on one thread.
pub const OVERFLOW_COLOR: u32 = COLOR_COUNT - 1;

/// Colours a contact between two dynamic bodies may take, the lowest first.
/// The colours above are kept for contacts with a static or kinematic body.
pub const DYNAMIC_COLOR_COUNT: u32 = COLOR_COUNT - 4;

/// Body indices of a contact as seen by the constraint graph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bodies {
    /// Slot of the first body, which is always dynamic.
    pub a: u32,
    /// Slot of the second body; ignored when it is static.
    pub b: u32,
    /// Whether the second shape belongs to a static or kinematic body.
    pub b_is_static: bool,
}

/// Where a contact sits in the graph: its colour and position within that
/// colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    /// Colour index.
    pub color: u32,
    /// Position within the colour.
    pub local: u32,
}

/// A colour: the bitset of bodies it occupies and its contacts.
#[derive(Clone, Debug, Default)]
struct Color {
    /// One bit per body slot.
    bodies: Vec<u64>,
    /// Contact ids in local order.
    contacts: Vec<u32>,
}

impl Color {
    /// Tells whether a body is unused in the colour.
    fn is_free(&self, body: u32) -> bool {
        self.bodies[(body / 64) as usize] & (1_u64 << (body % 64)) == 0
    }

    /// Marks a body as used in the colour.
    fn take(&mut self, body: u32) {
        self.bodies[(body / 64) as usize] |= 1_u64 << (body % 64);
    }

    /// Marks a body as free in the colour.
    fn release(&mut self, body: u32) {
        self.bodies[(body / 64) as usize] &= !(1_u64 << (body % 64));
    }
}

/// Graph colouring of contacts so that contacts of one colour share no dynamic
/// body and can be solved in parallel.
///
/// A contact between two dynamic bodies takes the lowest of the first
/// [`DYNAMIC_COLOR_COUNT`] colours in which neither body has a contact. A
/// contact with a static body claims only its dynamic body and takes the
/// highest free colour from the top down to colour one, so it is solved after
/// the dynamic ones. A contact that finds no colour goes to the overflow list.
#[derive(Clone, Debug)]
pub struct Graph {
    /// The colours, the last being the overflow list.
    colors: [Color; COLOR_COUNT as usize],
    /// Words in each body bitset.
    words: usize,
    /// Contacts in all colours.
    size: usize,
}

impl Default for Graph {
    /// Returns an empty graph.
    fn default() -> Self {
        Self::new()
    }
}

impl Graph {
    /// Creates an empty graph.
    pub fn new() -> Self {
        Self {
            colors: std::array::from_fn(|_| Color::default()),
            words: 0,
            size: 0,
        }
    }

    /// Grows the per-colour body bitsets to cover a body count. It must be
    /// called with the body slot count before [`add`](Self::add) names a body
    /// beyond the previous count.
    pub fn reserve_bodies(&mut self, body_count: usize) {
        let words = body_count.div_ceil(64);
        if words <= self.words {
            return;
        }
        self.words = words;
        for color in &mut self.colors[..OVERFLOW_COLOR as usize] {
            color.bodies.resize(words, 0);
        }
    }

    /// Places a contact in the first colour free of its bodies, or the
    /// overflow colour, and returns the colour and local index assigned.
    pub fn add(&mut self, contact: u32, bodies: &Bodies) -> Slot {
        let mut chosen = OVERFLOW_COLOR;
        if bodies.b_is_static {
            for color in (1..OVERFLOW_COLOR).rev() {
                let candidate = &mut self.colors[color as usize];
                if candidate.is_free(bodies.a) {
                    candidate.take(bodies.a);
                    chosen = color;
                    break;
                }
            }
        } else {
            for color in 0..DYNAMIC_COLOR_COUNT {
                let candidate = &mut self.colors[color as usize];
                if candidate.is_free(bodies.a) && candidate.is_free(bodies.b) {
                    candidate.take(bodies.a);
                    candidate.take(bodies.b);
                    chosen = color;
                    break;
                }
            }
        }
        let target = &mut self.colors[chosen as usize];
        let local = target.contacts.len() as u32;
        target.contacts.push(contact);
        self.size += 1;
        Slot {
            color: chosen,
            local,
        }
    }

    /// Removes a contact, swapping the last contact of its colour into the
    /// gap. Returns the index of the contact that moved into the slot, or
    /// [`NULL_LINK`] when none moved.
    pub fn remove(&mut self, slot: &Slot, bodies: &Bodies) -> u32 {
        let target = &mut self.colors[slot.color as usize];
        if slot.color != OVERFLOW_COLOR {
            target.release(bodies.a);
            if !bodies.b_is_static {
                target.release(bodies.b);
            }
        }
        let last = *target
            .contacts
            .last()
            .expect("a colour that holds a contact is not empty");
        let mut moved = NULL_LINK;
        if slot.local as usize + 1 != target.contacts.len() {
            target.contacts[slot.local as usize] = last;
            moved = last;
        }
        target.contacts.pop();
        self.size -= 1;
        moved
    }

    /// Lists the contacts of a colour in local order.
    pub fn contacts(&self, color: u32) -> &[u32] {
        &self.colors[color as usize].contacts
    }

    /// Counts the contacts in all colours.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Finds one past the highest colour in use below the overflow colour, or
    /// zero when none is used.
    pub fn used_colors(&self) -> u32 {
        let mut used = 0;
        for color in 0..OVERFLOW_COLOR {
            if !self.colors[color as usize].contacts.is_empty() {
                used = color + 1;
            }
        }
        used
    }
}
