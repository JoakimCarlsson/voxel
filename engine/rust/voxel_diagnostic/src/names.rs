//! The process-wide table that maps zone and counter names to stable ids.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

/// The interned names and their ids.
#[derive(Default)]
struct Table {
    /// Texts in id order.
    names: Vec<String>,
    /// Ids by text.
    ids: HashMap<String, u32>,
}

/// The one table.
static TABLE: LazyLock<Mutex<Table>> = LazyLock::new(|| Mutex::new(Table::default()));

/// Maps a name to a stable id, registering it on first sight.
pub fn intern(text: &str) -> u32 {
    let mut table = TABLE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&id) = table.ids.get(text) {
        return id;
    }
    let id = u32::try_from(table.names.len()).unwrap_or(u32::MAX);
    table.names.push(text.to_owned());
    table.ids.insert(text.to_owned(), id);
    id
}

/// The registered names from an id onwards, in id order.
pub fn names_from(first: usize) -> Vec<String> {
    let table = TABLE.lock().unwrap_or_else(PoisonError::into_inner);
    table
        .names
        .get(first..)
        .map(<[String]>::to_vec)
        .unwrap_or_default()
}
