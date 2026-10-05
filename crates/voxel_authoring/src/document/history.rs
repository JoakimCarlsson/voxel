//! The linear undo and redo stack with its saved marker.

use voxel_document::Guid;

use crate::document::command::Command;
use crate::document::kind::DocumentChange;
use crate::document::state::DocumentState;

/// Outcome of one undo, redo or push: what kind of change happened and which
/// node it touched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryStep {
    /// The invalidation the step caused.
    pub change: DocumentChange,
    /// The node to focus, or unset.
    pub node: Guid,
    /// Whether anything ran.
    pub applied: bool,
}

/// Linear undo and redo stack of commands with a saved marker.
#[derive(Clone, Debug)]
pub struct History {
    /// The recorded commands; those past the position are the redo tail.
    commands: Vec<Command>,
    /// The version stamp of each recorded command.
    versions: Vec<u64>,
    /// The number of commands currently applied.
    position: usize,
    /// The stamp the next pushed command takes.
    next_version: u64,
    /// The stamp of the command at the saved position, or zero.
    saved_version: u64,
}

impl Default for History {
    /// An empty history whose empty state is the saved one.
    fn default() -> Self {
        Self {
            commands: Vec::new(),
            versions: Vec::new(),
            position: 0,
            next_version: 1,
            saved_version: 0,
        }
    }
}

impl History {
    /// Discards any redo tail, executes the command and records it.
    pub fn push(&mut self, state: &mut DocumentState, mut command: Command) -> HistoryStep {
        self.commands.truncate(self.position);
        self.versions.truncate(self.position);
        command.redo(state);
        let step = HistoryStep {
            change: command.change(),
            node: command.touched(),
            applied: true,
        };
        self.commands.push(command);
        self.versions.push(self.next_version);
        self.next_version += 1;
        self.position = self.commands.len();
        step
    }

    /// Reverts the most recent command, if any.
    pub fn undo(&mut self, state: &mut DocumentState) -> HistoryStep {
        if !self.can_undo() {
            return HistoryStep::default();
        }
        self.position -= 1;
        let command = &mut self.commands[self.position];
        command.undo(state);
        HistoryStep {
            change: command.change(),
            node: Guid::NONE,
            applied: true,
        }
    }

    /// Re-applies the most recently undone command, if any.
    pub fn redo(&mut self, state: &mut DocumentState) -> HistoryStep {
        if !self.can_redo() {
            return HistoryStep::default();
        }
        let command = &mut self.commands[self.position];
        command.redo(state);
        self.position += 1;
        HistoryStep {
            change: command.change(),
            node: command.touched(),
            applied: true,
        }
    }

    /// Whether a command can be undone.
    pub fn can_undo(&self) -> bool {
        self.position > 0
    }

    /// Whether a command can be redone.
    pub fn can_redo(&self) -> bool {
        self.position < self.commands.len()
    }

    /// The name of the command undo would revert, or an empty string.
    pub fn undo_name(&self) -> &str {
        if self.can_undo() {
            self.commands[self.position - 1].name()
        } else {
            ""
        }
    }

    /// The name of the command redo would apply, or an empty string.
    pub fn redo_name(&self) -> &str {
        if self.can_redo() {
            self.commands[self.position].name()
        } else {
            ""
        }
    }

    /// Records the current position as the saved state.
    pub fn mark_saved(&mut self) {
        self.saved_version = self.current_version();
    }

    /// Whether the current position is the saved state.
    pub fn saved(&self) -> bool {
        self.saved_version == self.current_version()
    }

    /// The number of commands currently applied.
    pub fn depth(&self) -> usize {
        self.position
    }

    /// Forgets all commands and the saved marker.
    pub fn clear(&mut self) {
        self.commands.clear();
        self.versions.clear();
        self.position = 0;
        self.saved_version = 0;
    }

    /// The version stamp of the last applied command, or zero when none is
    /// applied.
    fn current_version(&self) -> u64 {
        if self.position == 0 {
            0
        } else {
            self.versions[self.position - 1]
        }
    }
}
