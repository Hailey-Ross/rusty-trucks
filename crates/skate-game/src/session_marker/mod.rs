//! Manual session markers. Automatic bail recovery owns a different checkpoint.
mod effect;
mod hud;
pub(crate) mod noise;
mod state;
mod validation;
use crate::{
    app::SimulationSet,
    input::ControllerInput,
    map_transition::CurrentMap,
    physics::{GamePhysics, SkaterRuntime},
};
use bevy::prelude::*;
use skate_core::physics::{board::BodyId, skeleton_animation_record::AnimationPartTransform};

#[derive(Clone, Copy, Debug)]
struct Marker {
    transform: AnimationPartTransform,
    on_board: bool,
    foot_forward: bool,
    generation: u64,
}

impl SessionMarker {
    /// A marker set by game code (cMsgSetSessionMarker 0x9A96B5F7, b422), e.g. the Object Dropper's close (825CB440).
    pub(crate) fn set(&mut self, transform: AnimationPartTransform, on_board: bool, generation: u64) {
        self.marker = Some(Marker { transform, on_board, foot_forward: false, generation });
        info!("SESSION_MARKER set at {:?}", &transform[3][..3]);
    }
}

#[derive(Resource, Default)]
pub(crate) struct SessionMarker {
    marker: Option<Marker>,
    hold: state::Hold,
    generation: u64,
    pub visible: bool,
    pub can_place: bool,
    pub can_return: bool,
    pub progress: f32,
    blocked_until_release: bool,
    ui_time: f64,
    last_batch: u64,
    /// The modifier (LB) as last seen: its press opens the marker menu (retail's cellphone
    /// activate sound, `ui_audio::SessionMarkerAction::Opened`).
    modifier: bool,
    /// The phone closed itself (82668998 after a row action) while LB is still held; it reopens on the next press.
    phone_closed: bool,
    /// Row 2 (B) offers Place Photographer: an anywhere photo armed the photographer (82661128).
    pub photographer_row: bool,
}

pub(crate) struct SessionMarkerPlugin;
impl Plugin for SessionMarkerPlugin {
    fn build(&self, app: &mut App) {
        let root = &app.world().resource::<crate::config::Config>().asset_root;
        match validation::Validation::load(root) {
            Ok(settings) => {
                app.insert_resource(settings);
            }
            Err(e) => {
                error!("Session marker validation data: {e}");
                return;
            }
        }
        app.init_resource::<SessionMarker>()
            .add_systems(
                PreUpdate,
                suspend.after(crate::map_transition::MapTransitionSet),
            )
            .add_systems(
                FixedUpdate,
                update
                    .after(SimulationSet::Input)
                    .before(SimulationSet::Controls)
                    .run_if(crate::graphics_menu::gameplay_active),
            )
            .add_systems(Update, publish_teleport_effect.before(crate::ui_audio::UiAudioSet));
        hud::install(app);
        effect::install(app);
    }
}

fn suspend(
    mut marker: ResMut<SessionMarker>,
    map: Res<CurrentMap>,
    menu: Res<crate::graphics_menu::Menu>,
    replay: Res<crate::replay::Replay>,
    time: Res<Time<Real>>,
) {
    if marker.generation != map.generation {
        *marker = SessionMarker {
            generation: map.generation,
            blocked_until_release: true,
            ..default()
        };
    }
    if !crate::graphics_menu::gameplay_active(Some(menu)) || replay.active {
        marker.hold.cancel();
        marker.visible = false;
        marker.progress = 0.;
        marker.blocked_until_release = true;
        marker.ui_time = 0.;
    } else if !marker.blocked_until_release {
        // PlayerUI runs on the UI clock, independently of physics substeps.
        marker.ui_time += time.delta_secs_f64();
    }
}

/// The hold's teleport effect amount for the frame's readers (`ui_audio::TeleportEffect`: the screen
/// static and the skater's Class_Treatment). PlayerUI sends `cMsgTeleportEffectAmount` on each UI tick
/// of the hold and on the relocation tick and two more (progress 1); `progress` is 0 on every other
/// tick, and the last tick's value holds until the next.
fn publish_teleport_effect(session: Res<SessionMarker>, effect: Option<ResMut<crate::ui_audio::TeleportEffect>>) {
    let Some(mut effect) = effect else { return };
    let amount = (session.progress > 0.).then_some(session.progress);
    if effect.engine != amount {
        effect.engine = amount;
    }
}

fn update(
    mut session: ResMut<SessionMarker>,
    input: Res<ControllerInput>,
    map: Res<CurrentMap>,
    physics: Res<GamePhysics>,
    mut skater: ResMut<SkaterRuntime>,
    validation: Res<validation::Validation>,
    replay: Res<crate::replay::Replay>,
    mut events: MessageWriter<crate::ui_audio::SessionMarkerEvent>,
    presenter: Option<Res<crate::presentation_run::Presenter>>,
    mut photographer: Option<ResMut<crate::ftl_host::AnywherePhotographer>>,
    mut dropper: Option<ResMut<crate::object_dropper::Session>>,
) {
    use crate::ui_audio::{SessionMarkerAction, SessionMarkerEvent};
    if replay.active {
        return;
    }
    let (mut modifier, set, held) = input.session_marker_actions();
    // Test knob for screenshot runs: SKATE_PHONE_TEST=open holds the phone open as if LB were held.
    static HOLD_OPEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    modifier |= *HOLD_OPEN.get_or_init(|| std::env::var("SKATE_PHONE_TEST").is_ok_and(|v| v == "open"));
    let pressed = modifier && !session.modifier;
    session.modifier = modifier;
    if !modifier {
        session.phone_closed = false;
    }
    session.photographer_row = photographer.as_ref().is_some_and(|p| p.state.active);
    if session.blocked_until_release {
        if !modifier {
            session.blocked_until_release = false;
        }
        return;
    }
    // The cellphone UI (sub_826682B0): LB opens the menu with its activate sound.
    if pressed {
        events.write(SessionMarkerEvent { action: SessionMarkerAction::Opened });
    }
    let p = &skater.player_input.physical;
    let processed = &skater.player_input.processed;
    let on_board = p.state.category_12 != 500;
    let deck = physics.board.part_transforms()[BodyId::Deck.index()];
    let mut transform = skater.animated_skeleton.roots.animation_to_world;
    if on_board {
        for i in 0..3 {
            transform[i][..3].copy_from_slice(&deck.basis.columns[i]);
        }
        transform[3] = [
            deck.translation.x,
            deck.translation.y + 0.2,
            deck.translation.z,
            0.,
        ];
    }
    transform = crate::physics::facing_from_visual(
        transform,
        processed.flags_2468,
        processed.flags_2476,
        on_board,
    );
    let state = p.state.state_16;
    let state_allowed = (p.state.category_12 == 100
        && p.collision.wheel_count_0 >= 2
        && state != 104
        && deck.basis.columns[1][1] > 0.71)
        || (p.state.category_12 == 500 && state == 500);
    // A presentation's DisableSetSessionMarker / DisableUseSessionMarker (the TeleportManager's lists, 8257A960).
    let (set_blocked, use_blocked) = presenter.as_deref().map_or((false, false), |p| p.marker_blocks());
    session.can_place = modifier
        && !set_blocked
        && state_allowed
        && p.surface_default_mode != 8
        && validation.check(physics.world(), transform[3]);
    session.can_return = session
        .marker
        .is_some_and(|m| m.generation == map.generation)
        && !use_blocked
        && !matches!(state, 104 | 502);
    // 826682B0 option 0x40 (hudphonelist mButton2 = B): with the photographer armed it is placed at the player's
    // root (ftl_host serves the request) and the phone closes. Re-placing is allowed on every reopen.
    if session.last_batch != input.consumed_batches && !session.phone_closed && input.phone_b_pressed() {
        if let Some(p) = photographer.as_mut().filter(|p| p.state.active) {
            p.place_requested = true;
            session.phone_closed = true;
            info!("SESSION_MARKER phone: place photographer");
        } else if let Some(d) = dropper.as_mut().filter(|d| !d.open) {
            // The row's Object Dropper face (object_dropper.rs opens it on the next update).
            d.requested = true;
            session.phone_closed = true;
            info!("SESSION_MARKER phone: object dropper");
        }
    }
    session.visible = modifier && !session.phone_closed;
    // A retained Pad publication must not turn one .pressed into repeated sets.
    if set && session.last_batch != input.consumed_batches {
        // sub_82898FC8: every Place Marker press sounds, the place sound when the marker went
        // down, the error sound when it could not.
        if session.can_place {
            session.marker = Some(Marker {
                transform,
                on_board,
                foot_forward: skater.animation.foot_forward(),
                generation: map.generation,
            });
            info!("SESSION_MARKER placed at {:?}", &transform[3][..3]);
            events.write(SessionMarkerEvent { action: SessionMarkerAction::Placed });
        } else {
            events.write(SessionMarkerEvent { action: SessionMarkerAction::Refused });
        }
    }
    session.last_batch = input.consumed_batches;
    let ready = p.state.flag_69 == 0
        && state != 702
        && !(physics.board_wiping_out && p.skeleton.teleport_pending_604 != 0)
        && !skater.teleport_pending();
    let distance = session.marker.map_or(0., |m| {
        // 82DB6EC0 -> 82BE1AE8 publishes animation-to-world at output+368;
        // UpdateSessionMarker reads its translation at output+416.
        Vec3::from_slice(&skater.animated_skeleton.roots.animation_to_world[3][..3])
            .distance(Vec3::from_slice(&m.transform[3][..3]))
    });
    let usable = session.can_return;
    while session.ui_time >= 1. / 60. {
        session.ui_time -= 1. / 60.;
        let step = session.hold.update(held, usable, distance, ready);
        session.progress = step.progress;
        if step.relocate {
            if let Some(target) = session.marker {
                // One move through the actor reply, as retail's marker return (b473); refused while one is in flight.
                if skater.teleport_pending() {
                    warn!("Session marker return rejected: a teleport is in flight");
                    session.hold.cancel();
                } else {
                    // sub_82898FC8: the go-to sound in the relocation tick.
                    info!("SESSION_MARKER returned to {:?}", &target.transform[3][..3]);
                    events.write(SessionMarkerEvent { action: SessionMarkerAction::Returned });
                    skater.animation.restore_foot_forward(target.foot_forward);
                    skater.teleport_state.request_manual(target.transform, target.on_board);
                }
            }
        }
    }
}
