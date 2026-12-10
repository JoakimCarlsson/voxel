//! Whether weight finds its way to the ground: a maximum flow through a
//! network of nodes joined by arcs that each carry so much and no more.
//!
//! Every node has a weight to be rid of, and some nodes are the ground,
//! which takes whatever reaches it. An arc carries weight from one node to
//! another up to its capacity. When all the weight can be routed to the
//! ground, everything is held. When it cannot, the arcs that are full form
//! a cut, and the nodes behind it, which cannot be rid of all their weight
//! whichever way it is routed, are what is not held.
//!
//! The flow is found with Dinic's algorithm on whole numbers, so that what
//! it finds is the same on every machine.

use std::collections::VecDeque;

/// An arc of the network with its twin, which carries back what the arc
/// carries.
#[derive(Clone, Copy, Debug)]
struct Arc {
    /// The node the arc leads to.
    to: u32,
    /// What the arc can still carry.
    room: i64,
}

/// A network being filled.
struct Network {
    /// The arcs; the twin of arc `i` is arc `i ^ 1`.
    arcs: Vec<Arc>,
    /// The arcs out of each node.
    out: Vec<Vec<u32>>,
}

impl Network {
    /// A network of `nodes` nodes and no arcs.
    fn new(nodes: usize) -> Self {
        Self {
            arcs: Vec::new(),
            out: vec![Vec::new(); nodes],
        }
    }

    /// Adds an arc that carries up to `room` from one node to another, and
    /// its twin, which carries up to `back`.
    fn join(&mut self, from: u32, to: u32, room: i64, back: i64) {
        self.out[from as usize].push(self.arcs.len() as u32);
        self.arcs.push(Arc { to, room });
        self.out[to as usize].push(self.arcs.len() as u32);
        self.arcs.push(Arc {
            to: from,
            room: back,
        });
    }

    /// How many arcs with room each node lies from `source`, or none where
    /// no such arcs lead.
    fn levels(&self, source: u32) -> Vec<u32> {
        let mut level = vec![u32::MAX; self.out.len()];
        let mut queue = VecDeque::from([source]);
        level[source as usize] = 0;
        while let Some(node) = queue.pop_front() {
            for &arc in &self.out[node as usize] {
                let arc = self.arcs[arc as usize];
                if arc.room > 0 && level[arc.to as usize] == u32::MAX {
                    level[arc.to as usize] = level[node as usize] + 1;
                    queue.push_back(arc.to);
                }
            }
        }
        level
    }

    /// Sends what fits from `source` to `sink` along arcs that lead one
    /// level on, without recursion, and returns how much it sent.
    fn push(&mut self, source: u32, sink: u32, level: &[u32], next: &mut [usize]) -> i64 {
        let mut sent = 0;
        loop {
            let mut path: Vec<u32> = Vec::new();
            let mut node = source;
            while node != sink {
                let Some(&arc) = self.out[node as usize].get(next[node as usize]) else {
                    let Some(back) = path.pop() else {
                        return sent;
                    };
                    node = self.arcs[(back ^ 1) as usize].to;
                    next[node as usize] += 1;
                    continue;
                };
                let found = self.arcs[arc as usize];
                if found.room > 0 && level[found.to as usize] == level[node as usize] + 1 {
                    path.push(arc);
                    node = found.to;
                } else {
                    next[node as usize] += 1;
                }
            }
            let most = path
                .iter()
                .map(|&arc| self.arcs[arc as usize].room)
                .min()
                .unwrap_or(0);
            if most <= 0 {
                return sent;
            }
            for &arc in &path {
                self.arcs[arc as usize].room -= most;
                self.arcs[(arc ^ 1) as usize].room += most;
            }
            sent += most;
        }
    }
}

/// A joint between two nodes: what it carries from the first to the second
/// and from the second to the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Joint {
    /// The first node.
    pub(crate) first: u32,
    /// The second node.
    pub(crate) second: u32,
    /// The most weight it carries from the first to the second.
    pub(crate) onward: i64,
    /// The most weight it carries from the second to the first.
    pub(crate) back: i64,
}

/// Which nodes are not held: those that cannot be rid of all their weight.
///
/// `weights` holds the weight of each node, `ground` whether a node is the
/// ground, and `joints` what carries weight between nodes. A node is not
/// held when, with as much weight routed to the ground as can be, it has
/// weight left or lies behind the same full joints as a node that has: the
/// nodes on the near side of the cut that bounds the flow. A node of the
/// ground is always held, and weights and capacities below nothing count as
/// nothing.
pub(crate) fn unheld(weights: &[i64], ground: &[bool], joints: &[Joint]) -> Vec<bool> {
    let count = weights.len();
    let (source, sink) = (count as u32, count as u32 + 1);
    let mut network = Network::new(count + 2);
    for (node, &weight) in weights.iter().enumerate() {
        if ground.get(node).copied().unwrap_or(false) {
            network.join(node as u32, sink, i64::MAX / 4, 0);
        } else if weight > 0 {
            network.join(source, node as u32, weight, 0);
        }
    }
    for joint in joints {
        if (joint.first as usize) < count && (joint.second as usize) < count {
            network.join(
                joint.first,
                joint.second,
                joint.onward.max(0),
                joint.back.max(0),
            );
        }
    }
    loop {
        let level = network.levels(source);
        if level[sink as usize] == u32::MAX {
            return level[..count].iter().map(|&at| at != u32::MAX).collect();
        }
        let mut next = vec![0; count + 2];
        network.push(source, sink, &level, &mut next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A joint that carries the same both ways.
    fn joint(first: u32, second: u32, room: i64) -> Joint {
        Joint {
            first,
            second,
            onward: room,
            back: room,
        }
    }

    /// A chain that can carry its weight to the ground is held, and when a
    /// joint is too weak everything beyond it is not.
    #[test]
    fn what_lies_beyond_a_weak_joint_is_not_held() {
        let weights = [0, 10, 10, 10];
        let ground = [true, false, false, false];
        let strong = [joint(0, 1, 30), joint(1, 2, 20), joint(2, 3, 10)];
        assert_eq!(unheld(&weights, &ground, &strong), [false; 4]);
        let weak = [joint(0, 1, 30), joint(1, 2, 19), joint(2, 3, 10)];
        assert_eq!(unheld(&weights, &ground, &weak), [false, false, true, true]);
    }

    /// Weight goes round a joint that is gone when another way carries it,
    /// and a joint carries only the way it may.
    #[test]
    fn weight_takes_the_way_that_carries_it() {
        let weights = [0, 10, 10, 0];
        let ground = [true, false, false, true];
        let round = [joint(0, 1, 5), joint(1, 2, 10), joint(2, 3, 20)];
        assert_eq!(unheld(&weights, &ground, &round), [false; 4]);
        let one_way = [
            joint(0, 1, 5),
            Joint {
                first: 1,
                second: 2,
                onward: 0,
                back: 10,
            },
            joint(2, 3, 20),
        ];
        assert_eq!(
            unheld(&weights, &ground, &one_way),
            [false, true, false, false]
        );
    }

    /// What is joined to nothing is not held, and what weighs nothing and
    /// lies behind no full joint is.
    #[test]
    fn what_is_joined_to_nothing_is_not_held() {
        let weights = [0, 5, 0];
        let ground = [true, false, false];
        assert_eq!(unheld(&weights, &ground, &[]), [false, true, false]);
    }
}
