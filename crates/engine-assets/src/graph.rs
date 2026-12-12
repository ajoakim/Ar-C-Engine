//! Asset dependency graph and lifetime classes (ADR-0059).
//!
//! CPU-only bookkeeping: which asset needs which, how long each lives, and
//! which assets still need their post-load step. It does not load or free
//! anything; callers act on the ids it returns. All iteration is in
//! `AssetId` order so results are stable.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::AssetError;
use crate::id::AssetId;

/// How long an asset lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Lifetime {
    /// Lives until the program ends or it is removed explicitly.
    Global,
    /// Released when its level unloads.
    Level,
    /// Released at the next transient sweep.
    Transient,
}

#[derive(Debug)]
struct Node {
    life: Lifetime,
    deps: BTreeSet<AssetId>,
    dependents: BTreeSet<AssetId>,
    loaded: bool,
    posted: bool,
}

/// Dependency graph over [`AssetId`] with lifetime classes.
#[derive(Debug, Default)]
pub struct AssetGraph {
    nodes: BTreeMap<AssetId, Node>,
}

impl AssetGraph {
    /// Creates an empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of assets in the graph.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// True when the graph holds no assets.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Adds an asset.
    ///
    /// # Errors
    /// [`AssetError::AlreadyTracked`] if the id is present.
    pub fn add(&mut self, id: AssetId, life: Lifetime) -> Result<(), AssetError> {
        if self.nodes.contains_key(&id) {
            return Err(AssetError::AlreadyTracked(id));
        }
        self.nodes.insert(
            id,
            Node {
                life,
                deps: BTreeSet::new(),
                dependents: BTreeSet::new(),
                loaded: false,
                posted: false,
            },
        );
        Ok(())
    }

    /// True when the asset is in the graph.
    #[must_use]
    pub fn contains(&self, id: AssetId) -> bool {
        self.nodes.contains_key(&id)
    }

    /// Lifetime class of an asset.
    #[must_use]
    pub fn lifetime(&self, id: AssetId) -> Option<Lifetime> {
        self.nodes.get(&id).map(|n| n.life)
    }

    /// Records that `dependent` needs `dependency`. Adding an edge twice is a no-op.
    ///
    /// # Errors
    /// [`AssetError::UnknownAsset`] for a missing end, [`AssetError::DependencyCycle`]
    /// if the edge would close a cycle (including a self edge).
    pub fn add_dependency(
        &mut self,
        dependent: AssetId,
        dependency: AssetId,
    ) -> Result<(), AssetError> {
        for id in [dependent, dependency] {
            if !self.nodes.contains_key(&id) {
                return Err(AssetError::UnknownAsset(id));
            }
        }
        if dependent == dependency || self.closure(dependency)?.contains(&dependent) {
            return Err(AssetError::DependencyCycle {
                dependent,
                dependency,
            });
        }
        self.nodes
            .get_mut(&dependent)
            .map(|n| n.deps.insert(dependency));
        self.nodes
            .get_mut(&dependency)
            .map(|n| n.dependents.insert(dependent));
        Ok(())
    }

    /// Removes an edge; a missing edge is a no-op.
    pub fn remove_dependency(&mut self, dependent: AssetId, dependency: AssetId) {
        if let Some(n) = self.nodes.get_mut(&dependent) {
            n.deps.remove(&dependency);
        }
        if let Some(n) = self.nodes.get_mut(&dependency) {
            n.dependents.remove(&dependent);
        }
    }

    /// Direct dependencies, in id order.
    #[must_use]
    pub fn dependencies(&self, id: AssetId) -> Vec<AssetId> {
        self.nodes
            .get(&id)
            .map_or_else(Vec::new, |n| n.deps.iter().copied().collect())
    }

    /// Direct dependents, in id order.
    #[must_use]
    pub fn dependents(&self, id: AssetId) -> Vec<AssetId> {
        self.nodes
            .get(&id)
            .map_or_else(Vec::new, |n| n.dependents.iter().copied().collect())
    }

    /// `id` and everything it needs transitively, dependencies first
    /// (post-order, siblings in id order). The walk is iterative, so chain length is not limited
    /// by the stack.
    ///
    /// # Errors
    /// [`AssetError::UnknownAsset`] if `id` is missing.
    pub fn closure(&self, id: AssetId) -> Result<Vec<AssetId>, AssetError> {
        if !self.nodes.contains_key(&id) {
            return Err(AssetError::UnknownAsset(id));
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        self.visit(id, &mut seen, &mut out);
        Ok(out)
    }

    /// Post-order walk with an explicit stack, so a long chain cannot overflow the call stack.
    fn visit(&self, id: AssetId, seen: &mut BTreeSet<AssetId>, out: &mut Vec<AssetId>) {
        if !seen.insert(id) {
            return;
        }
        let mut stack = vec![(id, self.nodes[&id].deps.iter())];
        while let Some((cur, deps)) = stack.last_mut() {
            if let Some(d) = deps.next() {
                if seen.insert(*d) {
                    stack.push((*d, self.nodes[d].deps.iter()));
                }
            } else {
                out.push(*cur);
                stack.pop();
            }
        }
    }

    /// Removes one asset and its edges.
    ///
    /// # Errors
    /// [`AssetError::UnknownAsset`], or [`AssetError::HasDependents`] while another
    /// asset still needs it.
    pub fn remove(&mut self, id: AssetId) -> Result<(), AssetError> {
        let n = self.nodes.get(&id).ok_or(AssetError::UnknownAsset(id))?;
        if !n.dependents.is_empty() {
            return Err(AssetError::HasDependents(id));
        }
        let n = self.nodes.remove(&id).expect("checked above");
        for d in n.deps {
            if let Some(dn) = self.nodes.get_mut(&d) {
                dn.dependents.remove(&id);
            }
        }
        Ok(())
    }

    /// Releases every asset of `life` that no surviving asset still needs.
    ///
    /// An asset of the class with a live dependent outside the released set
    /// stays (so a shared texture outlives one of its meshes); it goes with a
    /// later call once the dependent is gone. Returns the released ids,
    /// dependents before their dependencies, and removes them from the graph.
    pub fn release_class(&mut self, life: Lifetime) -> Vec<AssetId> {
        let mut released: Vec<AssetId> = Vec::new();
        let mut gone: BTreeSet<AssetId> = BTreeSet::new();
        loop {
            let next: Vec<AssetId> = self
                .nodes
                .iter()
                .filter(|(id, n)| {
                    n.life == life && !gone.contains(id) && n.dependents.is_subset(&gone)
                })
                .map(|(id, _)| *id)
                .collect();
            if next.is_empty() {
                break;
            }
            gone.extend(next.iter().copied());
            released.extend(next);
        }
        for id in &released {
            // dependents were released first, so each removal is legal
            if let Some(n) = self.nodes.remove(id) {
                for d in n.deps {
                    if let Some(dn) = self.nodes.get_mut(&d) {
                        dn.dependents.remove(id);
                    }
                }
            }
        }
        released
    }

    /// Marks an asset's load as complete.
    ///
    /// # Errors
    /// [`AssetError::UnknownAsset`].
    pub fn mark_loaded(&mut self, id: AssetId) -> Result<(), AssetError> {
        self.nodes
            .get_mut(&id)
            .ok_or(AssetError::UnknownAsset(id))?
            .loaded = true;
        Ok(())
    }

    /// Runs `hook` once for every loaded asset whose dependencies have all
    /// had their hook run, dependencies first. Assets that are not ready wait
    /// for a later call. Returns how many hooks ran.
    pub fn run_post_load(&mut self, mut hook: impl FnMut(AssetId)) -> usize {
        let mut order = Vec::new();
        let mut seen = BTreeSet::new();
        for id in self.nodes.keys() {
            self.visit(*id, &mut seen, &mut order);
        }
        let mut ran = 0;
        for id in order {
            let ready = {
                let n = &self.nodes[&id];
                n.loaded && !n.posted && n.deps.iter().all(|d| self.nodes[d].posted)
            };
            if ready {
                hook(id);
                self.nodes.get_mut(&id).expect("present").posted = true;
                ran += 1;
            }
        }
        ran
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(k: &str) -> AssetId {
        AssetId::from_key(k).unwrap()
    }

    fn graph(items: &[(&str, Lifetime)]) -> AssetGraph {
        let mut g = AssetGraph::new();
        for (k, l) in items {
            g.add(id(k), *l).unwrap();
        }
        g
    }

    #[test]
    fn a_very_long_chain_does_not_overflow_the_stack() {
        let mut g = AssetGraph::new();
        let n = 200_000;
        let ids: Vec<AssetId> = (0..n)
            .map(|i| AssetId::from_key(&format!("chain/{i}")).unwrap())
            .collect();
        for i in &ids {
            g.add(*i, Lifetime::Level).unwrap();
        }
        for w in ids.windows(2) {
            // Direct edge insertion: the public check would walk the chain for every edge.
            g.nodes.get_mut(&w[0]).unwrap().deps.insert(w[1]);
            g.nodes.get_mut(&w[1]).unwrap().dependents.insert(w[0]);
        }
        let c = g.closure(ids[0]).unwrap();
        assert_eq!(c.len(), n);
        assert_eq!(c[0], ids[n - 1]);
        assert_eq!(*c.last().unwrap(), ids[0]);
    }

    #[test]
    fn closure_is_dependencies_first_and_stable() {
        let mut g = graph(&[
            ("model", Lifetime::Level),
            ("mat", Lifetime::Level),
            ("tex", Lifetime::Level),
            ("mesh", Lifetime::Level),
        ]);
        g.add_dependency(id("model"), id("mesh")).unwrap();
        g.add_dependency(id("model"), id("mat")).unwrap();
        g.add_dependency(id("mat"), id("tex")).unwrap();
        g.add_dependency(id("mesh"), id("tex")).unwrap();
        let c = g.closure(id("model")).unwrap();
        assert_eq!(c.len(), 4);
        assert_eq!(*c.last().unwrap(), id("model"));
        let pos = |k: &str| c.iter().position(|x| *x == id(k)).unwrap();
        assert!(pos("tex") < pos("mat") && pos("tex") < pos("mesh"));
        assert_eq!(c, g.closure(id("model")).unwrap());
    }

    #[test]
    fn cycles_and_unknowns_rejected() {
        let mut g = graph(&[("a", Lifetime::Global), ("b", Lifetime::Global)]);
        g.add_dependency(id("a"), id("b")).unwrap();
        g.add_dependency(id("a"), id("b")).unwrap();
        assert!(matches!(
            g.add_dependency(id("b"), id("a")),
            Err(AssetError::DependencyCycle { .. })
        ));
        assert!(matches!(
            g.add_dependency(id("a"), id("a")),
            Err(AssetError::DependencyCycle { .. })
        ));
        assert_eq!(
            g.add_dependency(id("a"), id("zz")),
            Err(AssetError::UnknownAsset(id("zz")))
        );
        assert_eq!(g.remove(id("b")), Err(AssetError::HasDependents(id("b"))));
        g.remove_dependency(id("a"), id("b"));
        g.add_dependency(id("b"), id("a")).unwrap();
    }

    #[test]
    fn release_class_keeps_shared_asset_with_live_dependent() {
        let mut g = graph(&[
            ("level_mesh", Lifetime::Level),
            ("tex", Lifetime::Level),
            ("global_ui", Lifetime::Global),
            ("tmp", Lifetime::Transient),
        ]);
        g.add_dependency(id("level_mesh"), id("tex")).unwrap();
        g.add_dependency(id("global_ui"), id("tex")).unwrap();
        g.add_dependency(id("tmp"), id("tex")).unwrap();
        // tex has a live global dependent: only the mesh goes
        assert_eq!(g.release_class(Lifetime::Level), vec![id("level_mesh")]);
        assert!(g.lifetime(id("tex")).is_some());
        // dropping the transient does not free it either
        assert_eq!(g.release_class(Lifetime::Transient), vec![id("tmp")]);
        g.remove_dependency(id("global_ui"), id("tex"));
        assert_eq!(g.release_class(Lifetime::Level), vec![id("tex")]);
        assert_eq!(g.len(), 1);
    }

    #[test]
    fn release_class_orders_dependents_first() {
        let mut g = graph(&[("a", Lifetime::Level), ("b", Lifetime::Level)]);
        g.add_dependency(id("a"), id("b")).unwrap();
        assert_eq!(g.release_class(Lifetime::Level), vec![id("a"), id("b")]);
        assert!(g.is_empty());
    }

    #[test]
    fn post_load_runs_once_in_dependency_order() {
        let mut g = graph(&[("model", Lifetime::Level), ("tex", Lifetime::Level)]);
        g.add_dependency(id("model"), id("tex")).unwrap();
        let mut log = Vec::new();
        g.mark_loaded(id("model")).unwrap();
        // tex not loaded yet: model must wait
        assert_eq!(g.run_post_load(|i| log.push(i)), 0);
        g.mark_loaded(id("tex")).unwrap();
        assert_eq!(g.run_post_load(|i| log.push(i)), 2);
        assert_eq!(log, vec![id("tex"), id("model")]);
        assert_eq!(g.run_post_load(|i| log.push(i)), 0);
        assert_eq!(log.len(), 2);
    }
}
