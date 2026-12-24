//! Gameplay rumble sources on the player's pad (rows from vault class `rumble`); mods: `sdk.input.rumble_source`.
//! Details: docs/hails-additions/23-input-controllers.md#gameplay-rumble-sources
use bevy::prelude::*;
use skate_core::rumble::sources::{
    curve_from_record, tick, Frame, RowOverride, Source, SourceRow, SourceTuning, SurfaceTables, GRIND_CLASS_KEYS,
    PHYSICS_MODE_KEYS,
};
use skate_data::collections::Collections;
use std::collections::{BTreeMap, BTreeSet};

const CLASS: &str = "rumble";
const SURFACE_CLASS: &str = "rumble_surface";
const EXTRAS: [&str; 4] =
    ["Hash_A28EE2F8DF85F6D8", "Hash_B43F2EA4E2F2550F", "Hash_1501B71336331431", "Hash_F26E9D3D8984DE4F"];

#[derive(Resource, Default)]
pub(crate) struct GameplayRumble {
    rows: BTreeMap<Source, SourceRow>,
    pub surfaces: SurfaceTables,
    pub tuning: SourceTuning,
    /// Mod changes by source: (owner mod, change). One mod per source.
    overrides: BTreeMap<Source, (String, RowOverride)>,
    last_tick: Option<u64>,
    live: BTreeSet<Source>,
}

fn curve(c: &Collections, key: &str, field: &str) -> Result<skate_core::point_graph::PointGraph<8>, String> {
    let words = c.words::<20>(CLASS, key, field)?;
    curve_from_record(&words).ok_or_else(|| format!("{key}/{field}: bad curve"))
}

pub(crate) fn load_row(c: &Collections, key: &str) -> Result<SourceRow, String> {
    let b = |f: &str| c.boolean(CLASS, key, f);
    let f = |f: &str| c.float(CLASS, key, f);
    Ok(SourceRow {
        enabled: b("enabled")?,
        surface: b("Hash_6601C6A073C82AB3")?,
        low_curve: b("Hash_BFC317E55D999647")?,
        high_curve: b("Hash_7EB32E0A819DBF81")?,
        input_min: f("Hash_BF82A9EB96EA1FD8")?,
        input_max: f("Hash_9865C7D2DF12EE20")?,
        scale: f("Hash_82894E59A97B8A0C")?,
        second_vector: b("Hash_3AEF41AC6A0594BE")?,
        decay: curve(c, key, "Hash_8DE15FF5C1D21917")?,
        high: curve(c, key, "Hash_D647B1613B2C1516")?,
        low: curve(c, key, "Hash_933D7106FD055ADA")?,
        extras: EXTRAS.iter().filter_map(|k| f(k).ok().map(|v| ((*k).to_owned(), v))).collect(),
    })
}

pub(crate) fn load_surfaces(c: &Collections) -> SurfaceTables {
    let vector = |row: &str, key: u64| {
        c.words::<3>(SURFACE_CLASS, row, &format!("Hash_{key:016X}")).map(|w| w.map(f32::from_bits))
    };
    let mut t = SurfaceTables::default();
    for (mode, key) in PHYSICS_MODE_KEYS {
        match vector("physics", key) {
            Ok(v) => drop(t.physics.insert(mode, v)),
            Err(e) => warn!("RUMBLE surface physics mode {mode}: {e}"),
        }
    }
    for (class, key) in GRIND_CLASS_KEYS.into_iter().enumerate() {
        match vector("grind", key) {
            Ok(v) => drop(t.grind.insert(class as u32, v)),
            Err(e) => warn!("RUMBLE surface grind class {class}: {e}"),
        }
    }
    t
}

impl GameplayRumble {
    pub(crate) fn from_collections(c: &Collections) -> Self {
        let mut out = Self { surfaces: load_surfaces(c), ..Self::default() };
        for source in Source::ALL {
            match load_row(c, source.name()) {
                Ok(row) => drop(out.rows.insert(source, row)),
                Err(e) => warn!("RUMBLE source {}: {e}", source.name()),
            }
        }
        out
    }

    fn effective(&self) -> BTreeMap<Source, SourceRow> {
        self.rows
            .iter()
            .map(|(s, row)| (*s, self.overrides.get(s).map_or_else(|| row.clone(), |(_, o)| o.apply(row))))
            .collect()
    }

    /// A mod's change to a source's row (None = back to the row); a source another mod changed is refused.
    pub(crate) fn set_override(&mut self, owner: &str, name: &str, change: Option<RowOverride>) -> Result<(), String> {
        let source = Source::from_name(name).ok_or_else(|| format!("unknown rumble source {name}"))?;
        if self.overrides.get(&source).is_some_and(|(o, _)| o != owner) {
            return Err(format!("rumble source {name} is changed by another mod"));
        }
        info!("RUMBLE source {name}: {} by mod {owner}", if change.is_some() { "changed" } else { "restored" });
        match change {
            Some(c) => drop(self.overrides.insert(source, (owner.to_owned(), c))),
            None => drop(self.overrides.remove(&source)),
        }
        Ok(())
    }

    pub(crate) fn stop_owner(&mut self, owner: &str) {
        self.overrides.retain(|_, (o, _)| o != owner);
    }

    pub(crate) fn clear_mods(&mut self) {
        self.overrides.clear();
    }

    /// One sim tick's posts for a player's PhysOut fields.
    fn posts(&mut self, frame: &Frame) -> Vec<(Source, skate_core::rumble::Rumble)> {
        let posts = tick(&self.effective(), frame, &self.tuning);
        let now: BTreeSet<Source> = posts.iter().map(|p| p.0).collect();
        for s in now.symmetric_difference(&self.live) {
            info!("RUMBLE source {} {}", s.name(), if now.contains(s) { "live" } else { "quiet" });
        }
        self.live = now;
        posts
    }
}

/// `sdk.input.rumble_source` options as a row change.
pub(crate) fn row_override(o: skate_mods::RumbleSourceOptions) -> RowOverride {
    let curve = |c: skate_mods::RumbleCurve| skate_core::point_graph::PointGraph { x: c.x, y: c.y };
    RowOverride {
        enabled: o.enabled,
        surface: o.surface,
        low_curve: o.low_curve,
        high_curve: o.high_curve,
        second_vector: o.second_vector,
        input_min: o.input_min,
        input_max: o.input_max,
        scale: o.scale,
        decay: o.decay.map(curve),
        high: o.high.map(curve),
        low: o.low.map(curve),
    }
}

pub(crate) fn load(config:Option<Res<crate::config::Config>>, mut commands: Commands) {
    let Some(config) = config else { return };
    match Collections::load(&config.asset_root) {
        Ok(c) => {
            let g = GameplayRumble::from_collections(&c);
            for s in Source::ALL {
                if let Some(why) = s.missing() {
                    info!("RUMBLE source {} inactive (NOT RETAIL YET: {why})", s.name());
                }
            }
            commands.insert_resource(g);
        }
        Err(e) => warn!("RUMBLE gameplay sources: stock collections: {e}"),
    }
}

fn frame(skater: &crate::physics::SkaterRuntime) -> Frame {
    let p = &skater.player_input.physical;
    let v = p.off_board.vector_64.map(f32::from_bits);
    Frame {
        board_speed: p.skateboard.scalar_164,
        state_54: skater.player_state.state_flags[54 - 52],
        offboard_320: p.off_board.flag_320 != 0,
        offboard_32: p.off_board.scalar_32,
        offboard_64: [v[0], v[1], v[2]],
    }
}

/// 825973D8 -> 8259E3D0 once per sim tick for the local player, on the player's pad.
pub(crate) fn update(
    physics: Option<Res<crate::physics::GamePhysics>>,
    skater: Option<Res<crate::physics::SkaterRuntime>>,
    controllers: Res<crate::input::ControllerInput>,
    gameplay: Option<ResMut<GameplayRumble>>,
    mut out: ResMut<super::RumbleOutput>,
) {
    let (Some(physics), Some(skater), Some(mut gameplay)) = (physics, skater, gameplay) else { return };
    if gameplay.last_tick == Some(physics.ticks) {
        return;
    }
    gameplay.last_tick = Some(physics.ticks);
    let Some(pad) = controllers.active_slot() else { return };
    for (source, rumble) in gameplay.posts(&frame(&skater)) {
        out.start(pad, source.channel(), rumble);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(t: &str, data: &str) -> serde_json::Value {
        serde_json::json!({"type": t, "data": data})
    }

    /// The exported retail rows (default, offboard_landing, deck_brake) and two `rumble_surface` vectors, under
    /// their numeric keys, so the names resolve only if the hashes match.
    fn vault() -> Collections {
        let (b, f, g) = ("EA::Reflection::Bool", "EA::Reflection::Float", "Sk8::PointNegGraphData8");
        let zero = "0".repeat(160);
        serde_json::from_value(serde_json::json!({"version": 1, "collections": [
            {"class": "Hash_E34B3BACEEAF190B", "key": "default", "parent": "", "source": "fixture", "sha256": "", "fields": {
                "Hash_174D152A561ED4CE": field(f, "3F800000"), "Hash_3AEF41AC6A0594BE": field(b, "00000000"),
                "Hash_6601C6A073C82AB3": field(b, "00"), "Hash_7EB32E0A819DBF81": field(b, "00"),
                "Hash_82894E59A97B8A0C": field(f, "3F800000"), "Hash_8DE15FF5C1D21917": field(g, &zero),
                "Hash_933D7106FD055ADA": field(g, &zero), "Hash_9865C7D2DF12EE20": field(f, "00000000"),
                "Hash_BF82A9EB96EA1FD8": field(f, "00000000"), "Hash_BFC317E55D999647": field(b, "00"),
                "Hash_D647B1613B2C1516": field(g, &zero), "enabled": field(b, "01")}},
            {"class": "Hash_E34B3BACEEAF190B", "key": "Hash_C39B01DE7FBC5F9D", "parent": "default", "source": "fixture", "sha256": "", "fields": {
                "Hash_174D152A561ED4CE": field(f, "3F800000"), "Hash_6601C6A073C82AB3": field(b, "00"),
                "Hash_7EB32E0A819DBF81": field(b, "01"), "Hash_82894E59A97B8A0C": field(f, "3F333333"),
                "Hash_8DE15FF5C1D21917": field(g, "00000000404000003F80000041A00000000000003E1E6FBB3EB9F4543F0140353F1FAFF33F4AA1C73F67D14E3F80000041A0000041806DB6415CEA0C414C6666413324944123999A410B507540F3A83B"),
                "Hash_933D7106FD055ADA": field(g, "000000003DF5C28F3F8000003F800000000000003E8215B03EE6FBD63F0DC24B3F2586413F3C0A023F60500D3F7E550D3DF5C28F3EAFB06A3EE99E473F2B851F3F4BB3EF3F5255CB3F67A5383F800000"),
                "Hash_9865C7D2DF12EE20": field(f, "41000000"), "Hash_BF82A9EB96EA1FD8": field(f, "40000000"),
                "Hash_BFC317E55D999647": field(b, "01"),
                "Hash_D647B1613B2C1516": field(g, "00000000000000003F8000003F800000000000003E0A6C643EB19D993EF0FD823F1EDA7A3F48215C3F697C3F3F8000003E57C57D3E5075053E36DB6C3E41D41C3E6666663E9D41D63EB8AF8B3EBC57C4"),
                "enabled": field(b, "01")}},
            {"class": "Hash_E34B3BACEEAF190B", "key": "Hash_3492821DFA121A9C", "parent": "default", "source": "fixture", "sha256": "", "fields": {
                "Hash_174D152A561ED4CE": field(f, "40000000"), "Hash_6601C6A073C82AB3": field(b, "00"),
                "Hash_7EB32E0A819DBF81": field(b, "01"), "Hash_82894E59A97B8A0C": field(f, "3F333333"),
                "Hash_8DE15FF5C1D21917": field(g, "00000000000000003F800000412000003B5578EA3E11182E3E7F2A893EC676673F00D5783F20F0283F500D583F8000004120000041200000412000004120000041200000412000004120000041200000"),
                "Hash_933D7106FD055ADA": field(g, "00000000000000003F8000003F800000000000003DB773E93E79E79D3EEA28A43F1596593F3249253F5965963F8000003E5B6DB63E7C57C13E9229843EB3E4553EC1BAD03EC60DD63EC8A60E3ECCF913"),
                "Hash_9865C7D2DF12EE20": field(f, "41A00000"), "Hash_BF82A9EB96EA1FD8": field(f, "3F000000"),
                "Hash_BFC317E55D999647": field(b, "01"),
                "Hash_D647B1613B2C1516": field(g, "00000000000000003F8000003F800000000000003DF37DE93E8716853EC9CC4C3F06410B3F2EB2733F4536343F8000003F1249253F2000003F2CCCCD3F35F15F3F3B6DB83F4000003F4DD67C3F800000"),
                "enabled": field(b, "01")}},
            {"class": "Hash_411498F11DA46A57", "key": "physics", "parent": "", "source": "fixture", "sha256": "", "fields": {
                "Hash_22B4F2FC54FEB29B": field("Sk8::Input::tRumbleInfo", "400000003F00000040A00000"),
                "Hash_BFE8C265A2A6D17D": field("Sk8::Input::tRumbleInfo", "000000003F99999A41700000")}},
        ]}))
        .unwrap()
    }

    #[test]
    fn the_retail_rows_load_by_source_name_with_default_inheritance() {
        let g = GameplayRumble::from_collections(&vault());
        assert_eq!(g.rows.keys().copied().collect::<Vec<_>>(), [Source::DeckBrake, Source::OffboardLanding]);
        let o = &g.rows[&Source::OffboardLanding];
        assert!(o.enabled && o.low_curve && o.high_curve && !o.surface && !o.second_vector);
        assert_eq!([o.input_min, o.input_max, o.scale], [2.0, 8.0, f32::from_bits(0x3F33_3333)]);
        assert_eq!(o.decay.y[0], 20.0);
        let d = &g.rows[&Source::DeckBrake];
        assert_eq!([d.input_min, d.input_max], [0.5, 20.0]);
        assert!(!d.second_vector, "3AEF comes from the default row");
        assert_eq!(g.surfaces.physics_mode(2), [2.0, 0.5, 5.0]);
        assert_eq!(g.surfaces.physics_mode(13), [2.0, 0.5, 5.0], "mode 13 shares mode 2's field");
        assert_eq!(g.surfaces.physics_mode(1), [0.0, 1.2, 15.0]);
    }

    #[test]
    fn a_mod_override_changes_only_its_source_and_goes_with_the_mod() {
        let mut g = GameplayRumble::from_collections(&vault());
        let f = Frame { board_speed: 10.0, state_54: true, offboard_320: true, offboard_64: [5.0, 0.0, 0.0], ..Frame::default() };
        let before = g.posts(&f);
        assert_eq!(before.len(), 2);
        g.set_override("a", "offboard_landing", Some(RowOverride { scale: Some(0.0), ..RowOverride::default() })).unwrap();
        assert!(g.set_override("b", "offboard_landing", None).is_err(), "one mod per source");
        assert!(g.set_override("a", "nope", None).is_err());
        let after = g.posts(&f);
        assert_eq!(after, before[..1], "only deck_brake is left, unchanged");
        g.stop_owner("a");
        assert_eq!(g.posts(&f), before);
    }
}
