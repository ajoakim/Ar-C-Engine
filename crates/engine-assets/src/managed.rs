//! [`AssetGraph`] driving [`ResidencyManager`] (ADR-0059 amendment, ADR-0064).
//!
//! The two stay separate types; this wrapper keeps them in step so a
//! dependent's load pulls its closure in dependency order, a dependency is not
//! evicted under a resident dependent, and releasing a lifetime class frees
//! the assets through the residency state machine.

use crate::error::AssetError;
use crate::graph::{AssetGraph, Lifetime};
use crate::id::AssetId;
use crate::manager::{AssetClass, ResidencyManager};
use crate::residency::ResidencyState as S;

/// Graph and residency manager that stay consistent.
pub struct ManagedAssets {
    graph: AssetGraph,
    residency: ResidencyManager,
}

impl ManagedAssets {
    /// Wraps a manager (class budgets already set) with an empty graph.
    #[must_use]
    pub fn new(residency: ResidencyManager) -> Self {
        Self {
            graph: AssetGraph::new(),
            residency,
        }
    }

    /// The dependency graph.
    #[must_use]
    pub fn graph(&self) -> &AssetGraph {
        &self.graph
    }

    /// The residency manager, for budgets, uploads and stats.
    #[must_use]
    pub fn residency(&self) -> &ResidencyManager {
        &self.residency
    }

    /// Completes `Generating -> CpuReady` (see [`ResidencyManager::finish_generating`]).
    ///
    /// # Errors
    /// As the manager.
    pub fn finish_generating(&mut self, id: AssetId, request_gen: u64) -> Result<(), AssetError> {
        self.residency.finish_generating(id, request_gen)
    }

    /// Marks a load as failed (see [`ResidencyManager::fail`]).
    ///
    /// # Errors
    /// As the manager.
    pub fn fail(&mut self, id: AssetId) -> Result<(), AssetError> {
        self.residency.fail(id)
    }

    /// Residency manager for the steps this type does not couple to the graph (uploads, budgets).
    pub fn residency_mut(&mut self) -> &mut ResidencyManager {
        &mut self.residency
    }

    /// Adds and tracks an asset.
    ///
    /// # Errors
    /// `AlreadyTracked` or `UnknownClass`; nothing is added on error.
    pub fn add(
        &mut self,
        id: AssetId,
        life: Lifetime,
        class: AssetClass,
    ) -> Result<(), AssetError> {
        self.residency.track(id, class)?;
        if let Err(e) = self.graph.add(id, life) {
            self.residency.untrack(id).expect("just tracked");
            return Err(e);
        }
        Ok(())
    }

    /// Records that `dependent` needs `dependency` (see [`AssetGraph::add_dependency`]).
    ///
    /// # Errors
    /// As the graph.
    pub fn add_dependency(
        &mut self,
        dependent: AssetId,
        dependency: AssetId,
    ) -> Result<(), AssetError> {
        self.graph.add_dependency(dependent, dependency)
    }

    /// Requests `id` and every dependency that is not loaded or in flight,
    /// dependencies first. Returns `(id, request generation)` for each new request.
    ///
    /// # Errors
    /// `UnknownAsset` or a residency error.
    pub fn request_closure(&mut self, id: AssetId) -> Result<Vec<(AssetId, u64)>, AssetError> {
        let mut out = Vec::new();
        for a in self.graph.closure(id)? {
            if matches!(self.residency.state(a), Some(S::Unloaded | S::Failed)) {
                out.push((a, self.residency.request(a)?));
            }
        }
        Ok(out)
    }

    /// `Requested -> Generating`, only once every direct dependency has CPU data.
    ///
    /// # Errors
    /// `DependencyNotReady`, or what [`ResidencyManager::begin_generating`] returns.
    pub fn begin_generating(&mut self, id: AssetId, cpu_bytes: u64) -> Result<(), AssetError> {
        for d in self.graph.dependencies(id) {
            if !matches!(
                self.residency.state(d),
                Some(S::CpuReady | S::Uploading | S::GpuResident)
            ) {
                return Err(AssetError::DependencyNotReady {
                    asset: id,
                    dependency: d,
                });
            }
        }
        self.residency.begin_generating(id, cpu_bytes)
    }

    /// Evicts one asset (`begin_evict` then `finish_evict`) unless a dependent is still resident.
    ///
    /// # Errors
    /// `HasDependents` while a dependent holds data; residency errors otherwise.
    pub fn evict(&mut self, id: AssetId) -> Result<(), AssetError> {
        if self.graph.dependents(id).iter().any(|d| {
            !matches!(
                self.residency.state(*d),
                Some(S::Unloaded | S::Failed) | None
            )
        }) {
            return Err(AssetError::HasDependents(id));
        }
        self.residency.begin_evict(id)?;
        self.residency.finish_evict(id)
    }

    /// Releases a lifetime class (see [`AssetGraph::release_class`]) and frees
    /// each released asset through residency, then stops tracking it.
    /// Returns the released ids, dependents first.
    ///
    /// # Errors
    /// A residency error; the graph has already dropped the ids by then.
    pub fn release_class(&mut self, life: Lifetime) -> Result<Vec<AssetId>, AssetError> {
        let released = self.graph.release_class(life);
        for id in &released {
            if self.residency.state(*id) == Some(S::Uploading) {
                self.residency.abort_upload(*id)?;
            }
            match self.residency.state(*id) {
                Some(S::Requested | S::Generating) => self.residency.cancel(*id)?,
                Some(S::CpuReady | S::GpuResident) => {
                    self.residency.begin_evict(*id)?;
                    self.residency.finish_evict(*id)?;
                }
                Some(S::Evicting) => self.residency.finish_evict(*id)?,
                _ => {}
            }
            self.residency.untrack(*id)?;
        }
        Ok(released)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manager::ClassBudget;

    fn id(k: &str) -> AssetId {
        AssetId::from_key(k).unwrap()
    }

    fn managed() -> ManagedAssets {
        let mut r = ResidencyManager::new(1 << 20);
        r.set_class_budget(
            AssetClass(0),
            ClassBudget {
                cpu_bytes: 1 << 20,
                gpu_bytes: 1 << 20,
            },
        );
        let mut m = ManagedAssets::new(r);
        for (k, l) in [
            ("model", Lifetime::Level),
            ("tex", Lifetime::Level),
            ("ui", Lifetime::Global),
        ] {
            m.add(id(k), l, AssetClass(0)).unwrap();
        }
        m.add_dependency(id("model"), id("tex")).unwrap();
        m.add_dependency(id("ui"), id("tex")).unwrap();
        m
    }

    fn make_gpu_resident(m: &mut ManagedAssets, k: &str) {
        m.residency.begin_generating(id(k), 8).unwrap();
        let g = m.residency.request_generation(id(k)).unwrap();
        m.residency.finish_generating(id(k), g).unwrap();
        m.residency.try_begin_upload(id(k), 8).unwrap();
        m.residency.complete_upload(id(k)).unwrap();
    }

    #[test]
    fn dependent_load_pulls_closure_in_order_and_waits() {
        let mut m = managed();
        let req: Vec<_> = m
            .request_closure(id("model"))
            .unwrap()
            .iter()
            .map(|r| r.0)
            .collect();
        assert_eq!(req, vec![id("tex"), id("model")]);
        // a second call requests nothing new
        assert!(m.request_closure(id("model")).unwrap().is_empty());
        assert!(matches!(
            m.begin_generating(id("model"), 8),
            Err(AssetError::DependencyNotReady { dependency, .. }) if dependency == id("tex")
        ));
        m.begin_generating(id("tex"), 8).unwrap();
        let g = m.residency.request_generation(id("tex")).unwrap();
        m.residency.finish_generating(id("tex"), g).unwrap();
        m.begin_generating(id("model"), 8).unwrap();
    }

    #[test]
    fn dependency_stays_resident_under_a_resident_dependent() {
        let mut m = managed();
        m.request_closure(id("model")).unwrap();
        m.begin_generating(id("tex"), 8).unwrap();
        let g = m.residency.request_generation(id("tex")).unwrap();
        m.residency.finish_generating(id("tex"), g).unwrap();
        m.begin_generating(id("model"), 8).unwrap();
        assert_eq!(
            m.evict(id("tex")),
            Err(AssetError::HasDependents(id("tex")))
        );
        m.residency.cancel(id("model")).unwrap();
        m.evict(id("tex")).unwrap();
        assert_eq!(m.residency().state(id("tex")), Some(S::Unloaded));
    }

    #[test]
    fn release_class_frees_through_residency_and_keeps_shared() {
        let mut m = managed();
        m.request_closure(id("model")).unwrap();
        make_gpu_resident(&mut m, "tex");
        make_gpu_resident(&mut m, "model");
        assert!(m.residency().cpu_used_total() > 0);
        // tex is shared with the global ui, so only the model goes
        assert_eq!(m.release_class(Lifetime::Level).unwrap(), vec![id("model")]);
        assert_eq!(m.residency().state(id("model")), None);
        assert_eq!(m.residency().state(id("tex")), Some(S::GpuResident));
        assert!(m.graph().contains(id("tex")) && !m.graph().contains(id("model")));
        // global ui never leaves with the level; drop its edge, tex goes next sweep
        m.graph.remove_dependency(id("ui"), id("tex"));
        assert_eq!(m.release_class(Lifetime::Level).unwrap(), vec![id("tex")]);
        assert_eq!(m.residency().state(id("tex")), None);
        assert_eq!(m.residency().cpu_used_total(), 0);
        assert!(m.residency().verify_accounting());
    }

    #[test]
    fn release_cancels_in_flight_loads() {
        let mut m = managed();
        m.request_closure(id("model")).unwrap();
        assert_eq!(m.release_class(Lifetime::Level).unwrap(), vec![id("model")]);
        assert_eq!(m.residency().state(id("tex")), Some(S::Requested));
    }
}
