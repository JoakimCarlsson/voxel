//! Choosing which sources the caller should test for obstruction this update.

use voxel_math::{Vec3, max};

use super::{MINIMUM_AUDIBLE_GAIN, World};
use crate::handle::Handle;
use crate::world::input::{ObstructionQuery, ObstructionSettings, SourceInput};

impl World {
    /// The obstruction queries scheduled at the last update.
    pub fn obstruction_queries(&self) -> &[ObstructionQuery] {
        &self.queries
    }

    /// Picks the audible obstruction-enabled sources to test this update,
    /// rotating through them within the query budget.
    pub(super) fn schedule_queries(
        &mut self,
        listener_position: Vec3,
        sources: &[SourceInput],
        settings: &ObstructionSettings,
    ) {
        self.queries.clear();
        if !settings.enabled {
            return;
        }
        let mut candidates: Vec<(f32, Handle, Vec3)> = Vec::new();
        for source in sources {
            if !source.enabled || !source.spatial || !source.occlusion_enabled {
                continue;
            }
            let mut audibility = 0.0_f32;
            for &handle in &self.live {
                if let Some(playback) = self.playbacks.get(handle)
                    && playback.source == source.handle
                {
                    audibility = max(audibility, playback.audibility);
                }
            }
            if audibility <= MINIMUM_AUDIBLE_GAIN {
                continue;
            }
            let distance = (source.transform.origin - listener_position).length();
            if distance > settings.maximum_distance {
                continue;
            }
            let score = audibility + source.priority as f32 * 0.01;
            candidates.push((score, source.handle, source.transform.origin));
        }
        candidates.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then((a.1.index, a.1.generation).cmp(&(b.1.index, b.1.generation)))
        });
        if candidates.is_empty() {
            self.query_cursor = 0;
            return;
        }
        let budget = (settings.queries_per_frame as usize).min(candidates.len());
        for offset in 0..budget {
            let index = (self.query_cursor + offset) % candidates.len();
            if let Some(&(_, handle, position)) = candidates.get(index) {
                self.queries.push(ObstructionQuery {
                    source: handle,
                    listener: listener_position,
                    position,
                });
            }
        }
        self.query_cursor = (self.query_cursor + budget) % candidates.len();
        self.stats.obstruction_queries = self.queries.len();
    }
}
