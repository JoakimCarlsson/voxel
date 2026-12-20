//! The fracture analysis of a destruction pass, worked out away from the
//! thread that steps the stage.
//!
//! Carving a hole out of a building and telling what its stress breaks and
//! what comes loose costs milliseconds, and nothing of it needs the stage:
//! it reads the grid and gives back a list of cells and pieces. A pass
//! therefore hands each damaged grid to the [`Analyst`] as a picture of the
//! grid, which shares its voxels until one of the two is written, with the
//! stress field of the grid and the holes to carve out of it. The analyst
//! works them out on a thread of its own while the frames go on, and a later
//! pass collects what it found. What breaks is the same whichever thread
//! finds it and however long it takes; the pass that applies it is fixed by
//! the step the damage was done in, never by when the analyst was done.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

use voxel_grid::{
    Alone, Crush, Damage, Fracture, Grid, Group, Hole, Spread, VOXEL_SIZE_METERS, each_mut, gather,
};
use voxel_math::Transform;
use voxel_physics::material::Material;
use voxel_physics::voxels::{PALETTE_SIZE, VoxelCollision};

/// Cells of a grid from which its analysis is spread over the helper threads
/// by itself, and not side by side with that of other grids.
const LARGE_GRID_CELLS: usize = 1 << 20;

/// Grids from which the analyses of small grids run side by side.
const SIDE_BY_SIDE: usize = 8;

/// Most threads a batch of analyses is worked out on, the thread of the
/// analyst among them.
const ANALYSIS_THREADS: usize = 6;

/// One damaged grid to analyse.
pub(crate) struct Job {
    /// The index of the stress field in its pass.
    pub(crate) slot: u32,
    /// The grid as it was when the damage was done.
    pub(crate) grid: Grid,
    /// The stress field of the grid.
    pub(crate) damage: Damage,
    /// The holes to carve out of the grid first, each with the pose of the
    /// body that owns the grid.
    pub(crate) carves: Vec<(Transform, Hole)>,
    /// The crushes of the grid, worked out after the holes, each with the
    /// pose of the body that owns the grid.
    pub(crate) crushes: Vec<(Transform, Crush)>,
    /// The layer at or below which a group of cells is anchored.
    pub(crate) anchor_below: i32,
    /// Whether a group that reaches a vertical face of the grid is anchored.
    pub(crate) anchor_sides: bool,
    /// Whether the body of the grid is dynamic.
    pub(crate) dynamic: bool,
    /// The fewest cells of a piece that is to become a body.
    pub(crate) crumb: usize,
    /// What the palette ids of the grid are made of.
    pub(crate) tables: Tables,
    /// The collision data the body of the grid has, when it is that of the
    /// grid as it is, to make that of what the fracture leaves of.
    pub(crate) collision: Option<Arc<VoxelCollision>>,
    /// Whether `collision` is the data the last fracture of the grid left,
    /// as the thread made it.
    pub(crate) chained: bool,
}

/// What the palette ids of a grid are made of, as collision data is built
/// from them.
pub(crate) struct Tables {
    /// Whether each palette id is solid.
    pub(crate) physical: [bool; PALETTE_SIZE],
    /// The physics material of each palette id.
    pub(crate) materials: Vec<Material>,
}

/// The collision data a fracture leaves behind, built ahead of the pass that
/// applies the fracture.
#[derive(Default)]
pub(crate) struct Colliders {
    /// That of what stays in the source; none when nothing stays or the job
    /// came without the data the source had.
    pub(crate) kept: Option<Arc<VoxelCollision>>,
    /// That of the piece of each group that held, by group; none for the
    /// group that stays in the source.
    pub(crate) solid: Vec<Option<Arc<VoxelCollision>>>,
    /// That of the piece of each group that failed, by group.
    pub(crate) failed: Vec<Option<Arc<VoxelCollision>>>,
}

/// What the analysis of one grid found.
pub(crate) struct Done {
    /// The index of the stress field in its pass.
    pub(crate) slot: u32,
    /// The fracture; none when nothing fails.
    pub(crate) fracture: Option<Fracture>,
    /// The collision data the fracture leaves behind.
    pub(crate) colliders: Colliders,
    /// The stress field, with the holes carved, for the grid to be analysed
    /// again should it have changed meanwhile.
    pub(crate) damage: Damage,
    /// The content version of the grid the fracture was found in.
    pub(crate) version: u64,
    /// The extent of that grid.
    pub(crate) dims: voxel_grid::Dims,
    /// The layer at or below which a group of cells counted as anchored.
    pub(crate) anchor_below: i32,
    /// Whether a group that reaches a vertical face counted as anchored.
    pub(crate) anchor_sides: bool,
    /// Whether the body of the grid counted as dynamic.
    pub(crate) dynamic: bool,
    /// The fewest cells of a piece that was to become a body.
    pub(crate) crumb: usize,
}

/// Runs jobs on a few threads started for the call: the calling thread and
/// up to [`ANALYSIS_THREADS`] less one beside it.
struct Helpers;

impl Spread for Helpers {
    /// Calls `job` with every index below `count`, the threads taking the
    /// indices one after another as they come free.
    fn each(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        if count <= 1 {
            (0..count).for_each(job);
            return;
        }
        let next = AtomicUsize::new(0);
        let work = || {
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= count {
                    return;
                }
                job(index);
            }
        };
        std::thread::scope(|scope| {
            for _ in 1..count.min(ANALYSIS_THREADS) {
                scope.spawn(work);
            }
            work();
        });
    }
}

/// Carves the holes of a job, crushes what its collisions pay for, severs
/// what its structure gave way at and finds its fracture, with `spread` for
/// the work that can be dealt out.
fn analyse(job: &mut Job, spread: &dyn Spread) -> Option<Fracture> {
    for (pose, hole) in &job.carves {
        job.damage.add_hole_on(&job.grid, pose, hole, spread);
    }
    for (pose, crush) in &job.crushes {
        job.damage.add_crush(&job.grid, pose, crush);
    }
    job.damage.sever(&job.grid, spread);
    Fracture::analyze_sparing(
        &job.grid,
        &job.damage,
        (job.anchor_below, job.anchor_sides),
        (job.dynamic, job.crumb),
        spread,
    )
}

/// The collision data of a piece a fracture cut out, weighed.
fn piece_collision(piece: &Grid, tables: &Tables) -> Arc<VoxelCollision> {
    let dims = piece.dims();
    let voxels = VoxelCollision::new(
        [dims.x, dims.y, dims.z],
        VOXEL_SIZE_METERS,
        piece.cells().to_vec(),
        &tables.physical,
        &tables.materials,
    );
    voxels.mass();
    Arc::new(voxels)
}

/// Builds the collision data a fracture leaves behind: that of every piece
/// it cut out, and that of what stays in the source from `base`, a copy of
/// the data the source had, when there is one. The data of what stays is
/// weighed when it comes loose.
fn colliders_of(
    job: &Job,
    fracture: &Fracture,
    base: Option<VoxelCollision>,
    spread: &dyn Spread,
) -> Colliders {
    let pieces = |group: Group| {
        let groups = fracture.groups(group);
        gather(spread, groups.len(), |index| {
            groups[index]
                .piece()
                .map(|piece| piece_collision(piece, &job.tables))
        })
    };
    let kept = base.zip(fracture.retained()).map(|(mut voxels, retained)| {
        voxels.clear(fracture.cleared());
        let anchored = fracture
            .groups(Group::Solid)
            .get(retained)
            .is_some_and(voxel_grid::Component::anchored);
        if job.dynamic || !anchored {
            voxels.mass();
        }
        Arc::new(voxels)
    });
    Colliders {
        kept,
        solid: pieces(Group::Solid),
        failed: pieces(Group::Failed),
    }
}

/// Works one job out on the calling thread: its fracture and the collision
/// data the fracture leaves behind.
fn work_alone(job: &mut Job) -> (Option<Fracture>, Colliders) {
    let fracture = analyse(job, &Alone);
    let base = job.collision.take();
    let colliders = fracture.as_ref().map_or_else(Colliders::default, |found| {
        let base = base
            .filter(|_| found.retained().is_some())
            .map(|base| VoxelCollision::clone(&base));
        colliders_of(job, found, base, &Alone)
    });
    (fracture, colliders)
}

/// Collision data a body no longer uses, and the data that replaced it.
struct Spent {
    /// The data the body had.
    before: Arc<VoxelCollision>,
    /// The data the body has now.
    after: Weak<VoxelCollision>,
}

/// Collision data a body gave back, ready to become the data of the next
/// fracture of the same body.
struct Spare {
    /// The data, as the body had it before its last fracture.
    voxels: VoxelCollision,
    /// The stretches of cells that fracture cleared.
    behind: Vec<(usize, usize)>,
    /// The data the body got for that fracture, which `voxels` equals once
    /// the stretches of `behind` are emptied.
    of: Weak<VoxelCollision>,
}

/// Collision data made for a fracture, and what the fracture cleared.
struct Made {
    /// The data.
    voxels: Weak<VoxelCollision>,
    /// The stretches of cells the fracture cleared.
    cleared: Vec<(usize, usize)>,
}

/// Makes the collision data of what a fracture leaves of a large grid out
/// of the data the body of the grid gave back after its last fracture.
///
/// The collision data of a building is tens of megabytes, and copying it
/// for every hole takes longer than finding what the hole breaks. A body
/// whose data is replaced hands the old data back, which differs from the
/// new by the cells the fracture cleared: emptying those, and then the
/// cells of the next fracture, makes it the data after that one, and the
/// two sets of data of a body take turns.
struct Recycler {
    /// Where the data bodies no longer use comes in.
    spent: Receiver<Spent>,
    /// The data made for the latest fracture of a large grid.
    last: Option<Made>,
    /// The data given back for it.
    spare: Option<Spare>,
}

/// How long the data a body is about to give back is waited for.
const SPENT_WAIT: Duration = Duration::from_millis(5);

impl Recycler {
    /// Keeps given back data as the spare when it is what the data made last
    /// replaced and nothing else holds it, and frees it otherwise.
    fn accept(&mut self, spent: Spent) {
        let replaced_last = self
            .last
            .as_ref()
            .is_some_and(|made| made.voxels.ptr_eq(&spent.after));
        if !replaced_last {
            return;
        }
        let Some(made) = self.last.take() else {
            return;
        };
        if let Ok(voxels) = Arc::try_unwrap(spent.before) {
            self.spare = Some(Spare {
                voxels,
                behind: made.cleared,
                of: spent.after,
            });
        }
    }

    /// Takes in everything given back so far.
    fn drain(&mut self) {
        while let Ok(spent) = self.spent.try_recv() {
            self.accept(spent);
        }
    }

    /// Whether the data that equals `base` can be made of what was given
    /// back: the spare is that of `base`, or `base` is the data made last,
    /// whose body hands back what it replaced in the step it takes it in.
    fn has_for(&mut self, base: &Arc<VoxelCollision>) -> bool {
        self.drain();
        let names = |made: &Weak<VoxelCollision>| std::ptr::eq(made.as_ptr(), Arc::as_ptr(base));
        self.spare.as_ref().is_some_and(|spare| names(&spare.of))
            || self.last.as_ref().is_some_and(|made| names(&made.voxels))
    }

    /// The data that equals `base`, made of the spare; none when the spare
    /// is not that of `base`. When `base` is the data made last and what it
    /// replaced has not come back yet, that is waited for a moment.
    fn reuse(&mut self, base: &Arc<VoxelCollision>) -> Option<VoxelCollision> {
        self.drain();
        let expected = self
            .last
            .as_ref()
            .is_some_and(|made| std::ptr::eq(made.voxels.as_ptr(), Arc::as_ptr(base)));
        if expected && let Ok(spent) = self.spent.recv_timeout(SPENT_WAIT) {
            self.accept(spent);
        }
        let spare = self.spare.take()?;
        if !std::ptr::eq(spare.of.as_ptr(), Arc::as_ptr(base)) {
            return None;
        }
        let mut voxels = spare.voxels;
        voxels.clear(spare.behind);
        Some(voxels)
    }
}

/// Works the job of a large grid out with its work dealt out to the helper
/// threads. The collision data of what is left is made of the data the body
/// gave back when `recycler` has it, and of a copy otherwise. A job with
/// holes to carve, whose fracture nearly always leaves something behind,
/// has that copy made beside the analysis when nothing was given back for
/// it, as for the first hole in a building.
fn work_spread(
    job: &mut Job,
    mut recycler: Option<&mut Recycler>,
) -> (Option<Fracture>, Colliders) {
    let base = job.collision.take();
    let copy = |base: &VoxelCollision| base.copy_with(&|count, part| Helpers.each(count, part));
    let recycled = job.chained
        && base.as_ref().is_some_and(|base| {
            recycler
                .as_deref_mut()
                .is_some_and(|recycler| recycler.has_for(base))
        });
    let ahead = base
        .as_ref()
        .filter(|_| !recycled && !job.carves.is_empty());
    let (fracture, copied) = std::thread::scope(|scope| {
        let copying = ahead.map(|base| scope.spawn(|| copy(base)));
        let fracture = analyse(job, &Helpers);
        (fracture, copying.and_then(|copying| copying.join().ok()))
    });
    let colliders = fracture.as_ref().map_or_else(Colliders::default, |found| {
        let voxels = base.filter(|_| found.retained().is_some()).map(|base| {
            copied
                .or_else(|| {
                    recycler
                        .as_deref_mut()
                        .filter(|_| recycled)
                        .and_then(|recycler| recycler.reuse(&base))
                })
                .unwrap_or_else(|| copy(&base))
        });
        let colliders = colliders_of(job, found, voxels, &Helpers);
        if let (Some(recycler), Some(kept)) = (recycler, &colliders.kept) {
            recycler.last = Some(Made {
                voxels: Arc::downgrade(kept),
                cleared: found.cleared().collect(),
            });
            recycler.spare = None;
        }
        colliders
    });
    (fracture, colliders)
}

/// Works out a batch of jobs: a large grid with its own work dealt out to
/// the helper threads, and the small ones side by side on them. The pictures
/// of the grids and of their collision data are let go before the results
/// are given back, so that both are their owners' alone again when the
/// fractures are applied.
fn work_out(jobs: Vec<Job>, mut recycler: Option<&mut Recycler>) -> Vec<Done> {
    if let Some(recycler) = recycler.as_deref_mut() {
        recycler.drain();
    }
    let mut jobs: Vec<(Job, (Option<Fracture>, Colliders))> = jobs
        .into_iter()
        .map(|job| (job, (None, Colliders::default())))
        .collect();
    let (mut large, mut small): (Vec<_>, Vec<_>) = jobs
        .iter_mut()
        .partition(|(job, _)| job.grid.cells().len() >= LARGE_GRID_CELLS);
    for (job, found) in &mut large {
        *found = work_spread(job, recycler.as_deref_mut());
    }
    if small.len() < SIDE_BY_SIDE {
        for (job, found) in &mut small {
            *found = work_alone(job);
        }
    } else {
        each_mut(&Helpers, &mut small, |_, (job, found)| {
            *found = work_alone(job);
        });
    }
    jobs.into_iter()
        .map(|(job, (fracture, colliders))| Done {
            slot: job.slot,
            fracture,
            colliders,
            version: job.grid.version(),
            dims: job.grid.dims(),
            damage: job.damage,
            anchor_below: job.anchor_below,
            anchor_sides: job.anchor_sides,
            dynamic: job.dynamic,
            crumb: job.crumb,
        })
        .collect()
}

/// The thread that works out fractures, and what it is working on.
pub(crate) struct Analyst {
    /// Where batches of jobs are sent; none once the analyst is let go.
    jobs: Option<Sender<Vec<Job>>>,
    /// Where the results of each batch come back.
    done: Receiver<Vec<Done>>,
    /// Where collision data that was replaced is given back to the thread.
    spent: Sender<Spent>,
    /// The thread, when one could be started.
    thread: Option<JoinHandle<()>>,
    /// Batches sent and not yet collected.
    outstanding: usize,
    /// The results of the batches that were worked out on the calling
    /// thread, for want of a thread, the earliest in front.
    inline: VecDeque<Vec<Done>>,
}

impl Analyst {
    /// Starts the thread. An analyst whose thread could not be started works
    /// its batches out on the calling thread.
    pub(crate) fn new() -> Self {
        let (jobs, batches) = channel::<Vec<Job>>();
        let (results, done) = channel::<Vec<Done>>();
        let (spent, given_back) = channel::<Spent>();
        let thread = std::thread::Builder::new()
            .name("voxel fracture".to_owned())
            .spawn(move || {
                let mut recycler = Recycler {
                    spent: given_back,
                    last: None,
                    spare: None,
                };
                while let Ok(batch) = batches.recv() {
                    if results.send(work_out(batch, Some(&mut recycler))).is_err() {
                        return;
                    }
                }
            })
            .ok();
        Self {
            jobs: thread.is_some().then_some(jobs),
            done,
            spent,
            thread,
            outstanding: 0,
            inline: VecDeque::new(),
        }
    }

    /// Gives the collision data a body had back to the thread, with the
    /// data that replaced it: the thread makes the data of the next fracture
    /// of it, or frees it, where neither holds a frame up.
    pub(crate) fn give_back(&self, before: Arc<VoxelCollision>, after: &Arc<VoxelCollision>) {
        let _ = self.spent.send(Spent {
            before,
            after: Arc::downgrade(after),
        });
    }

    /// Hands over a batch of jobs to be worked out.
    pub(crate) fn start(&mut self, batch: Vec<Job>) {
        match &self.jobs {
            Some(jobs) => match jobs.send(batch) {
                Ok(()) => self.outstanding += 1,
                Err(unsent) => self.inline.push_back(work_out(unsent.0, None)),
            },
            None => self.inline.push_back(work_out(batch, None)),
        }
    }

    /// Takes the results of the earliest batch not yet collected, waiting
    /// for it when it is still being worked out; nothing when every batch
    /// was collected.
    pub(crate) fn collect(&mut self) -> Vec<Done> {
        if self.outstanding > 0 {
            self.outstanding -= 1;
            if let Ok(batch) = self.done.recv() {
                return batch;
            }
            self.outstanding = 0;
        }
        self.inline.pop_front().unwrap_or_default()
    }
}

impl Drop for Analyst {
    /// Lets the thread run out of work and waits for it to end.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
