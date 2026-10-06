//! The spinning task pool.

use std::cell::UnsafeCell;
use std::fmt::Debug;
use std::process::abort;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};

/// Spin iterations a worker burns waiting for a job before it parks.
const SPIN_ITERATIONS: u32 = 4000;

/// The zone id of the time a worker spends on one job, which includes any time
/// it spends spinning at a stage barrier.
pub const ZONE_WORKER_JOB: u32 = 0;

/// Receives what the pool and its users want a profiler to see. Zone ids are
/// small integers the receiver maps to names; [`ZONE_WORKER_JOB`] is the only
/// one the pool uses. Calls come from every thread, and a zone ends on the
/// thread that began it.
pub trait Hook: Send + Sync + Debug {
    /// Tells the receiver that a worker thread started, with the index it will
    /// run jobs under.
    fn worker_started(&self, index: u32);
    /// Opens a zone on the calling thread.
    fn zone_begin(&self, zone: u32);
    /// Closes the innermost zone the calling thread opened.
    fn zone_end(&self);
}

/// A type-erased job: an entry point and the closure it calls.
#[derive(Clone, Copy)]
struct Job {
    /// Entry point taking the closure pointer and the worker index.
    call: unsafe fn(*const (), u32),
    /// Pointer to the closure on the dispatching thread's stack.
    data: *const (),
}

/// State shared between the pool handle and its workers.
struct Shared {
    /// Job for the current epoch; written only while no worker is running.
    job: UnsafeCell<Option<Job>>,
    /// Incremented once per job and once more to stop the workers.
    epoch: AtomicU32,
    /// Number of workers that finished the current job.
    finished: AtomicU32,
    /// Set to ask the workers to exit.
    stopping: AtomicBool,
    /// Set while a job is dispatched, to reject overlapping jobs.
    busy: AtomicBool,
    /// Receiver of the worker zones, if any.
    hook: Option<Arc<dyn Hook>>,
}

/// Sound because `job` is written by the dispatching thread before the release
/// increment of `epoch` and read by workers only after their acquire load sees
/// that increment; the dispatcher does not write it again until every worker has
/// reported `finished`. All other fields are atomics.
unsafe impl Sync for Shared {}

/// Sound because the raw pointer inside `job` is only dereferenced under the protocol
/// described for `Sync`, which holds on whichever thread runs a worker.
unsafe impl Send for Shared {}

/// A fixed set of spinning worker threads that run one job at a time.
///
/// With a thread count of zero or one there are no workers and every job runs
/// on the calling thread. Jobs must not overlap: starting a job from inside a
/// job, or from a second thread while one runs, panics.
pub struct Pool {
    /// Join handles of the workers, which have indices one and up.
    workers: Vec<JoinHandle<()>>,
    /// State shared with the workers.
    shared: Arc<Shared>,
}

/// Waits for every worker to finish the current job when dropped, so a panic
/// on the calling thread cannot leave workers using a dead stack frame.
struct JoinOnDrop<'a> {
    /// Pool whose workers are awaited.
    pool: &'a Pool,
}

impl Drop for JoinOnDrop<'_> {
    /// Spins until all workers report the job finished, then clears the busy
    /// flag.
    fn drop(&mut self) {
        let expected = self.pool.worker_count();
        while self.pool.shared.finished.load(Ordering::Acquire) != expected {
            Pool::relax();
        }
        self.pool.shared.busy.store(false, Ordering::Release);
    }
}

/// Calls a closure of type `F` through its erased pointer.
///
/// # Safety
///
/// `data` must point to a live `F`, and `F` must be safe to call by shared
/// reference from the calling thread.
unsafe fn call_closure<F: Fn(u32)>(data: *const (), worker: u32) {
    let closure = unsafe { &*data.cast::<F>() };
    closure(worker);
}

impl Pool {
    /// Starts the workers.
    ///
    /// `thread_count` is the total number of threads including the caller;
    /// `thread_count - 1` workers start for counts above one.
    pub fn new(thread_count: u32) -> Self {
        Self::build(thread_count, None)
    }

    /// Starts the workers like [`Pool::new`], reporting each worker thread and
    /// the time it spends on each job to `hook`.
    pub fn with_hook(thread_count: u32, hook: Arc<dyn Hook>) -> Self {
        Self::build(thread_count, Some(hook))
    }

    /// Starts the workers with an optional hook.
    fn build(thread_count: u32, hook: Option<Arc<dyn Hook>>) -> Self {
        let shared = Arc::new(Shared {
            job: UnsafeCell::new(None),
            epoch: AtomicU32::new(0),
            finished: AtomicU32::new(0),
            stopping: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            hook,
        });
        let workers = (1..thread_count)
            .map(|index| Self::spawn_worker(&shared, index))
            .collect();
        Self { workers, shared }
    }

    /// Starts one worker thread with the given index.
    #[allow(
        clippy::expect_used,
        reason = "a pool that cannot start its threads cannot run, as with `std::thread::spawn`"
    )]
    fn spawn_worker(shared: &Arc<Shared>, index: u32) -> JoinHandle<()> {
        let shared = Arc::clone(shared);
        thread::Builder::new()
            .name(format!("voxel worker {index}"))
            .spawn(move || Self::worker_loop(&shared, index))
            .expect("failed to spawn a task pool worker")
    }

    /// Counts the threads that take part in a job: the workers plus the
    /// calling thread.
    pub fn thread_count(&self) -> u32 {
        self.worker_count() + 1
    }

    /// Counts the worker threads, excluding the caller.
    fn worker_count(&self) -> u32 {
        u32::try_from(self.workers.len()).unwrap_or(u32::MAX)
    }

    /// Hints to the processor that the caller is spin-waiting.
    pub fn relax() {
        std::hint::spin_loop();
    }

    /// Runs a closure once on every thread and waits for all to finish.
    ///
    /// The closure takes the worker index; the calling thread is index zero.
    /// With no workers it runs once on the caller.
    ///
    /// # Panics
    ///
    /// Panics when another job is running. A panic in a worker aborts the
    /// process.
    pub fn run<F>(&self, job: F)
    where
        F: Fn(u32) + Sync,
    {
        if self.workers.is_empty() {
            job(0);
            return;
        }
        self.dispatch(&job);
    }

    /// Publishes a job to the workers, runs it on the caller as worker zero and
    /// waits for the workers.
    ///
    /// # Safety
    ///
    /// This function is safe to call. Its unsafe block is sound because the
    /// guard blocks the function from returning, even by unwinding, until every
    /// worker has finished with `job`, and `F` is `Sync`, so the closure
    /// outlives and tolerates the shared calls.
    fn dispatch<F>(&self, job: &F)
    where
        F: Fn(u32) + Sync,
    {
        let acquired =
            self.shared
                .busy
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire);
        assert!(acquired.is_ok(), "the task pool is already running a job");
        let wait = JoinOnDrop { pool: self };
        unsafe { self.publish(job) };
        job(0);
        drop(wait);
    }

    /// Stores the job, wakes the workers and starts a new epoch.
    ///
    /// # Safety
    ///
    /// `job` must stay alive and unmoved until every worker has incremented
    /// `finished` for this epoch, and no worker may still be running a previous
    /// job.
    unsafe fn publish<F>(&self, job: &F)
    where
        F: Fn(u32) + Sync,
    {
        let erased = Job {
            call: call_closure::<F>,
            data: std::ptr::from_ref(job).cast(),
        };
        unsafe { *self.shared.job.get() = Some(erased) };
        self.shared.finished.store(0, Ordering::Relaxed);
        self.shared.epoch.fetch_add(1, Ordering::Release);
        self.workers
            .iter()
            .for_each(|worker| worker.thread().unpark());
    }

    /// Splits `[0, count)` into blocks of `grain` items that threads claim
    /// dynamically, calling the closure with each block's half-open range.
    ///
    /// Runs inline as a single call over the whole range when there is at most
    /// one block or no workers, and does nothing when `count` is zero.
    ///
    /// # Panics
    ///
    /// Panics when `grain` is zero.
    pub fn parallel_for<F>(&self, count: usize, grain: usize, body: F)
    where
        F: Fn(usize, usize) + Sync,
    {
        assert!(grain != 0, "grain must be nonzero");
        if count == 0 {
            return;
        }
        let blocks = count.div_ceil(grain);
        if blocks <= 1 || self.workers.is_empty() {
            body(0, count);
            return;
        }
        let next = AtomicUsize::new(0);
        self.run(|_| {
            loop {
                let block = next.fetch_add(1, Ordering::Relaxed);
                if block >= blocks {
                    return;
                }
                let begin = block * grain;
                body(begin, count.min(begin + grain));
            }
        });
    }

    /// Waits for each job epoch and runs it until the pool stops.
    fn worker_loop(shared: &Shared, index: u32) {
        if let Some(hook) = &shared.hook {
            hook.worker_started(index);
        }
        let mut seen = 0;
        loop {
            Self::wait_for_epoch(shared, seen);
            seen = shared.epoch.load(Ordering::Acquire);
            if shared.stopping.load(Ordering::Acquire) {
                return;
            }
            Self::run_published_job(shared, index);
            shared.finished.fetch_add(1, Ordering::Release);
        }
    }

    /// Spins, then parks, until the epoch differs from `seen`.
    fn wait_for_epoch(shared: &Shared, seen: u32) {
        let mut spins = 0;
        while shared.epoch.load(Ordering::Acquire) == seen {
            if spins < SPIN_ITERATIONS {
                spins += 1;
                Self::relax();
            } else {
                thread::park();
            }
        }
    }

    /// Runs the published job on a worker, aborting the process if it panics
    /// because the dispatcher would otherwise wait forever.
    ///
    /// # Safety
    ///
    /// This function is safe to call. The job is read after the acquire load of
    /// `epoch` that released the worker, which happened after the dispatcher
    /// stored it, and the dispatcher does not touch it again until the worker
    /// reports `finished`. `data` points to the closure that `publish` erased
    /// together with `call`, which `dispatch` keeps alive until then.
    fn run_published_job(shared: &Shared, index: u32) {
        let job = unsafe { *shared.job.get() };
        let Some(job) = job else { return };
        if let Some(hook) = &shared.hook {
            hook.zone_begin(ZONE_WORKER_JOB);
        }
        let outcome = std::panic::catch_unwind(|| unsafe { (job.call)(job.data, index) });
        if let Some(hook) = &shared.hook {
            hook.zone_end();
        }
        if outcome.is_err() {
            abort();
        }
    }
}

impl Drop for Pool {
    /// Stops and joins every worker.
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::Release);
        self.shared.epoch.fetch_add(1, Ordering::Release);
        self.workers
            .iter()
            .for_each(|worker| worker.thread().unpark());
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}
