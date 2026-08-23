# Physics

How collision and the solver fit together, and the failure modes that are not
obvious from either file alone.

The algorithm, parameters and per-function contracts are documented in the
headers of `physics/contacts.zig` and `physics/solver.zig`. This file covers what
spans them, and what has already gone wrong.

## Collision model

Collision is voxel against voxel. There is no convex hull, no GJK, no EPA and no
shape conversion, so a body created this frame collides immediately — which is
the whole point for a destruction engine.

The approximation: each **surface voxel** of a moving body is a sphere of radius
`voxel_size / 2` at its centre, tested against the other body's occupancy grid.

`contacts.probe` returns the signed distance and push direction for one point:

- Point inside a solid voxel: measure to the nearest **exposed** face. Faces
  with more solid behind them are ignored, so a voxel resting on a wall is
  pushed out along the surface rather than sideways through it. A point inside a
  fully enclosed voxel returns null, because there is no direction to push it.
- Point in empty space next to a solid voxel: measure the gap, giving positive
  separation.

## Speculative contacts

Contacts are generated up to `contacts.speculative_margin` (half a voxel)
*before* touching, with positive separation. The solver only resists motion that
would close the remaining gap.

This is load-bearing, not an optimisation. Without it the contact set flickers:
a resting body alternates between "no contact, free fall" and "deep penetration,
large push-out". Warm starting then amplifies the wobble into a launch. Bodies
also never sleep, because each new contact starts from zero impulse and kicks
them awake.

Symptom to watch: `warm_start_hit_rate` low on a settled scene.

## Pairs and the ground

Only dynamic, awake bodies act as the first body. Every other body is tested
against them, so a dynamic-dynamic pair is generated in both directions and
produces two sets of contact points. That is acceptable — extra contact points
between the same pair are physically harmless.

The ground plane at y = 0 is not a body. Contacts against it use
`contacts.ground` (`Body.Id.none`) as the second body and the solver treats them
as one-sided against infinite mass.

Broadphase is an AABB sweep over all pairs: `O(bodies^2)`. See
`docs/profiling.md`.

## Warm starting

`contacts.Cache` keys accumulated impulses on `(body a, body b, voxel of a)`.
`generate` seeds each new contact from the matching entry, so a resting contact
begins the frame already carrying its load rather than rediscovering it.

`World.step` calls `Cache.capture` after the solve. Entries for contacts that no
longer exist simply fall out.

## Solver

Substepped sequential impulses with compliant normal constraints.

One frame of `dt` is divided into `config.substeps`. Each substep:

1. integrate velocity (gravity is applied here, not by the caller)
2. warm start: apply each contact's accumulated impulse to the velocities
3. solve every contact once, against the transforms **as they are now**
4. integrate position

After the substeps, one **relax pass** re-solves with the positional bias
disabled, so the separation velocity the bias injected does not survive into the
next frame as bounce or creep.

Then sleep bookkeeping: a body must stay under `config.sleep_linear` and
`config.sleep_angular` for `config.sleep_time` continuously.

Normal constraints are compliant rather than rigid, because a rigid constraint
is unstable at the mass ratios this engine produces. The coefficients are derived
per substep by `Soft.make`, which documents each one; `config.contact_hertz` must
stay well below `substeps / (2 * dt)`.

Two details are easy to break and cheap to state:

- Contacts store anchors in each body's **local** frame and recompute separation
  from the current transforms every substep. Freezing separation at frame start
  is what makes substepping pointless.
- `tangentBasis` must stay deterministic for a given normal, because friction
  impulses accumulate against those axes across substeps *and* frames.

## Islands

`physics/islands.zig` partitions each frame's contacts into islands: groups of
dynamic bodies coupled by contacts, with no contact crossing between two of
them. A contact joins its bodies only when both are dynamic, so a static body
and the ground plane -- neither of which an impulse can move -- never carry a
constraint from one island to another, and every dynamic body is a member of
exactly one island even when it has no contacts at all.

The solver advances one island through the whole substep loop at a time. That is
the same result the whole list in list order gives, because nothing an island
does is visible to another, and it is what lets `solver.stepThreaded` advance
several at once.

How much that buys depends on the scene, and the profiler says which case you
are in: `largest_island_fraction` near 1 means one heap of coupled bodies and no
concurrency to find.

## Ordering and determinism

Contacts are solved in list order, and contacts sharing a body are not
independent, so within an island the order determines the result. Splitting the
frame across threads never changes that order: the contact list is concatenated
in body-slot order and each island keeps its slice of it in list order.

Solving *inside* one island in parallel would require graph colouring, which
does change the order and therefore the numbers. It has not been done; see
`docs/decisions.md`.

## Known problems

Both are visible in `make bench`:

- `awake_fraction` stays well above 0 on `room_cut` and `pile` long after they
  should have settled, with `warm_start_hit_rate` around 0.04–0.31. Something is
  still churning the contact set. This is the same *class* of bug as the one the
  speculative margin fixed, not the same instance.
- `pile` at 850 contacts/frame costs ~2.3 ms of simulation, over 90% of it in
  the solve, and it is one island, so threads do not touch it. This is now the
  largest CPU cost in the engine.
