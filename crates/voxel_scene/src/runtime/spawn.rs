//! Requests to spawn a prefab, the tokens that name them and their results.

use crate::Handle;

/// Identifies a queued spawn request; zero is none.
pub type SpawnToken = u64;

/// The progress of a spawn request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnState {
    /// Waiting for the next structural boundary.
    Pending,
    /// The prefab was realized.
    Succeeded,
    /// The prefab was not realized.
    Failed,
}

/// What became of a spawn request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// The progress.
    pub state: SpawnState,
    /// The spawned root, when it succeeded.
    pub root: Handle,
    /// Why it failed.
    pub message: String,
}

impl Outcome {
    /// A request still waiting.
    fn pending() -> Self {
        Self {
            state: SpawnState::Pending,
            root: Handle::default(),
            message: String::new(),
        }
    }
}

/// The queued requests and every result handed out.
#[derive(Debug, Default)]
pub(super) struct Spawns {
    /// The tokens waiting for the next boundary, oldest first.
    pending: Vec<SpawnToken>,
    /// The outcome of every token issued since the last clear.
    results: Vec<(SpawnToken, Outcome)>,
    /// The token the next request gets, less one.
    issued: SpawnToken,
}

impl Spawns {
    /// Queues a request.
    pub(super) fn request(&mut self) -> SpawnToken {
        self.issued += 1;
        self.pending.push(self.issued);
        self.results.push((self.issued, Outcome::pending()));
        self.issued
    }

    /// How many tokens wait.
    pub(super) fn pending(&self) -> usize {
        self.pending.len()
    }

    /// Takes the waiting tokens, oldest first.
    pub(super) fn take_pending(&mut self) -> Vec<SpawnToken> {
        std::mem::take(&mut self.pending)
    }

    /// Records an outcome.
    pub(super) fn resolve(&mut self, token: SpawnToken, outcome: Outcome) {
        if let Some((_, slot)) = self.results.iter_mut().find(|(other, _)| *other == token) {
            *slot = outcome;
        }
    }

    /// The outcome of a token, or a failure for one never issued.
    pub(super) fn result(&self, token: SpawnToken) -> Outcome {
        self.results
            .iter()
            .find(|(other, _)| *other == token)
            .map_or_else(
                || Outcome {
                    state: SpawnState::Failed,
                    root: Handle::default(),
                    message: "unknown spawn request".to_owned(),
                },
                |(_, outcome)| outcome.clone(),
            )
    }

    /// Forgets every request and result; tokens keep counting.
    pub(super) fn clear(&mut self) {
        self.pending.clear();
        self.results.clear();
    }
}
