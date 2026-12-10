//! Broadphase over static, kinematic, rigid and debris AABB trees.

use crate::shape;
use voxel_math::{Aabb, Vec3};

use crate::collision::{AabbTree, NULL_NODE, NodeId};

/// Id of a broadphase proxy, an index into the proxy table.
pub type ProxyId = i32;

/// The absent proxy.
pub const NULL_PROXY: ProxyId = -1;

/// Which tree holds a proxy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TreeKind {
    /// Shapes of static bodies that never move.
    Static,
    /// Shapes of kinematic static bodies.
    Kinematic,
    /// Shapes of rigid bodies.
    Dynamic,
    /// Shapes of rigid debris bodies.
    Debris,
}

/// The broadphase record of one shape.
#[derive(Clone, Copy, Debug)]
struct Proxy {
    /// Shape the proxy stands for.
    reference: shape::Ref,
    /// Fat bounds stored in the tree.
    fat_aabb: Aabb,
    /// Leaf in the tree.
    node: NodeId,
    /// Whether the shape belongs to a static body.
    is_static: bool,
    /// Whether the shape belongs to a kinematic static body.
    kinematic: bool,
    /// Whether the shape belongs to a debris body, which does not pair with
    /// another debris body.
    debris: bool,
    /// Whether the proxy is in the move buffer.
    moved: bool,
    /// Whether the slot holds a live proxy.
    alive: bool,
}

impl Default for Proxy {
    /// Returns a dead proxy with no leaf.
    fn default() -> Self {
        Self {
            reference: shape::Ref::default(),
            fat_aabb: Aabb::default(),
            node: NULL_NODE,
            is_static: false,
            kinematic: false,
            debris: false,
            moved: false,
            alive: false,
        }
    }
}

impl Proxy {
    /// Returns the tree the proxy lives in.
    fn tree_kind(&self) -> TreeKind {
        if !self.is_static {
            if self.debris {
                TreeKind::Debris
            } else {
                TreeKind::Dynamic
            }
        } else if self.kinematic {
            TreeKind::Kinematic
        } else {
            TreeKind::Static
        }
    }
}

/// Finds pairs of shapes whose fat bounds overlap and answers box and ray
/// queries over trees searched static, kinematic, rigid, then debris.
#[derive(Clone, Debug, Default)]
pub struct BroadPhase {
    /// Proxy table indexed by proxy id.
    proxies: Vec<Proxy>,
    /// Freed proxy ids, reused last in, first out.
    free: Vec<ProxyId>,
    /// Proxies whose bounds changed since the last pair update, in order.
    move_buffer: Vec<ProxyId>,
    /// Tree of static shapes.
    static_tree: AabbTree,
    /// Tree of kinematic static shapes.
    kinematic_tree: AabbTree,
    /// Tree of rigid shapes.
    dynamic_tree: AabbTree,
    /// Tree of rigid debris shapes.
    debris_tree: AabbTree,
}

impl BroadPhase {
    /// Creates an empty broadphase.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a proxy for a shape and queues it as moved. `kinematic` only takes
    /// effect for static shapes and `debris` only for rigid shapes.
    pub fn create_proxy(
        &mut self,
        reference: shape::Ref,
        fat_aabb: &Aabb,
        kinematic: bool,
        debris: bool,
    ) -> ProxyId {
        let id = match self.free.pop() {
            None => {
                self.proxies.push(Proxy::default());
                (self.proxies.len() - 1) as ProxyId
            }
            Some(id) => id,
        };
        let is_static = reference.is_static();
        let mut proxy = Proxy {
            reference,
            fat_aabb: *fat_aabb,
            is_static,
            kinematic: kinematic && is_static,
            debris: debris && !is_static,
            alive: true,
            ..Proxy::default()
        };
        let kind = proxy.tree_kind();
        proxy.node = self.tree_mut(kind).create_proxy(fat_aabb, id as u32);
        self.proxies[id as usize] = proxy;
        self.buffer_move(id);
        id
    }

    /// Removes a proxy and frees its slot. A pending move entry stays in the
    /// buffer and is skipped when the slot is dead.
    pub fn destroy_proxy(&mut self, id: ProxyId) {
        let proxy = self.proxies[id as usize];
        self.tree_mut(proxy.tree_kind()).destroy_proxy(proxy.node);
        self.proxies[id as usize] = Proxy::default();
        self.free.push(id);
    }

    /// Stores new fat bounds for a proxy, reinserts it and queues it as moved.
    pub fn move_proxy(&mut self, id: ProxyId, fat_aabb: &Aabb) {
        self.proxies[id as usize].fat_aabb = *fat_aabb;
        let proxy = self.proxies[id as usize];
        self.tree_mut(proxy.tree_kind())
            .move_proxy(proxy.node, fat_aabb);
        self.buffer_move(id);
    }

    /// Returns the fat bounds of a proxy.
    pub fn fat_aabb(&self, id: ProxyId) -> &Aabb {
        &self.proxies[id as usize].fat_aabb
    }

    /// Returns the shape a proxy stands for.
    pub fn shape(&self, id: ProxyId) -> &shape::Ref {
        &self.proxies[id as usize].reference
    }

    /// Returns the number of live proxies in all trees.
    pub fn proxy_count(&self) -> usize {
        self.static_tree.proxy_count()
            + self.kinematic_tree.proxy_count()
            + self.dynamic_tree.proxy_count()
            + self.debris_tree.proxy_count()
    }

    /// Returns the number of entries in the move buffer.
    pub fn moved_count(&self) -> usize {
        self.move_buffer.len()
    }

    /// Reports every overlapping pair for the moved proxies in buffer slots
    /// `begin..end`, calling `on_pair(first, second)`. A rigid proxy that is
    /// not debris queries the rigid, static and kinematic trees; a debris
    /// proxy queries only the static and kinematic trees, so debris collides
    /// with the world alone and never with another body; a static proxy
    /// queries both rigid trees. Pairs of shapes of one rigid body are
    /// skipped, and a pair of two moved proxies is reported once, by the one
    /// with the larger id. The first of a pair is the non-static proxy, or the
    /// one with the smaller id of two rigid proxies.
    pub fn query_moved<F>(&self, begin: usize, end: usize, mut on_pair: F)
    where
        F: FnMut(ProxyId, ProxyId),
    {
        for &query_id in &self.move_buffer[begin..end] {
            let query = &self.proxies[query_id as usize];
            if !query.alive {
                continue;
            }
            let mut visit = |tree: &AabbTree, node: NodeId| {
                let found_id = tree.user_data(node) as ProxyId;
                self.visit_candidate(query_id, found_id, &mut on_pair)
            };
            if !query.debris {
                self.dynamic_tree
                    .query(&query.fat_aabb, |node| visit(&self.dynamic_tree, node));
            }
            if query.is_static {
                self.debris_tree
                    .query(&query.fat_aabb, |node| visit(&self.debris_tree, node));
            }
            if !query.is_static {
                self.static_tree
                    .query(&query.fat_aabb, |node| visit(&self.static_tree, node));
                self.kinematic_tree
                    .query(&query.fat_aabb, |node| visit(&self.kinematic_tree, node));
            }
        }
    }

    /// Reports all pairs of the moved proxies and clears the move buffer.
    pub fn update_pairs<F>(&mut self, on_pair: F)
    where
        F: FnMut(ProxyId, ProxyId),
    {
        self.query_moved(0, self.move_buffer.len(), on_pair);
        self.clear_moves();
    }

    /// Clears the moved flags and the move buffer.
    pub fn clear_moves(&mut self) {
        for &id in &self.move_buffer {
            self.proxies[id as usize].moved = false;
        }
        self.move_buffer.clear();
    }

    /// Calls `callback` with every shape whose fat bounds overlap `aabb`, in
    /// the static, kinematic, rigid, then debris tree, until it returns false.
    pub fn query<F>(&self, aabb: &Aabb, mut callback: F)
    where
        F: FnMut(&shape::Ref) -> bool,
    {
        let trees = [
            &self.static_tree,
            &self.kinematic_tree,
            &self.dynamic_tree,
            &self.debris_tree,
        ];
        for tree in trees {
            if !self.query_tree(tree, aabb, &mut callback) {
                return;
            }
        }
    }

    /// Calls `callback` with every rigid shape whose fat bounds overlap `aabb`
    /// until it returns false.
    pub fn query_dynamic<F>(&self, aabb: &Aabb, mut callback: F)
    where
        F: FnMut(&shape::Ref) -> bool,
    {
        for tree in [&self.dynamic_tree, &self.debris_tree] {
            if !self.query_tree(tree, aabb, &mut callback) {
                return;
            }
        }
    }

    /// Calls `callback` with every static or kinematic shape whose fat bounds
    /// overlap `aabb` until it returns false.
    pub fn query_static<F>(&self, aabb: &Aabb, mut callback: F)
    where
        F: FnMut(&shape::Ref) -> bool,
    {
        let trees = [&self.static_tree, &self.kinematic_tree];
        for tree in trees {
            if !self.query_tree(tree, aabb, &mut callback) {
                return;
            }
        }
    }

    /// Casts a segment through the rigid, debris, static, then kinematic tree. The
    /// callback receives each candidate shape with the current maximum
    /// fraction and returns a new fraction, as in [`AabbTree::ray_cast`]; the
    /// maximum carries from tree to tree.
    pub fn ray_cast<F>(&self, origin: Vec3, translation: Vec3, max_fraction: f32, mut callback: F)
    where
        F: FnMut(&shape::Ref, f32) -> f32,
    {
        let trees = [
            &self.dynamic_tree,
            &self.debris_tree,
            &self.static_tree,
            &self.kinematic_tree,
        ];
        let mut max_fraction = max_fraction;
        for tree in trees {
            max_fraction = tree.ray_cast(origin, translation, max_fraction, |node, fraction| {
                callback(self.shape(tree.user_data(node) as ProxyId), fraction)
            });
        }
    }

    /// Returns the tree of a kind for modification.
    fn tree_mut(&mut self, kind: TreeKind) -> &mut AabbTree {
        match kind {
            TreeKind::Static => &mut self.static_tree,
            TreeKind::Kinematic => &mut self.kinematic_tree,
            TreeKind::Dynamic => &mut self.dynamic_tree,
            TreeKind::Debris => &mut self.debris_tree,
        }
    }

    /// Queues a proxy as moved unless it already is.
    pub(crate) fn buffer_move(&mut self, id: ProxyId) {
        let proxy = &mut self.proxies[id as usize];
        if proxy.moved {
            return;
        }
        proxy.moved = true;
        self.move_buffer.push(id);
    }

    /// Calls `callback` for every shape of `tree` overlapping `aabb` and
    /// returns false when the callback stopped the walk.
    fn query_tree<F>(&self, tree: &AabbTree, aabb: &Aabb, callback: &mut F) -> bool
    where
        F: FnMut(&shape::Ref) -> bool,
    {
        let mut wants_more = true;
        tree.query(aabb, |node| {
            wants_more = callback(self.shape(tree.user_data(node) as ProxyId));
            wants_more
        });
        wants_more
    }

    /// Decides whether a found proxy forms a pair with the moved query proxy
    /// and reports it ordered. Always returns true so the walk continues.
    fn visit_candidate<F>(&self, query_id: ProxyId, found_id: ProxyId, on_pair: &mut F) -> bool
    where
        F: FnMut(ProxyId, ProxyId),
    {
        if found_id == query_id {
            return true;
        }
        let query = &self.proxies[query_id as usize];
        let found = &self.proxies[found_id as usize];
        if !query.is_static && !found.is_static && query.reference.rigid == found.reference.rigid {
            return true;
        }
        if (query.debris || found.debris) && !query.is_static && !found.is_static {
            return true;
        }
        if found.moved && found_id < query_id {
            return true;
        }
        let query_first = !query.is_static && (found.is_static || query_id < found_id);
        if query_first {
            on_pair(query_id, found_id);
        } else {
            on_pair(found_id, query_id);
        }
        true
    }
}
