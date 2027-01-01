//! The Trick Guide's data in the game and the mods' changes to it; the screen's natives: trick_guide_natives.rs.
//! Details: docs/hails-additions/31-retail-menus.md#trick-guide-natives
pub use crate::trick_guide_natives::TrickGuideHost;
use skate_core::trick_guide::TrickGuide;
use std::sync::Arc;

/// The loaded Trick Guide data for in-game readers (the tutorial callout's gestures), set when the menu stage loads it.
#[derive(bevy::prelude::Resource, Clone, Default)]
pub struct TrickGuideData(pub Arc<TrickGuide>);

/// Mods' Trick Guide changes (`sdk.menus.trick_guide`), applied in order over the retail guide; `generation` tells
/// the stage to rebuild.
#[derive(bevy::prelude::Resource, Default)]
pub(crate) struct TrickGuideMods {
    layers: Vec<(String, skate_core::trick_guide::EntryKind, skate_core::trick_guide::Key, skate_core::trick_guide::EntryPatch)>,
    pub generation: u64,
}

/// A mod key: a retail record's 16 hex digits, else the id hashed like an Attrib name.
fn mod_key(key: &str) -> skate_core::trick_guide::Key {
    let name = if key.len() == 16 && key.bytes().all(|b| b.is_ascii_hexdigit()) { format!("Hash_{key}") } else { key.to_owned() };
    let numeric = skate_data::attrib_hash::numeric_name(&name);
    u64::from_str_radix(numeric.trim_start_matches("Hash_"), 16).unwrap_or(0)
}

impl TrickGuideMods {
    pub(crate) fn set(&mut self, owner: &str, entry: &str, key: &str, options: Option<skate_mods::menus::TrickGuideOptions>) {
        use skate_core::trick_guide::{EntryKind, EntryPatch, Slot};
        let kind = match entry {
            "category" => EntryKind::Category,
            "subcategory" => EntryKind::Subcategory,
            _ => EntryKind::Trick,
        };
        let key = mod_key(key);
        self.layers.retain(|(o, k, id, _)| !(o == owner && *k == kind && *id == key));
        if let Some(o) = options {
            let patch = EntryPatch {
                label: o.label,
                description: o.description,
                slots: o.slots.map(|s| s.iter().map(|s| Slot { gesture: s.gesture, button: s.button, connector: s.connector }).collect()),
                animation: o.animation,
                camera_track: o.camera_track,
                parent: o.parent.as_deref().map(mod_key),
                order: o.order,
                has_tricks: o.has_tricks,
                position: o.position.map(|p| p as usize),
                hidden: o.hidden,
            };
            self.layers.push((owner.to_owned(), kind, key, patch));
        }
        self.generation += 1;
    }
    pub(crate) fn clear_owner(&mut self, owner: &str) {
        let before = self.layers.len();
        self.layers.retain(|(o, ..)| o != owner);
        if self.layers.len() != before {
            self.generation += 1;
        }
    }
    pub(crate) fn clear(&mut self) {
        if !self.layers.is_empty() {
            self.layers.clear();
            self.generation += 1;
        }
    }
    /// The retail guide with every mod layer applied.
    pub(crate) fn apply(&self, base: &TrickGuide) -> TrickGuide {
        let mut guide = base.clone();
        for (_, kind, key, patch) in &self.layers {
            guide.apply(*kind, *key, patch);
        }
        guide
    }
}
