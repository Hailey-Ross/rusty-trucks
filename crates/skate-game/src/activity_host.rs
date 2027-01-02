//! Own the lot activities in play (doc 42 "The activities"): the `freeskate_activities` rows of challenges.json run on
//! skate-core's `ActivityRun` (the retail freeskate_ol graphs, research b1088). The rows share the films' row reader,
//! objective groups and highlight reel (`ftl_host.rs`); the run lives in the `FollowTheLeader` resource, so the player
//! pin and the "a challenge runs" checks cover it. A lot's sign-up opens its list (screen 0x1B) and the picked row
//! starts; `SKATE_ACTIVITY=<id>` starts one directly. The first activity of a lot plays the lot's sign-up scene.

use crate::challenge_objectives::{FeedInput, ObjectiveData, ObjectiveFeed};
use crate::ftl_host::{FollowTheLeader, FtlData, FtlGroup};
use crate::hud_challenge::{ChallengeHudState, Component, DpoSlot, DpoValue};
use bevy::prelude::*;
use serde::Deserialize;
use skate_core::challenges::activity_run::{Accumulation, ActivityRun, Command, DpoFormat, DpoIcon, Event, HudComponent, Lot, Params, SequenceValues, Variant};
use skate_core::challenges::objectives::Event as GroupEvent;
use skate_core::challenges::timers::TICKS_PER_SECOND;
use skate_core::challenges::Completion;

use crate::challenge_graph_activities::ActivityDriver;

/// The export's `activity` block of a row.
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct ActivityJson {
    /// FreeskateActivityType: 0 accumulation, 1 gap, 2 tag, 3 simultaneous trick, 5 trick list.
    #[serde(default, rename = "type")]
    pub kind: Option<u32>,
    #[serde(default)]
    pub accumulation_type: Option<u32>,
    #[serde(default)]
    pub required_points: Option<f32>,
    #[serde(default)]
    pub required_time: Option<f32>,
    #[serde(default)]
    pub objectives_solo: Vec<ObjectiveData>,
}

/// A lot of challenges.json `own_the_lots`: its id and its children's ids.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct LotRow {
    pub id: String,
    #[serde(default)]
    pub title_id: Option<String>,
    /// The scene of the lot's first sign-up (`tChallengePresentationEvent`, research b872 section 5).
    #[serde(default)]
    pub sign_up_events: crate::challenge_objectives::EventList,
    #[serde(default)]
    pub children: Vec<LotChildRow>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct LotChildRow {
    pub id: String,
    #[serde(default)]
    pub activity_type: Option<u32>,
    #[serde(default)]
    pub title_id: Option<String>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    freeskate_activities: Vec<serde_json::Value>,
    #[serde(default)]
    own_the_lots: Vec<LotRow>,
}

/// Every activity row and every lot; a row that does not parse is logged and left out.
pub(crate) fn load(assets: &std::path::Path) -> (Vec<FtlData>, Vec<LotRow>) {
    let Some(file) = std::fs::read(assets.join("private/challenges.json")).ok().and_then(|b| serde_json::from_slice::<File>(&b).ok()) else {
        return (Vec::new(), Vec::new());
    };
    let rows = file.freeskate_activities.into_iter().filter_map(|v| {
        let id = v.get("id").and_then(|i| i.as_str()).unwrap_or("?").to_owned();
        serde_json::from_value(v).map_err(|e| warn!("SKATE_ACTIVITY row {id} not readable: {e}")).ok()
    }).collect();
    (rows, file.own_the_lots)
}

/// The leaf graph from FreeskateActivityType (b922: the key name does not tell the type).
pub(crate) fn variant(kind: Option<u32>) -> Option<Variant> {
    match kind? {
        0 => Some(Variant::Accumulation),
        1 | 2 => Some(Variant::GapTag),
        3 => Some(Variant::SimultaneousTrick),
        5 => Some(Variant::TrickList),
        _ => None,
    }
}

/// eFreeskateAccumulationType in its registration order (LuaBind_eFreeskateAccumulationType 82845E18: the names at
/// 821917D8.. with the values 0.0 .. 7.0), so a row's stored value is the index. A row without the field is Points.
pub(crate) const ACCUMULATION_NAMES: [&str; 8] = ["Points", "Grind_Only", "Grind_Distance", "Air_Only", "Air_Time",
    "Air_Horizontal_Distance", "Air_Vertical_Distance", "HallOfMeat_Points"];

/// The type a row runs with; None for a value outside the table, or a type whose line value this host does not
/// feed yet (the air and Hall of Meat values, NOT RETAIL YET; no disc row uses them).
pub(crate) fn accumulation(value: Option<u32>) -> Option<Accumulation> {
    let a = Accumulation::from_name(ACCUMULATION_NAMES.get(value.unwrap_or(0) as usize)?)?;
    matches!(a, Accumulation::Points | Accumulation::GrindOnly | Accumulation::AirOnly | Accumulation::GrindDistance).then_some(a)
}

pub(crate) struct ActivityState {
    pub data: FtlData,
    /// The end dialog's MoreActivities was picked: the lot list opens again once the run is gone.
    more_activities: bool,
    run: ActivityDriver,
    groups: Vec<FtlGroup>,
    solo: Option<Vec<FtlGroup>>,
    lot: Option<String>,
    /// The lot's sign-up scene plays: its group; the run waits for its end.
    intro_group: Option<String>,
    evaluating: bool,
    pub pinned: bool,
    awaiting_teleport: bool,
    carry: f32,
    eval_carry: f32,
    feed: ObjectiveFeed,
    queued: Vec<Command>,
    /// Seconds waited for the course before the first commands (None: started).
    course_wait: Option<f32>,
    dialog_open: bool,
    reel: crate::ftl_host::ReelState,
    highlight_start: f64,
    in_sequence: bool,
    /// The grind distance of the line in progress (GetCompletedSequenceGrindDistance at its end).
    line_grind: f32,
}

impl ActivityState {
    /// The solo goals when the row has them, as on the HUD.
    pub(crate) fn goals(&self) -> Vec<crate::challenge_objectives_screen::Side<'_>> {
        match (self.solo.as_ref(), self.data.activity.as_ref()) {
            (Some(groups), Some(a)) => crate::challenge_objectives_screen::sides(&a.objectives_solo, &[], groups),
            _ => crate::challenge_objectives_screen::sides(&self.data.objectives.owned, &self.data.objectives.killed, &self.groups),
        }
    }

    /// The pause menu's Restart (else Quit).
    pub(crate) fn menu_request(&mut self, restart: bool) {
        let commands = self.run.handle(if restart { Event::Restart } else { Event::Abandon });
        self.queued.extend(commands);
    }
}

fn volume_id(v: &Option<crate::challenges::Volume>) -> Option<u64> {
    v.as_ref().and_then(|v| u64::from_str_radix(&v.id, 16).ok())
}

/// The row's values over the graph's defaults, the parent lot's state from the records.
pub(crate) fn params(d: &FtlData, variant: Variant, accumulation: Accumulation, lot: Option<Lot>, personal_best: f32) -> Params {
    let r = Params::retail(&d.id, variant);
    let a = d.activity.clone().unwrap_or_default();
    Params {
        time_limit: d.time_limit.filter(|t| *t > 0.0).unwrap_or(r.time_limit),
        countdown_delay: d.countdown_delay.unwrap_or(r.countdown_delay),
        boundary: volume_id(&d.boundary),
        out_of_bounds_time: d.out_of_bounds_time.unwrap_or(r.out_of_bounds_time),
        disable_hom: d.disable_hom,
        lot,
        personal_best,
        accumulation,
        required_points: a.required_points.unwrap_or(0.0),
        required_time: a.required_time.unwrap_or(0.0),
        objective_count: d.objectives.owned.len() as u32,
        ..r
    }
}

/// Loads the rows with the map; `SKATE_ACTIVITY=<id>` starts one when nothing else runs.
/// The lot list (825EED48 via skate-core `lots::list`): a header row per type (status 2), then the type's activities
/// with their own poster; status 1 = owned or killed (career vt+0xC 827CEF50: ChallengeStatus_GetState != none).
pub(crate) fn lot_list(lot: &LotRow, rows: &[FtlData], has_result: impl Fn(&str) -> bool) -> skate_core::challenges::poster::LotList {
    use skate_core::challenges::lots::{self, LotChild, Row};
    use skate_core::challenges::poster::{LotList, LotRow as ListRow, PosterView};
    let children: Vec<LotChild> =
        lot.children.iter().map(|c| LotChild { id: c.id.clone(), activity_type: c.activity_type, title_id: c.title_id.clone() }).collect();
    let headers = lots::default_headers();
    let view = |id: &str, title: Option<String>| PosterView { challenge_id: id.into(), title_id: title, can_sign_up: true, ..PosterView::default() };
    let rows = lots::list(&children, &headers).into_iter().map(|row| match row {
        Row::Header(text) => ListRow { text_id: text.into(), status: 2, activity: None },
        Row::Activity(c) => {
            let title = c.title_id.clone().or_else(|| rows.iter().find(|r| r.id == c.id).and_then(|r| r.title_id.clone()));
            ListRow { text_id: title.clone().unwrap_or_else(|| c.id.clone()), status: has_result(&c.id) as u8, activity: Some((c.id.clone(), view(&c.id, title))) }
        }
    }).collect();
    LotList { view: view(&lot.id, lot.title_id.clone()), rows, index: 0 }
}

#[allow(clippy::too_many_arguments)]
fn arm(mut ftl: ResMut<FollowTheLeader>, config: Res<crate::config::Config>, map: Res<crate::map_transition::CurrentMap>,
    mut volumes: ResMut<crate::trigger_volumes::TriggerVolumes>, challenges: Option<Res<crate::challenges::Challenges>>,
    mut signed: MessageReader<crate::challenges::ChallengeSignUp>, mut poster: Option<ResMut<crate::poster_host::PosterScreen>>,
    mut generation: Local<Option<u64>>, mut pending_lot: Local<Option<String>>,
    living: Option<Res<crate::living_world::LivingWorldSettings>>) {
    let mut requested = None;
    if *generation != Some(map.generation) {
        *generation = Some(map.generation);
        if ftl.activity_rows.is_empty() {
            (ftl.activity_rows, ftl.lots) = load(&config.asset_root);
            info!("SKATE_ACTIVITY rows={} lots={}", ftl.activity_rows.len(), ftl.lots.len());
        }
        if let Some(run) = ftl.activity.take() {
            info!("SKATE_ACTIVITY {} dropped by the map change", run.data.id);
        }
        requested = std::env::var("SKATE_ACTIVITY").ok();
    }
    if let Some(s) = signed.read().filter(|s| s.body == crate::trigger_volumes::PLAYER).last() {
        requested = Some(s.challenge.clone());
    }
    if ftl.activity.is_none() {
        if let Some(lot) = ftl.reopen_lot.take() {
            info!("SKATE_ACTIVITY more activities: lot {lot}");
            *pending_lot = Some(lot);
        }
    }
    // A lot row's Sign Up opens screen 0x1B on its list (825EE270, b1089), once the stage can show it.
    if let Some(lot) = requested.as_ref().and_then(|id| ftl.lots.iter().find(|l| &l.id == id)) {
        info!("SKATE_ACTIVITY lot {} signed up", lot.id);
        *pending_lot = requested.take();
    }
    if let (Some(id), Some(p)) = (pending_lot.clone(), poster.as_deref_mut().filter(|p| p.available && p.poster.is_none())) {
        *pending_lot = None;
        if let Some(lot) = ftl.lots.iter().find(|l| l.id == id) {
            let records = challenges.as_deref().map(|c| &c.records);
            let list = lot_list(lot, &ftl.activity_rows, |id| records.is_some_and(|r| r.get(id).completion.is_some()));
            info!("SKATE_ACTIVITY lot list {id} ({} rows)", list.rows.len());
            p.poster = Some(skate_core::challenges::poster::Poster::lot(list));
        }
    }
    if let Some(id) = requested.filter(|id| ftl.activity_rows.iter().any(|r| &r.id == id)) {
        let graph_assets = crate::challenges::graph_assets(living.as_deref(), &config);
        start(&mut ftl, id, &config, &map, &mut volumes, challenges.as_deref(), graph_assets);
    }
}

fn start(ftl: &mut FollowTheLeader, id: String, config: &crate::config::Config, map: &crate::map_transition::CurrentMap,
    volumes: &mut crate::trigger_volumes::TriggerVolumes, challenges: Option<&crate::challenges::Challenges>,
    graph_assets: Option<&std::path::Path>) {
    let busy = challenges.is_some_and(|c| c.run.is_some() || c.tutorial.is_some()) || ftl.run.is_some() || ftl.hom.is_some()
        || ftl.one_up.is_some() || ftl.skate_game.is_some();
    if busy {
        info!("SKATE_ACTIVITY {id} not started: a challenge is running");
        return;
    }
    let Some(data) = ftl.activity_rows.iter().find(|r| r.id == id).cloned() else {
        info!("SKATE_ACTIVITY {id} not found");
        return;
    };
    if data.map.as_deref().is_some_and(|m| map.path.as_deref().is_some_and(|p| !crate::teleport_menu::same_map(p, m))) {
        info!("SKATE_ACTIVITY {id} is not on {}", map.name);
        return;
    }
    let a = data.activity.clone().unwrap_or_default();
    let Some(variant) = variant(a.kind) else {
        warn!("SKATE_ACTIVITY {id}: activity type {:?} has no graph; not started", a.kind);
        return;
    };
    let Some(accumulation) = accumulation(a.accumulation_type) else {
        warn!("SKATE_ACTIVITY {id}: accumulation type {:?} not mapped yet; not started", a.accumulation_type);
        return;
    };
    if data.sign_up.location.is_none() {
        warn!("SKATE_ACTIVITY {id}: no Location; not started");
        return;
    }
    for v in data.boundary.iter().chain(&data.objective_volumes) {
        if volumes.get(&v.id).is_none() {
            volumes.map.push(crate::trigger_volumes::TriggerVolume::from_record(&v.volume));
        }
    }
    let map_volumes: Vec<(String, u64)> =
        volumes.map.iter().filter_map(|v| Some((v.name.clone(), u64::from_str_radix(&v.id, 16).ok()?))).collect();
    let tricks = crate::challenge_objectives::trick_groups(&config.asset_root);
    let Some(groups) = crate::ftl_host::load_groups(&data, map_volumes.clone(), tricks.clone()) else {
        warn!("SKATE_ACTIVITY {id}: its objectives do not load; not started");
        return;
    };
    let solo = if variant == Variant::SimultaneousTrick {
        let solo_data = FtlData { objectives: crate::ftl_host::FtlObjectives { owned: a.objectives_solo.clone(), killed: Vec::new() }, ..data.clone() };
        match crate::ftl_host::load_groups(&solo_data, map_volumes, tricks) {
            Some(g) => Some(g),
            None => {
                warn!("SKATE_ACTIVITY {id}: its ObjectivesSolo list does not load; not started");
                return;
            }
        }
    } else {
        None
    };
    let records = challenges.map(|c| &c.records);
    let passed = |child: &str| records.is_some_and(|r| r.get(child).completion.is_some());
    let parent = ftl.lots.iter().find(|l| l.children.iter().any(|c| c.id == id)).cloned();
    let lot = parent.as_ref().map(|l| Lot { passed: passed(&l.id), count: l.children.len() as u32,
        not_passed: l.children.iter().filter(|c| !passed(&c.id)).map(|c| c.id.clone()).collect() });
    let best = records.and_then(|r| r.get(&id).best_time).unwrap_or(0.0);
    let lot_intro = parent.as_ref().is_some_and(|l| plays_sign_up(l, records.map_or(0, |r| r.get(&l.id).discovery)));
    let port = ActivityRun::new(Params { lot_intro, ..params(&data, variant, accumulation, lot, best) });
    let start_values = crate::challenge_graph_activities::Start {
        personal_best: best,
        lot_intro,
        passed: parent.iter().flat_map(|l| l.children.iter().map(|c| &c.id).chain([&l.id])).filter(|c| passed(c)).cloned().collect(),
        ..Default::default()
    };
    let lot_id = parent.as_ref().map(|l| l.id.as_str());
    let mut run = match graph_run(&mut ftl.activity_graphs, graph_assets, challenges, &id, variant, lot_id, start_values) {
        Some(g) => ActivityDriver::with_graph(&id, port, g),
        None => ActivityDriver::port(&id, port),
    };
    let queued = run.start();
    info!("SKATE_ACTIVITY start {id} variant={variant:?} lot={:?} goals={} limit={:?} boundary={:?} graph={}", parent.as_ref().map(|l| &l.id),
        data.objectives.owned.len(), data.time_limit, data.boundary.as_ref().map(|v| &v.name), run.on_graph());
    ftl.activity = Some(ActivityState { data, run, groups, solo, lot: parent.map(|l| l.id), intro_group: None, evaluating: false, pinned: false,
        awaiting_teleport: false, more_activities: false, carry: 0.0, eval_carry: 0.0, feed: ObjectiveFeed::default(), queued, course_wait: Some(0.0), dialog_open: false,
        reel: Default::default(), highlight_start: 0.0, in_sequence: false, line_grind: 0.0 });
}

/// show_nis: the lot has sign-up events and was not seen yet.
fn plays_sign_up(lot: &LotRow, discovery: u32) -> bool {
    !lot.sign_up_events.events().is_empty() && discovery != crate::challenge_records::SEEN_INTRO
}

/// Graph Challenges for an activity: the run on its retail leaf graph, or None (opt-in off, a leaf not on the graph
/// yet, data missing, a mod changed the row, no parent lot); every reason but the opt-in and the leaf is logged.
#[allow(clippy::too_many_arguments)]
fn graph_run(cache: &mut std::collections::BTreeMap<&'static str, crate::challenge_graph_runtime::GraphCache>,
    graph_assets: Option<&std::path::Path>, challenges: Option<&crate::challenges::Challenges>, id: &str, variant: Variant,
    lot: Option<&str>, start: crate::challenge_graph_activities::Start) -> Option<crate::challenge_graph_activities::GraphActivity> {
    let assets = graph_assets?;
    let graph = crate::challenge_graph_activities::graph_for(variant)?;
    if challenges.is_some_and(|c| c.mods.overrides.keys().any(|(_, o)| o == id)) {
        info!("SKATE_GRAPH_ACTIVITY {id}: a mod overrides its values, the hand port runs it");
        return None;
    }
    let data = crate::challenges::graph_data(cache.entry(graph).or_default(), assets, graph, "SKATE_GRAPH_ACTIVITY")?;
    crate::challenge_graph_activities::GraphActivity::for_challenge(id, lot, data, start)
        .map_err(|e| warn!("SKATE_GRAPH_ACTIVITY {e}; the hand port runs it")).ok()
}

/// The single player DPO title (DPOSetTitle in each leaf's setup_challenge.stateenter [data]).
fn dpo_title(icon: DpoIcon) -> &'static str {
    match icon {
        DpoIcon::Accumulation => "ID_FSA_ACCUMULATION_TARGET",
        DpoIcon::List => "ID_DPO_OBJECTIVESCOMPLETED",
    }
}

/// eDPOFormat's number for the HUD's formatter.
fn dpo_format(f: DpoFormat) -> u8 {
    use skate_core::challenges::dpo::DpoFormat as Hud;
    match f {
        DpoFormat::Points => Hud::Points,
        DpoFormat::Time => Hud::Time,
        DpoFormat::Distance => Hud::Distance,
        DpoFormat::Ints => Hud::Ints,
    }.value()
}

fn hud_component(c: HudComponent) -> Option<Component> {
    match c {
        HudComponent::Objective => Some(Component::Objective),
        HudComponent::Timer => Some(Component::Timer),
        HudComponent::Countdown => Some(Component::Countdown),
        HudComponent::OwnedIt => Some(Component::OwnedIt),
        HudComponent::Dpo => Some(Component::Dpo),
        // the trick display is the free-skate HUD's
        HudComponent::TrickDisplay => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update(
    mut ftl: ResMut<FollowTheLeader>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    (mut entered, mut exited, mut central, mut career): (
        MessageReader<crate::trigger_volumes::TriggerEntered>,
        MessageReader<crate::trigger_volumes::TriggerExited>,
        MessageWriter<crate::hud_central::CentralMessage>,
        MessageWriter<crate::career::ChallengeResult>,
    ),
    mut hud: ResMut<ChallengeHudState>,
    mut end_dialog: Option<ResMut<crate::end_dialog_host::EndDialogScreen>>,
    (time, mut oob, courses, mut looks): (Res<Time>, Option<ResMut<crate::oob_static::OobStatic>>, Option<Res<crate::course_hulls::CourseHulls>>,
        Option<ResMut<crate::screen_looks::ScreenLooks>>),
    mut challenges: Option<ResMut<crate::challenges::Challenges>>,
    (mut autopilot, pad): (Option<ResMut<crate::autopilot::Autopilot>>, Option<Res<crate::input::ControllerInput>>),
    (mut presenter, mut replay, mut pause, tuning, config, mut world_speech): (Option<ResMut<crate::presentation_run::Presenter>>, Option<ResMut<crate::replay::Replay>>, Option<ResMut<crate::pause_man::ThePauseMan>>,
        Option<Res<crate::ftl_host::ChallengeTuning>>, Res<crate::config::Config>, Option<ResMut<crate::game_audio::WorldSpeech>>),
) {
    let entered: Vec<u64> = entered.read().filter(|e| e.body == crate::trigger_volumes::PLAYER)
        .filter_map(|e| u64::from_str_radix(&e.volume, 16).ok()).collect();
    let exited: Vec<u64> = exited.read().filter(|e| e.body == crate::trigger_volumes::PLAYER)
        .filter_map(|e| u64::from_str_radix(&e.volume, 16).ok()).collect();
    let ftl = &mut *ftl;
    let Some(state) = ftl.activity.as_mut() else { return };
    let id = state.data.id.clone();
    if crate::ftl_host::hold_for_course(&mut state.course_wait, courses.as_deref(), &id, time.delta_secs()) {
        return;
    }
    if let Some(group) = state.intro_group.as_deref() {
        if presenter.as_deref_mut().is_some_and(|p| !p.take_finished(group)) {
            return;
        }
        info!("SKATE_ACTIVITY {id} sign-up scene ended");
        state.intro_group = None;
    }
    let mut commands = std::mem::take(&mut state.queued);
    if state.dialog_open {
        use skate_core::challenges::end_dialog::Action;
        match end_dialog.as_deref_mut() {
            Some(d) => {
                let event = match d.choice.take() {
                    Some(Action::Continue) => Some(Event::Continue),
                    Some(Action::MoreActivities) => {
                        state.more_activities = true;
                        Some(Event::Continue)
                    }
                    Some(Action::Retry { .. }) => Some(Event::Retry),
                    _ => None,
                };
                if let Some(event) = event {
                    d.open = false;
                    state.dialog_open = false;
                    commands.extend(state.run.handle(event));
                }
            }
            None => {
                state.dialog_open = false;
                commands.extend(state.run.handle(Event::Continue));
            }
        }
    }
    for &v in &exited {
        commands.extend(state.run.handle(Event::TriggerExit { volume: v }));
    }
    for &v in &entered {
        commands.extend(state.run.handle(Event::TriggerEnter { volume: v }));
    }
    if state.reel.step(replay.as_deref_mut(), pause.as_deref_mut(), &config.asset_root) {
        info!("SKATE_ACTIVITY {id} highlight reel complete");
        commands.extend(state.run.handle(Event::HighlightReelComplete));
    }
    let shared = challenges.as_deref();
    let state_id = skater.physical_state_id();
    // SequenceBegin (simultaneous trick): a trick sequence opened.
    let in_sequence = skater.scoring.sequence_active();
    if in_sequence && !state.in_sequence {
        state.line_grind = 0.0;
        commands.extend(state.run.handle(Event::SequenceBegin));
    }
    state.in_sequence = in_sequence;
    state.line_grind += shared.map_or(0.0, |c| c.grinds_this_frame.iter().sum::<f32>());
    // The objective groups: the shared feed, one evaluation per 60 Hz tick.
    state.eval_carry += time.delta_secs() * TICKS_PER_SECOND;
    let ticks = state.eval_carry as u32;
    state.eval_carry -= state.eval_carry.floor();
    let banked: Vec<(i32, bool)> = shared.map(|c| c.banked_this_frame.iter().map(|s| (s.score, s.wiped_out)).collect()).unwrap_or_default();
    let last_banked = banked.iter().rev().find(|(_, wiped)| !wiped).map(|(s, _)| *s as f32);
    let input = FeedInput {
        entered: &entered, exited: &exited, banked: &banked, awarded: shared.map_or(&[][..], |c| &c.awarded_this_frame[..]), ticks, state_id, in_sequence: skater.scoring.sequence_active(),
        markers: shared.map_or(&[][..], |c| &c.markers_this_frame), tricks: shared.map_or(&[][..], |c| &c.tricks_done_this_frame),
        began: shared.map_or(&[][..], |c| &c.tricks_began_this_frame), manual: skater.scoring.manual(),
        pushes: shared.map_or(0, |c| c.pushes_this_frame), grinds: shared.map_or(&[][..], |c| &c.grinds_this_frame),
        wipeout_over: crate::challenge_objectives::wipeout_over(&skater),
        physics_teleport: crate::challenge_objectives::physics_teleport(&skater),
        bail_reset: crate::challenge_objectives::bail_reset(&skater),
        bail_pose: shared.and_then(|c| c.last_bail_pose), bail_score: shared.and_then(|c| c.last_bail_score).map_or(0, |s| s.total),
        bail: shared.map(|c| c.last_bail).unwrap_or_default(),
        live: crate::challenge_objectives::live_facts(&skater, &pad.as_ref().map(|p| p.raw_input()).unwrap_or_default()),
        ..Default::default()
    };
    let groups = match state.solo.as_mut() { Some(g) => g, None => &mut state.groups };
    let mut refs: Vec<&mut crate::challenge_objectives::DataObjectives> = groups.iter_mut().map(|g| &mut g.objectives).collect();
    let fed = state.feed.step(&mut refs, &input, state.evaluating);
    for (_, e) in fed {
        match e {
            GroupEvent::Completed(o) => {
                let completed = groups.first().map_or(0, |g| g.objectives.states().iter()
                    .filter(|s| **s == skate_core::challenges::objectives::State::Complete).count() as i32);
                let sequence = last_banked.map(|score| SequenceValues { score, grind_distance: state.line_grind, ..Default::default() });
                info!("SKATE_ACTIVITY {id} objective {o} complete ({completed} done) sequence={sequence:?}");
                crate::screen_looks::post(looks.as_deref_mut(), crate::screen_looks::Look::ObjectiveComplete);
                commands.extend(state.run.handle(Event::ObjectiveComplete { index: o, completed, sequence }));
            }
            GroupEvent::AllComplete => {
                info!("SKATE_ACTIVITY {id} all objectives complete");
                commands.extend(state.run.handle(Event::AllObjectivesComplete { sequence_score: last_banked.unwrap_or(0.0) }));
            }
            _ => {}
        }
    }
    if state.awaiting_teleport && !skater.teleport_pending() {
        state.awaiting_teleport = false;
        commands.extend(state.run.handle(Event::TeleportFinished));
    }
    state.carry += time.delta_secs() * TICKS_PER_SECOND;
    while state.carry >= 1.0 {
        state.carry -= 1.0;
        commands.extend(state.run.tick());
    }
    let mut finished = None;
    let mut guard = 0;
    let mut queue: std::collections::VecDeque<Command> = commands.into();
    while let Some(c) = queue.pop_front() {
        guard += 1;
        if guard > 256 {
            warn!("SKATE_ACTIVITY {id}: command loop cut at 256");
            break;
        }
        match c {
            Command::LotIntroPresentation => {
                let Some(lot) = state.lot.as_ref().and_then(|l| ftl.lots.iter().find(|r| r.id == *l)) else { continue };
                state.intro_group = crate::challenge_objectives::start_presentation(presenter.as_deref_mut(), &lot.id, "sign_up", &lot.sign_up_events);
                if let Some(c) = challenges.as_deref_mut() {
                    c.mark_seen(&lot.id);
                }
                if state.intro_group.is_some() {
                    state.queued = queue.into();
                    return;
                }
            }
            Command::PinPlayer(on) => state.pinned = on,
            Command::CreateHud => queue.extend(state.run.handle(Event::HudLoaded)),
            Command::RepositionToLocation => {
                if let Some(at) = state.data.sign_up.location.as_ref().map(|l| l.matrix) {
                    info!("SKATE_ACTIVITY {id} player to the Location {:?}", &at[3][..3]);
                    if let Err(e) = skater.travel_ex(at, None, true) {
                        warn!("SKATE_ACTIVITY teleport {e}");
                    }
                    if let Some(a) = autopilot.as_mut() {
                        a.host_teleported = true;
                    }
                    state.awaiting_teleport = true;
                }
            }
            Command::ResetObjectives => {
                let groups = match state.solo.as_mut() { Some(g) => g, None => &mut state.groups };
                for g in groups {
                    g.objectives.reset_only();
                }
            }
            Command::Evaluation(on) => {
                if on && !state.evaluating {
                    let groups = match state.solo.as_mut() { Some(g) => g, None => &mut state.groups };
                    for g in groups {
                        g.objectives.activate_flow();
                    }
                }
                state.evaluating = on;
            }
            Command::ShowHud(c, shown) => match hud_component(c) {
                Some(c) => hud.show(c, shown),
                None => info!("SKATE_ACTIVITY {id} ShowHud({c:?}, {shown}) not hosted"),
            },
            Command::StartCountdownHud { .. } => hud.show(Component::Countdown, true),
            Command::StartTimerHud { .. } => hud.show(Component::Timer, true),
            Command::OutOfBoundsEffect(on) => if let Some(o) = oob.as_mut() {
                if on { o.start(state.run.params().out_of_bounds_time) } else { o.reset() }
            },
            Command::ReturnToChallengeArea => {
                let text = state.data.central_messages.get("return_to_area").cloned().unwrap_or_else(|| crate::challenges::RETURN_TO_AREA.to_string());
                central.write(crate::hud_central::CentralMessage::new(text));
            }
            // HUD2.ShowCentralMessage('ID_CHALLENGE_OTL_ACTIVITY_PROGRESS', Green, n, m) (cleanup_challenge, b1088).
            Command::LotProgress { completed, count } => {
                info!("SKATE_ACTIVITY {id} lot progress {completed} of {count}");
                // eMessageColour Green = 2 (doc 42, 8284DC78)
                central.write(crate::hud_central::CentralMessage { args: Some(format!("{completed},{count}")), style: 2,
                    ..crate::hud_central::CentralMessage::new("ID_CHALLENGE_OTL_ACTIVITY_PROGRESS") });
            }
            Command::OpenEndDialog { passed, more_activities, change_difficulty } => {
                info!("SKATE_ACTIVITY {id} end options passed={passed} more_activities={more_activities} change_difficulty={change_difficulty}");
                match end_dialog.as_deref_mut().filter(|d| d.available) {
                    Some(d) => {
                        use skate_core::challenges::end_dialog::{CHANGE_DIFFICULTY, CONTINUE_RETRY, MORE_ACTIVITIES, NONE, RETRY_QUIT};
                        d.dialog.passed = passed;
                        d.dialog.killed = false;
                        // end_options (b1088): Continue_Retry, Retry_Quit, then MoreActivities and ChangeDifficulty when offered.
                        let extra = [more_activities.then_some(MORE_ACTIVITIES), change_difficulty.then_some(CHANGE_DIFFICULTY)];
                        let mut slots = [CONTINUE_RETRY, RETRY_QUIT, NONE, NONE];
                        for (slot, option) in slots[2..].iter_mut().zip(extra.into_iter().flatten()) {
                            *slot = option;
                        }
                        d.dialog.slots = slots;
                        d.choice = None;
                        d.title = state.data.title_id.clone();
                        d.open = true;
                        state.dialog_open = true;
                    }
                    None => queue.extend(state.run.handle(Event::Continue)),
                }
            }
            Command::SetHighScore(t) => {
                info!("SKATE_ACTIVITY {id} personal best {t:.2}");
                if let Some(c) = challenges.as_deref_mut() {
                    c.records.update(&id, |s| s.best_time = Some(t));
                }
            }
            Command::HighlightFromDefinition | Command::ReplaceHighlight => {
                let def = state.data.highlight.as_ref().map(|h| h.definition());
                match (def, replay.as_deref()) {
                    (Some(def), Some(r)) => {
                        let end = r.last_time();
                        let rate = f64::from(state.reel.highlights.rules.frames_per_second);
                        let start = if state.highlight_start > 0.0 { state.highlight_start } else { end - 180.0 / rate };
                        if c == Command::ReplaceHighlight {
                            state.reel.highlights.clear();
                        }
                        let added = state.reel.add(&def, false, false, start, end, false, 0.0, 0.0, tuning.as_deref());
                        info!("SKATE_ACTIVITY {id} highlight added={added}");
                    }
                    _ => info!("SKATE_ACTIVITY {id} no highlight definition (Refresh Game Files) or no replay"),
                }
            }
            Command::MarkHighlightStart => state.highlight_start = replay.as_deref().map_or(0.0, |r| r.last_time()),
            Command::RemoveAllHighlights => {
                state.reel.highlights.clear();
                state.highlight_start = 0.0;
            }
            Command::PlayHighlightReel => {
                if !state.reel.play(replay.as_deref_mut(), pause.as_deref_mut(), &config.asset_root, tuning.as_deref()) {
                    queue.extend(state.run.handle(Event::HighlightReelComplete));
                }
            }
            Command::DpoSetup { format, icon } => {
                hud.dpo[0] = DpoSlot { title: dpo_title(icon).into(), value: Some(DpoValue { format: dpo_format(format), numerator: 0.0, denominator: 0.0 }),
                    ..Default::default() };
                hud.two_dpos = false;
            }
            Command::DpoParams { value, target } => {
                if let Some(v) = hud.dpo[0].value.as_mut() {
                    (v.numerator, v.denominator) = (value, target);
                }
            }
            Command::Complete(c) => finished = Some(c),
            Command::QuitSpeech => {
                crate::ftl_host::play_row_speech(world_speech.as_deref_mut(), &state.data,
                    skate_core::challenges::film_run::Speech::Quit);
            }
            // NOT RETAIL YET (logged): the lot's sign-up presentation, the DPO close status, the trick type filter, the session
            // marker, the presentation lock, the AI challenge mode.
            other => info!("SKATE_ACTIVITY {id} {other:?}"),
        }
    }
    if hud.is_shown(Component::Timer) {
        let (text, flag) = skate_core::challenges::timers::hud_text(state.run.time_left_ticks().unwrap_or(0));
        if hud.timer_text != text || hud.timer_flag != flag {
            hud.timer_text = text;
            hud.timer_flag = flag;
        }
    }
    if hud.is_shown(Component::Objective) {
        let (list, groups): (&[ObjectiveData], &Vec<FtlGroup>) = match state.solo.as_ref() {
            Some(g) => (state.data.activity.as_ref().map_or(&[][..], |a| &a.objectives_solo[..]), g),
            None => (&state.data.objectives.owned[..], &state.groups),
        };
        let rows = groups.first().map(|g| crate::ftl_host::group_rows(list, &g.objectives)).unwrap_or_default();
        if hud.objectives != rows {
            hud.objectives = rows;
        }
    }
    if let Some(c) = finished {
        let mut done = ftl.activity.take().expect("the run");
        if done.more_activities {
            ftl.reopen_lot = done.lot.clone();
        }
        done.reel.stop(replay.as_deref_mut(), pause.as_deref_mut());
        info!("SKATE_ACTIVITY end {id} completion={c:?} lot_completed={}", done.run.completed_lot());
        ftl.result = Some(format!("activity={id} completion={c:?}"));
        for h in [Component::Timer, Component::Countdown, Component::OwnedIt, Component::Objective, Component::Dpo] {
            hud.show(h, false);
        }
        if c != Completion::Abandoned {
            career.write(crate::career::ChallengeResult { challenge: id, completion: c, reactivate: false });
            // The lot is owned when every listed activity has a record (827CDB10, b905): this run was the last one.
            if let (true, Some(lot)) = (done.run.completed_lot(), done.lot) {
                info!("SKATE_ACTIVITY lot {lot} owned");
                career.write(crate::career::ChallengeResult { challenge: lot, completion: Completion::Owned, reactivate: false });
            }
        }
    }
}

pub(crate) fn register(app: &mut App) {
    app.add_systems(PreUpdate, arm.after(crate::map_transition::MapTransitionSet).run_if(crate::challenges::opted_in))
        .add_systems(Update, update.after(crate::challenges::CareerResultSet).run_if(crate::challenges::opted_in));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(json: serde_json::Value) -> FtlData {
        let mut base = serde_json::json!({
            "id": "otl_a_accu_01", "family": "freeskate_activities", "map": "downtown", "start": null,
            "location": {"locator": "otl_a_accu_01_locator", "matrix": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[4,5,6,1]]}
        });
        base.as_object_mut().unwrap().extend(json.as_object().unwrap().clone());
        serde_json::from_value(base).unwrap()
    }

    #[test]
    fn a_lots_sign_up_scene_plays_until_it_was_seen() {
        let lot = |events: serde_json::Value| serde_json::from_value::<LotRow>(serde_json::json!({ "id": "otl_dwtn_01", "sign_up_events": events })).unwrap();
        let scene = lot(serde_json::json!([{ "type": "cutscene", "args": ["scene", null], "mask": 0 }]));
        assert!(plays_sign_up(&scene, 0) && plays_sign_up(&scene, 1));
        assert!(!plays_sign_up(&scene, crate::challenge_records::SEEN_INTRO));
        assert!(!plays_sign_up(&lot(serde_json::json!(0)), 0));
        assert!(!plays_sign_up(&serde_json::from_value(serde_json::json!({ "id": "otl_dwtn_01" })).unwrap(), 0), "an older export");
    }

    #[test]
    fn the_activity_type_picks_the_leaf_graph() {
        assert_eq!(variant(Some(0)), Some(Variant::Accumulation));
        assert_eq!((variant(Some(1)), variant(Some(2))), (Some(Variant::GapTag), Some(Variant::GapTag)));
        assert_eq!(variant(Some(3)), Some(Variant::SimultaneousTrick));
        assert_eq!(variant(Some(5)), Some(Variant::TrickList));
        assert_eq!((variant(Some(4)), variant(None)), (None, None), "survival is never listed; no type, no graph");
    }

    #[test]
    fn the_dpo_gets_the_leaf_title_and_the_hud_format_number() {
        assert_eq!((dpo_title(DpoIcon::Accumulation), dpo_title(DpoIcon::List)), ("ID_FSA_ACCUMULATION_TARGET", "ID_DPO_OBJECTIVESCOMPLETED"));
        assert_eq!([DpoFormat::Ints, DpoFormat::Points, DpoFormat::Time, DpoFormat::Distance].map(dpo_format), [0, 1, 2, 3]);
    }

    #[test]
    fn the_accumulation_value_is_the_registration_index() {
        assert_eq!((accumulation(None), accumulation(Some(0))), (Some(Accumulation::Points), Some(Accumulation::Points)));
        assert_eq!(accumulation(Some(1)), Some(Accumulation::GrindOnly));
        assert_eq!(accumulation(Some(2)), Some(Accumulation::GrindDistance), "otl_indu_03_tag_01, 70 m of coping");
        assert_eq!(accumulation(Some(3)), Some(Accumulation::AirOnly));
        assert_eq!((accumulation(Some(4)), accumulation(Some(7))), (None, None), "air and Hall of Meat values not fed yet");
        assert_eq!(accumulation(Some(8)), None);
        assert!(ACCUMULATION_NAMES.iter().all(|n| Accumulation::from_name(n).is_some()));
    }

    #[test]
    fn an_activity_row_becomes_its_run_values() {
        let d = row(serde_json::json!({"time_limit": 90.0, "countdown_delay": 1.0,
            "activity": {"type": 0, "accumulation_type": 0, "required_points": 10000.0, "objectives_solo": []}}));
        assert!(d.sign_up.location.is_some());
        let lot = Lot { passed: false, count: 9, not_passed: vec!["otl_a_accu_01".into()] };
        let p = params(&d, Variant::Accumulation, Accumulation::Points, Some(lot.clone()), 0.0);
        assert_eq!((p.time_limit, p.countdown_delay, p.required_points, p.target()), (90.0, 1.0, 10000.0, 10000.0));
        assert_eq!(p.lot, Some(lot));
        let none = params(&row(serde_json::json!({})), Variant::GapTag, Accumulation::Points, None, 0.0);
        assert_eq!(none.time_limit, Params::retail("x", Variant::GapTag).time_limit, "no TimeLimit keeps the default");
    }

    #[test]
    fn a_lot_list_groups_its_activities_under_type_headers() {
        let child = |id: &str, t: u32| LotChildRow { id: id.into(), activity_type: Some(t), title_id: Some(format!("ID_{id}")) };
        let lot = LotRow { id: "otl_x".into(), sign_up_events: Default::default(), title_id: Some("ID_OTL_X".into()), children: vec![child("gap", 1), child("acc", 0), child("acc2", 0)] };
        let list = lot_list(&lot, &[], |id| id == "acc2");
        let rows: Vec<(&str, u8)> = list.rows.iter().map(|r| (r.text_id.as_str(), r.status)).collect();
        assert_eq!(rows, [("ID_CHALLENGE_TYPE_ACCUMULATION", 2), ("ID_acc", 0), ("ID_acc2", 1), ("ID_CHALLENGE_TYPE_GAP", 2), ("ID_gap", 0)]);
        assert_eq!(list.rows[1].activity.as_ref().map(|(id, v)| (id.as_str(), v.can_sign_up)), Some(("acc", true)));
        assert_eq!(list.view.title_id.as_deref(), Some("ID_OTL_X"));
    }
}
