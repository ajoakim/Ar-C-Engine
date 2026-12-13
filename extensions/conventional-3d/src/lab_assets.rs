//! The lab's materials and models as graph-driven assets (ADR-0064).
//!
//! Every named material and every model slot is an asset (`materials/<name>`,
//! `models/<file>`, ids from [`material_asset_id`] and [`model_asset_id`], the same ids scene files
//! use). A model that wears a named material depends on it, so the material loads first. Loading
//! walks `Requested -> Generating -> CpuReady` in the [`ManagedAssets`] and a sheet unload frees
//! everything through [`LoadedSheet::release`]. Scene files are checked with [`LoadedSheet::resolver`].

use std::path::Path;
use std::sync::Arc;

use engine_sdk::{
    AssetClass, AssetId, ClassBudget, Lifetime, ManagedAssets, ResidencyManager, ResidencyState,
};

use crate::lab::{LabError, Sheet};
use crate::lab_mesh::{load_model, material_asset_id, model_asset_id};
use crate::material_file::{MaterialData, load_material_named};

const CLASS: AssetClass = AssetClass(0);

/// Loaded slot content and the asset bookkeeping behind it.
pub struct LoadedSheet {
    /// One entry per `sheet.materials` slot, as [`crate::lab::load_sheet_slots`] returns.
    pub materials: Arc<Vec<MaterialData>>,
    /// Graph and residency of the sheet's assets.
    pub assets: ManagedAssets,
}

fn tex_bytes(m: &MaterialData) -> u64 {
    [
        &m.albedo,
        &m.normal,
        &m.roughness,
        &m.metallic,
        &m.ao,
        &m.height,
    ]
    .into_iter()
    .flatten()
    .map(|t| t.rgba8.len() as u64)
    .sum()
}

impl LoadedSheet {
    /// True when `uuid` is the id of one of the sheet's assets; the resolver for
    /// [`engine_sdk::load_scene_checked`].
    pub fn resolver(&self) -> impl Fn(engine_sdk::Uuid) -> bool + '_ {
        |u| self.assets.graph().contains(AssetId::from_uuid(u))
    }

    /// Frees every asset of the sheet through residency; returns how many.
    ///
    /// # Errors
    /// [`LabError::Asset`] if a residency step is refused.
    pub fn release(&mut self) -> Result<usize, LabError> {
        Ok(self.assets.release_class(Lifetime::Level)?.len())
    }

    /// Residency state of an asset of the sheet.
    #[must_use]
    pub fn state(&self, id: AssetId) -> Option<ResidencyState> {
        self.assets.residency().state(id)
    }
}

/// Request `id` (already added), run `work`, then account its bytes and mark it `CpuReady`.
/// A failed `work` leaves the asset `Failed` and returns the error.
fn load<T>(
    assets: &mut ManagedAssets,
    id: AssetId,
    work: impl FnOnce() -> Result<(T, u64), LabError>,
) -> Result<T, LabError> {
    let mut generation = 0;
    for (a, g) in assets.request_closure(id)? {
        if a == id {
            generation = g;
        }
    }
    match work() {
        Ok((v, bytes)) => {
            assets.begin_generating(id, bytes)?;
            assets.finish_generating(id, generation)?;
            Ok(v)
        }
        Err(e) => {
            assets.fail(id)?;
            Err(e)
        }
    }
}

/// [`crate::lab::load_sheet_slots`] with the asset bookkeeping kept.
///
/// # Errors
/// The first material or model that fails (its asset is marked failed), or [`LabError::Asset`].
pub fn load_sheet_assets(
    sheet: &Sheet,
    materials_dir: &Path,
    models_dir: &Path,
) -> Result<LoadedSheet, LabError> {
    let mut residency = ResidencyManager::new(u64::MAX);
    let all = ClassBudget {
        cpu_bytes: u64::MAX,
        gpu_bytes: u64::MAX,
    };
    residency.set_class_budget(CLASS, all);
    let mut assets = ManagedAssets::new(residency);
    let mut named: Vec<(AssetId, MaterialData)> = Vec::new();
    let mut materials = Vec::with_capacity(sheet.materials.len());
    for (i, name) in sheet.materials.iter().enumerate() {
        let mat_id = material_asset_id(name)?;
        // The named material, loaded once and shared by every slot that wears it.
        let mut ensure_named = |assets: &mut ManagedAssets| -> Result<MaterialData, LabError> {
            if let Some((_, m)) = named.iter().find(|(a, _)| *a == mat_id) {
                return Ok(m.clone());
            }
            if !assets.graph().contains(mat_id) {
                assets.add(mat_id, Lifetime::Level, CLASS)?;
            }
            let m = load(assets, mat_id, || {
                let m = load_material_named(materials_dir, name).map_err(|source| {
                    LabError::Material {
                        name: name.clone(),
                        source,
                    }
                })?;
                let bytes = tex_bytes(&m);
                Ok((m, bytes))
            })?;
            named.push((mat_id, m.clone()));
            Ok(m)
        };
        let Some(slot) = sheet.models.get(i).and_then(Option::as_ref) else {
            materials.push(ensure_named(&mut assets)?);
            continue;
        };
        let top = model_asset_id(&slot.file)?;
        let first_use = !assets.graph().contains(top);
        if first_use {
            assets.add(top, Lifetime::Level, CLASS)?;
        }
        // Wearing the named material is a dependency: it loads before the model.
        let mut own = if slot.file_material {
            None
        } else {
            let m = ensure_named(&mut assets)?;
            assets.add_dependency(top, mat_id)?;
            Some(m)
        };
        let model = if first_use {
            load(&mut assets, top, || {
                let m = load_model(models_dir, &slot.file)?;
                let bytes = std::mem::size_of_val(m.mesh.tris.as_slice()) as u64;
                Ok((m, bytes))
            })?
        } else {
            // the same file in an earlier slot: its asset is loaded, read it for this slot
            load_model(models_dir, &slot.file)?
        };
        if own.is_none() {
            own = model.material.clone();
        }
        let mut m = match own {
            Some(m) => m,
            // the file carries no material: discovered only now, so the dependency is added now
            None => {
                let m = ensure_named(&mut assets)?;
                assets.add_dependency(top, mat_id)?;
                m
            }
        };
        m.mesh = Some(std::sync::Arc::new(model.mesh));
        materials.push(m);
    }
    Ok(LoadedSheet {
        materials: Arc::new(materials),
        assets,
    })
}
