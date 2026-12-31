//! Clothes and skin get dirty in a bail, the local skater's and the NPCs' in created looks:
//! docs/hails-additions/57-dirt-after-bails.md
use crate::living_world::{npc_outfits::NpcOutfit, npc_sim::NpcSim};
use bevy::prelude::*;
use skate_core::career_stats::BailRecord;
use skate_core::dirt::{BodyDirt, Dirt, Tuning};
use skate_core::hall_of_meat::BONES;
use skate_mods::world_tuning::DirtPatch;

/// Create-a-Skater opened: its session starts clean (score input +2788 bit 0x01000000).
pub(crate) static WASH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Resource, Default)]
pub(crate) struct SkaterDirt {
    dirt: Dirt,
    /// The mods' values, over the disc's (world tuning domain "dirt"); for the NPCs too.
    pub tuning: DirtPatch,
    shown: Tuning,
}

/// One NPC's dirt; it stays with the NPC while its physics body comes and goes.
#[derive(Component, Default)]
pub(crate) struct NpcDirt {
    body: BodyDirt,
    /// `NpcSim::steps` at the last tick (0 without a body).
    steps: u32,
}

impl NpcDirt {
    /// `sim`: the body's step count and its impacts while it bails; None for an NPC without a body.
    fn tick(&mut self, sim: Option<(u32, Option<[f32; BONES]>)>, bones: Option<&skate_core::hall_of_meat::Tuning>, tuning: &Tuning, ticks: f32) {
        let steps = sim.map_or(0, |s| s.0);
        // A body that did not step still holds its last contacts.
        if sim.is_some() && steps == self.steps {
            return;
        }
        self.steps = steps;
        self.body.tick(sim.and_then(|s| s.1).as_ref(), bones, tuning, ticks);
    }
}

impl SkaterDirt {
    pub(crate) fn tick(&mut self, injuries: Option<&[i8; BONES]>, physics: Option<&crate::physics::GamePhysics>, dt: f32) {
        self.shown = self.values(physics.map(|p| p.settings.dirt));
        if self.enabled() {
            self.dirt.tick(injuries, &self.shown, dt * BailRecord::TICK_RATE);
        } else {
            self.dirt.clear();
        }
    }

    pub(crate) fn enabled(&self) -> bool {
        self.tuning.enabled.unwrap_or(true)
    }

    /// The disc's values with the mods' over them.
    pub(crate) fn values(&self, disc: Option<Tuning>) -> Tuning {
        let disc = disc.unwrap_or_default();
        Tuning {
            rise: self.tuning.rise.unwrap_or(disc.rise),
            full: self.tuning.full.unwrap_or(disc.full),
            fade: self.tuning.fade.unwrap_or(disc.fade),
        }
    }

    pub(crate) fn amount(&self) -> f32 {
        self.dirt.amount(&self.shown)
    }

    pub(crate) fn clear(&mut self) {
        self.dirt.clear();
    }
}

pub(crate) struct DirtPlugin;

impl Plugin for DirtPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SkaterDirt>()
            .add_systems(FixedUpdate, track_npcs.after(crate::living_world::npc_sim::simulate).run_if(crate::replay::world_live))
            .add_systems(Update, (show.after(crate::customiser_parts::update), show_npcs.after(crate::living_world::npc_outfits::present_outfits)));
    }
}

/// As `career_stats_host::track` does for the player, from each NPC's own body.
fn track_npcs(
    mut npcs: Query<(&mut NpcDirt, Option<&NpcSim>, Has<crate::autopilot::Possessed>)>,
    dirt: Res<SkaterDirt>,
    physics: Option<Res<crate::physics::GamePhysics>>,
    transition: Option<Res<crate::map_transition::MapTransition>>,
    time: Res<Time<Fixed>>,
) {
    if npcs.is_empty() || transition.is_some_and(|t| t.busy()) {
        return;
    }
    let tuning = dirt.values(physics.as_ref().map(|p| p.settings.dirt));
    let bones = physics.as_ref().and_then(|p| p.settings.hall_of_meat.as_ref());
    let ticks = time.delta_secs() * BailRecord::TICK_RATE;
    for (mut npc, sim, possessed) in &mut npcs {
        if dirt.enabled() {
            // The autopilot's NPC steps the player's body, not its own.
            let sim = sim.filter(|_| !possessed).map(|s| (s.steps, s.bail_impacts()));
            npc.tick(sim, bones, &tuning, ticks);
        } else {
            npc.body = BodyDirt::default();
        }
    }
}

fn show_npcs(
    mut npcs: Query<(&mut NpcOutfit, &NpcDirt)>,
    dirt: Res<SkaterDirt>,
    physics: Option<Res<crate::physics::GamePhysics>>,
    materials: Option<ResMut<Assets<crate::customiser_material::SkaterMaterial>>>,
) {
    let Some(mut materials) = materials.filter(|_| !npcs.is_empty()) else { return };
    let tuning = dirt.values(physics.map(|p| p.settings.dirt));
    for (mut outfit, npc) in &mut npcs {
        let amount = npc.body.dirt.amount(&tuning);
        if outfit.dirt_shown() != amount {
            outfit.set_dirt(amount, &mut materials);
        }
    }
}

fn show(
    mut dirt: ResMut<SkaterDirt>,
    parts: Option<Res<crate::customiser_parts::Parts>>,
    materials: Option<ResMut<Assets<crate::customiser_material::SkaterMaterial>>>,
    customiser: Option<Res<crate::customiser::Customiser>>,
) {
    if WASH.swap(false, std::sync::atomic::Ordering::Relaxed) || customiser.is_some_and(|c| c.open) {
        dirt.clear();
    }
    if let (Some(parts), Some(mut materials)) = (parts, materials) {
        parts.set_dirt(dirt.amount(), &mut materials);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bones() -> skate_core::hall_of_meat::Tuning {
        let mut bone = skate_core::hall_of_meat::Bone::default();
        bone.levels[0].1 = 5.0;
        skate_core::hall_of_meat::Tuning { bones: [bone; BONES], impact_scale: 0.5, floor: 1.0, decay: 0.5 }
    }

    #[test]
    fn an_npc_gets_dirty_only_while_its_body_steps_and_fades_without_one() {
        let (b, t) = (bones(), Tuning::default());
        let mut hit = [0.0; BONES];
        hit[6] = 10.0;
        let mut npc = NpcDirt::default();
        npc.tick(Some((0, Some(hit))), Some(&b), &t, 1.0);
        assert_eq!(npc.body, BodyDirt::default(), "a pooled body that has not stepped yet");
        npc.tick(Some((1, Some(hit))), Some(&b), &t, 50.0);
        let half = npc.body.clone();
        npc.tick(Some((1, Some(hit))), Some(&b), &t, 50.0);
        assert_eq!(npc.body, half, "a body that stands still adds nothing");
        npc.tick(Some((2, Some(hit))), Some(&b), &t, 50.0);
        assert_eq!(npc.body.dirt.amount(&t), 1.0);
        npc.tick(None, Some(&b), &t, 5000.0);
        assert!((npc.body.dirt.amount(&t) - 0.5).abs() < 0.01, "fades on the replay tier");
        npc.tick(Some((1, None)), Some(&b), &t, 6000.0);
        assert_eq!(npc.body, BodyDirt::default(), "a new body counts from 1 again");
    }

    #[test]
    fn a_mods_values_go_over_the_discs_and_disabled_is_clean() {
        let mut d = SkaterDirt { tuning: DirtPatch { full: Some(50.0), ..default() }, ..default() };
        let disc = Tuning { fade: 0.02, ..default() };
        assert_eq!(d.values(Some(disc)), Tuning { rise: 1.0, full: 50.0, fade: 0.02 });
        let mut level = [-1; BONES];
        level[6] = 0;
        d.tick(Some(&level), None, 1.0);
        assert_eq!(d.amount(), 1.0);
        d.tuning.enabled = Some(false);
        d.tick(Some(&level), None, 1.0);
        assert_eq!(d.amount(), 0.0);
    }
}
