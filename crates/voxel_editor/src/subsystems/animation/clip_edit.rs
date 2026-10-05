//! Key and marker editing rules of a clip, as the engine's clip helpers had them.

use voxel_animation::{Key, Marker, Track};

/// The largest time difference at which two keys are the same key.
const KEY_TOLERANCE: f32 = 1e-4;

/// Orders keys by time, keeping the order of equal times.
pub fn sort_keys(track: &mut Track) {
    track.keys.sort_by(|left, right| {
        left.time
            .partial_cmp(&right.time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Finds the key within a tolerance of a time; `None` when there is none.
pub fn find_key(track: &Track, time: f32) -> Option<usize> {
    track
        .keys
        .iter()
        .position(|key| (key.time - time).abs() <= KEY_TOLERANCE)
}

/// Inserts a key, replacing one at the same time, and returns its index.
pub fn set_key(track: &mut Track, key: Key) -> usize {
    if let Some(found) = find_key(track, key.time) {
        track.keys[found] = key;
        return found;
    }
    let time = key.time;
    track.keys.push(key);
    sort_keys(track);
    find_key(track, time).unwrap_or(track.keys.len().saturating_sub(1))
}

/// Removes the key at a time and tells whether there was one.
pub fn erase_key(track: &mut Track, time: f32) -> bool {
    match find_key(track, time) {
        Some(found) => {
            track.keys.remove(found);
            true
        }
        None => false,
    }
}

/// Orders markers by time, keeping the order of equal times.
pub fn sort_markers(markers: &mut [Marker]) {
    markers.sort_by(|left, right| {
        left.time
            .partial_cmp(&right.time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Adds a marker, or moves the one of the same name, keeping time order.
pub fn set_marker(markers: &mut Vec<Marker>, marker: Marker) {
    if let Some(found) = markers
        .iter_mut()
        .find(|candidate| candidate.name == marker.name)
    {
        found.time = marker.time;
    } else {
        markers.push(marker);
    }
    sort_markers(markers);
}

/// Removes every marker with a name and tells whether any was removed.
pub fn erase_marker(markers: &mut Vec<Marker>, name: &str) -> bool {
    let before = markers.len();
    markers.retain(|candidate| candidate.name != name);
    markers.len() != before
}

/// Finds the first marker with a name.
pub fn find_marker<'a>(markers: &'a [Marker], name: &str) -> Option<&'a Marker> {
    markers.iter().find(|candidate| candidate.name == name)
}
