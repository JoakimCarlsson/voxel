//! Choosing which entry of an audio resource plays, with the variation of gain
//! and pitch the resource asks for.

/// How a resource steps through its entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionMode {
    /// In order, wrapping.
    Sequential,
    /// Every entry once in random order before any repeats.
    Shuffle,
    /// Weighted at random.
    Random,
}

/// The selection properties of one entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntryShape {
    /// The relative chance of the entry under [`SelectionMode::Random`].
    pub weight: f32,
    /// The entry's own gain.
    pub gain: f32,
}

/// An inclusive range a value is drawn from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    /// The smallest value.
    pub minimum: f32,
    /// The largest value.
    pub maximum: f32,
}

impl Range {
    /// Reports whether the range is a single value.
    pub fn is_fixed(&self) -> bool {
        self.minimum == self.maximum
    }
}

impl Default for Range {
    /// The fixed range of one.
    fn default() -> Self {
        Self {
            minimum: 1.0,
            maximum: 1.0,
        }
    }
}

/// What the selector reads of a resource.
#[derive(Clone, Debug)]
pub struct ResourceShape {
    /// How entries are stepped through.
    pub mode: SelectionMode,
    /// How many recently played entries are skipped.
    pub avoid_recent: u32,
    /// The range the gain variation is drawn from.
    pub gain: Range,
    /// The range the pitch variation is drawn from.
    pub pitch: Range,
    /// The entries.
    pub entries: Vec<EntryShape>,
}

/// The entry chosen and its variation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    /// The index of the entry.
    pub entry: usize,
    /// The gain; negative when nothing was selected.
    pub gain: f32,
    /// The pitch ratio.
    pub pitch: f32,
}

impl Default for Selection {
    /// The first entry at unity.
    fn default() -> Self {
        Self {
            entry: 0,
            gain: 1.0,
            pitch: 1.0,
        }
    }
}

impl Selection {
    /// Reports whether an entry was chosen.
    pub fn is_valid(&self) -> bool {
        self.gain >= 0.0
    }
}

/// The state of a selector between selections: its random generator and the
/// history that keeps repeats away.
#[derive(Clone, Debug)]
pub struct Selector {
    /// The random generator state.
    pub state: u64,
    /// The next entry of a sequential resource.
    pub cursor: usize,
    /// The recently chosen entries, oldest first.
    pub recent: Vec<usize>,
    /// The entries a shuffle has yet to play, next last.
    pub bag: Vec<usize>,
}

impl Default for Selector {
    /// A selector with the engine's default seed.
    fn default() -> Self {
        Self::new(0x9E37_79B9_7F4A_7C15)
    }
}

impl Selector {
    /// Creates a selector with a seed and no history.
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed,
            cursor: 0,
            recent: Vec::new(),
            bag: Vec::new(),
        }
    }

    /// Forgets the history, keeping the generator state.
    pub fn reset(&mut self) {
        self.cursor = 0;
        self.recent.clear();
        self.bag.clear();
    }

    /// The next random 64-bit value.
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        value ^ (value >> 31)
    }

    /// The next random float in `[0, 1)`.
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 16_777_216.0
    }

    /// Chooses an entry of the resource.
    pub fn select(&mut self, resource: &ResourceShape) -> Selection {
        let count = resource.entries.len();
        if count == 0 {
            return Selection {
                gain: -1.0,
                ..Selection::default()
            };
        }
        let avoid = (resource.avoid_recent as usize).min(count.saturating_sub(1));
        let chosen = match resource.mode {
            SelectionMode::Sequential => {
                let chosen = self.cursor % count;
                self.cursor = (self.cursor + 1) % count;
                chosen
            }
            SelectionMode::Shuffle => self.shuffled(count),
            SelectionMode::Random => self.weighted(resource),
        };
        if avoid > 0 {
            self.recent.retain(|&entry| entry != chosen);
            self.recent.push(chosen);
            while self.recent.len() > avoid {
                self.recent.remove(0);
            }
        }
        let entry_gain = resource.entries.get(chosen).map_or(0.0, |entry| entry.gain);
        let gain = voxel_math::max(entry_gain, 0.0)
            * if resource.gain.is_fixed() {
                resource.gain.minimum
            } else {
                resource.gain.minimum
                    + (self.unit() * (resource.gain.maximum - resource.gain.minimum))
            };
        let pitch = if resource.pitch.is_fixed() {
            resource.pitch.minimum
        } else {
            resource.pitch.minimum
                + (self.unit() * (resource.pitch.maximum - resource.pitch.minimum))
        };
        Selection {
            entry: chosen,
            gain,
            pitch,
        }
    }

    /// Takes the next entry of the shuffle bag, refilling it when empty.
    fn shuffled(&mut self, count: usize) -> usize {
        if self.bag.is_empty() {
            self.bag = (0..count).collect();
            for index in (2..=count).rev() {
                let swap = (self.next() % index as u64) as usize;
                self.bag.swap(index - 1, swap);
            }
            if count > 1
                && let (Some(&last), Some(&recent)) = (self.bag.last(), self.recent.last())
                && last == recent
            {
                let end = self.bag.len() - 1;
                self.bag.swap(end, 0);
            }
        }
        self.bag.pop().unwrap_or(0)
    }

    /// Chooses by weight among the entries not recently played.
    fn weighted(&mut self, resource: &ResourceShape) -> usize {
        let count = resource.entries.len();
        let weight = |entry: &EntryShape| voxel_math::max(entry.weight, 0.0);
        let mut total = 0.0_f32;
        for (index, entry) in resource.entries.iter().enumerate() {
            if !self.recent.contains(&index) {
                total += weight(entry);
            }
        }
        if total <= 0.0 {
            self.recent.clear();
            for entry in &resource.entries {
                total += weight(entry);
            }
        }
        if total <= 0.0 {
            return (self.next() % count as u64) as usize;
        }
        let mut ticket = self.unit() * total;
        let mut chosen = count - 1;
        for (index, entry) in resource.entries.iter().enumerate() {
            if self.recent.contains(&index) {
                continue;
            }
            ticket -= weight(entry);
            if ticket <= 0.0 {
                chosen = index;
                break;
            }
        }
        chosen
    }
}
