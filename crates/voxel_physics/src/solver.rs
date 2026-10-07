//! The soft step contact solver: constraint records, per-body data, constraint
//! kernels, bundle packing, the stage plan and the driver that prepares, runs and
//! writes back a solve.
//!
//! The driver's types are named for their role here and used as
//! `solver::Solver`, `solver::Context`, `solver::Inputs` and
//! `solver::Timings`.

mod assembly;
mod body_data;
mod dispatch;
mod driver;
mod islands;
mod kernels;
mod packing;
mod schedule;
mod types;
mod view;

pub use assembly::{ConstraintEntry, SPECULATIVE_SCALE, prepare_constraint};
pub use body_data::{
    BodyInput, BodyProps, MAX_ROTATION_PER_STEP, body_state_from_input, integrate_positions,
    integrate_velocities,
};
pub(crate) use dispatch::{Bundle4, Bundle8, LaneWidth, run_wide8};
pub use driver::{BodyDelta, Context, Inputs, KinematicMotion, Solver, Timings};
pub use kernels::{
    restitution_constraint, solve_constraint, store_constraint, warm_start_constraint,
};
pub(crate) use packing::{BundleLayout, bundle_starts, pack_bundles};
pub(crate) use schedule::{
    ConstraintArrays, Stage, StageBlocks, StageKind, StageLayout, StageProgress, plan_stages,
    reset_progress, run_constraint_kind, run_stages_parallel, run_stages_serial,
};
pub use types::{
    BodyState, ContactConstraint, MAX_POINTS, NULL_INDEX, PointConstraint, Q4, ScalarConstraint,
    Sym3, V3, zip_constraint_values,
};
pub use view::BodyStates;
