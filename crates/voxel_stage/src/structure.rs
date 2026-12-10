//! What a voxel body can carry, worked out away from the thread that steps
//! the stage.
//!
//! Judging the structure of a building takes milliseconds, and reading it
//! from the voxels the first time tens of them, and nothing of it needs the
//! stage: it reads a picture of the grid and gives back the bonds to sever.
//! The scene hands a body to the [`Structurer`] with the structure of its
//! grid, the thread works on it while the frames go on, and a later pass
//! collects what it found. What it finds follows from the grid and the
//! structure alone; the pass that collects it is fixed by the step the work
//! was started in, never by when the thread was done.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use voxel_grid::{Grid, Settling, Structure};

/// The structure of one grid to work on.
pub(crate) struct Task {
    /// The number the work was started under.
    pub(crate) ticket: u64,
    /// The grid as it was when the work was started.
    pub(crate) grid: Grid,
    /// The structure of the grid, as the last work on it left it.
    pub(crate) structure: Box<Structure>,
}

/// What the work on one structure came to.
pub(crate) struct Worked {
    /// The number the work was started under.
    pub(crate) ticket: u64,
    /// The structure, as the work left it.
    pub(crate) structure: Box<Structure>,
    /// What the work found.
    pub(crate) found: Settling,
}

/// Works on the structure of a task. The picture of the grid is let go as
/// soon as the structure has read it, so that the voxels are their owner's
/// alone again.
fn work_on(task: Task) -> Worked {
    let Task {
        ticket,
        grid,
        mut structure,
    } = task;
    let found = structure.settle(grid);
    Worked {
        ticket,
        structure,
        found,
    }
}

/// The thread that works on structures, and what it is working on.
pub(crate) struct Structurer {
    /// Where tasks are sent; none once the structurer is let go.
    tasks: Option<Sender<Task>>,
    /// Where the results come back, in the order the tasks were sent.
    done: Receiver<Worked>,
    /// The thread, when one could be started.
    thread: Option<JoinHandle<()>>,
    /// The tickets of the tasks sent and not yet collected, the earliest in
    /// front.
    outstanding: VecDeque<u64>,
    /// The results that came back ahead of being asked for, and those of
    /// the tasks worked on the calling thread for want of a thread.
    ready: Vec<Worked>,
}

impl Structurer {
    /// Starts the thread. A structurer whose thread could not be started
    /// works on its tasks on the calling thread.
    pub(crate) fn new() -> Self {
        let (tasks, sent) = channel::<Task>();
        let (results, done) = channel::<Worked>();
        let thread = std::thread::Builder::new()
            .name("voxel structure".to_owned())
            .spawn(move || {
                while let Ok(task) = sent.recv() {
                    if results.send(work_on(task)).is_err() {
                        return;
                    }
                }
            })
            .ok();
        Self {
            tasks: thread.is_some().then_some(tasks),
            done,
            thread,
            outstanding: VecDeque::new(),
            ready: Vec::new(),
        }
    }

    /// Hands over a task to be worked on.
    pub(crate) fn start(&mut self, task: Task) {
        let ticket = task.ticket;
        match &self.tasks {
            Some(tasks) => match tasks.send(task) {
                Ok(()) => self.outstanding.push_back(ticket),
                Err(unsent) => self.ready.push(work_on(unsent.0)),
            },
            None => self.ready.push(work_on(task)),
        }
    }

    /// Takes the result of the task started under `ticket`, waiting for it
    /// when it is still being worked on; none for a ticket no task was
    /// started under or whose result was taken.
    pub(crate) fn collect(&mut self, ticket: u64) -> Option<Worked> {
        loop {
            if let Some(place) = self.ready.iter().position(|worked| worked.ticket == ticket) {
                return Some(self.ready.swap_remove(place));
            }
            if !self.outstanding.contains(&ticket) {
                return None;
            }
            let Ok(worked) = self.done.recv() else {
                self.outstanding.clear();
                return None;
            };
            self.outstanding.retain(|&sent| sent != worked.ticket);
            self.ready.push(worked);
        }
    }
}

impl Drop for Structurer {
    /// Lets the thread run out of work and waits for it to end.
    fn drop(&mut self) {
        self.tasks = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
