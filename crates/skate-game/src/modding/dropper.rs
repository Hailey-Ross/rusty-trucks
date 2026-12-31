//! `sdk.dropper`: a mod's prop files, checked before the catalog takes them (docs/hails-additions/59-custom-props.md).
use super::Mods;
use crate::custom_props::{self, CustomProp};
use bevy::prelude::*;
use skate_mods::dropper::DropperProp;
use std::path::Path;

const MAX_MODEL_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TRIANGLES: usize = 4096;

pub(super) fn add(world: &mut World, mods: &Mods, owner: &str, id: &str, options: DropperProp) -> Result<(), String> {
    options.check(id)?;
    if custom_props::unchanged(world, owner, id, &options) {
        return Ok(());
    }
    let root = &mods.manager.packages.get(owner).ok_or("dropper: missing package")?.root;
    let triangles = solid(root, id, &options)?;
    let model = super::graphics::asset_path(mods, owner, &options.model)?;
    let prop = CustomProp::new(owner, id, options, triangles, model);
    custom_props::add(world, prop)
}

/// The solid triangles; the model is read too, so a broken one is refused here.
fn solid(root: &Path, id: &str, options: &DropperProp) -> Result<Vec<[[f32; 3]; 3]>, String> {
    let read = |field: &str, path: &str| -> Result<Vec<[[f32; 3]; 3]>, String> {
        let failed = |e: String| format!("dropper {id}.{field}: \"{path}\": {e}");
        let bytes = skate_mods::read_bounded(root, path, MAX_MODEL_BYTES).map_err(failed)?;
        crate::living_world::vehicle_shapes::glb_triangles(&bytes, MAX_TRIANGLES).map_err(failed)
    };
    let model = read("model", &options.model)?;
    if model.is_empty() {
        return Err(format!("dropper {id}.model: \"{}\" has no triangles", options.model));
    }
    let (own, triangles) = match &options.collision {
        Some(path) => (true, read("collision", path)?),
        None => (false, model),
    };
    if triangles.len() > MAX_TRIANGLES {
        return Err(if own {
            format!("dropper {id}.collision: more than {MAX_TRIANGLES} triangles")
        } else {
            format!("dropper {id}.model: more than {MAX_TRIANGLES} triangles is too many to be solid; name a simpler GLB in `collision`")
        });
    }
    if triangles.is_empty() {
        return Err(format!("dropper {id}.collision: no triangles"));
    }
    Ok(triangles)
}
