//! A running challenge's objectives from setup's data (doc 42 "Decision: objectives as data, not Lua"): the exported
//! rows (activation mode, trigger bytes, completion and PointsValid programs) become an objective group
//! (`skate_core::challenges::objectives`) whose conditions run through the objective API. Own the spot's native check
//! (`challenges.rs` `Objectives`) is the fallback for an export without objectives.
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use skate_core::challenges::api::{FlowCommand, ObjectiveApi, SkaterFacts};
use skate_core::challenges::objectives::{Activation, Conditions, Context, Definition, Event, Group, ListRow, Listing, Message, Objective, State, MASK_BYTES};
use skate_core::challenges::predicate::{condition, Program, Value};
use skate_data::objective_program::{program, Names};

/// One objective row as `challenges.py` exports it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ObjectiveData {
    pub key: String,
    pub condition: serde_json::Value,
    #[serde(default)]
    pub points_valid: Option<serde_json::Value>,
    #[serde(default)]
    pub triggers: Vec<bool>,
    #[serde(default)]
    pub activation: u32,
    /// The volume (hex id) modes 2 and 3 count inside.
    #[serde(default)]
    pub activation_volume: Option<String>,
    /// FractionTotal: above 1 the HUD shows the row as a counter, "count/total" (82C726E8, 82664CC8).
    #[serde(default)]
    pub fraction_total: i16,
    /// The group's master (points) objective, global_points_objective, appended when PointRequirement > 0.
    #[serde(default)]
    pub master: bool,
    /// Failure rows in order (FailureObjectivesWithEvents, research b940); an untranslatable row has no condition.
    #[serde(default)]
    pub failures: Vec<FailureData>,
    /// The inline FailureObjectives (b940): checked after `failures` when none of those fired; the leader distance on
    /// follow the leader (b1006).
    #[serde(default)]
    pub failures_inline: Vec<InlineFailure>,
    #[serde(default)]
    pub failure_first: bool,
    /// Completing this row completes the rest of its group (row +0x104, attrib 0xBC7D59ECBB20868D).
    #[serde(default)]
    pub completes_group: bool,
    /// Hint rows in order (HintObjectives, research b942), the same row shape as the failures.
    #[serde(default)]
    pub hints: Vec<FailureData>,
    /// The objective's HUD / poster title (tObjectiveDefinition words 3 / 4: a text id and its argument, b947) and
    /// DisplayInHUD (shown when true or absent). Absent in an export from before them: no title, shown.
    #[serde(default)]
    pub title_id: Option<String>,
    #[serde(default)]
    pub title_arg: Option<String>,
    #[serde(default = "shown")]
    pub display_in_hud: bool,
    /// HighlightDefinition (research b1050): the replay window and scenes of this objective's highlight; absent in
    /// an export from before it.
    #[serde(default)]
    pub highlight: Option<HighlightJson>,
    /// AllowAutoHighlightTiming: the film adds this objective's highlight with its own pre / post (0.5 s each).
    #[serde(default)]
    pub auto_highlight_timing: bool,
}

fn shown() -> bool {
    true
}

/// A challenge row's list values (`challenges.py` `objective_listing`), any of them absent in an older export: the
/// disc's default row. A mod's row can also set `objective_linger_updates`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ListingData {
    /// 2837E2DD59106C10, 291D6D1B65AEFFD2: bits of `objectives::State`.
    pub objective_states: u32,
    pub objective_linger_states: u32,
    /// E82A28BE11734CFA.
    pub objective_keep_open: bool,
    pub objective_linger_updates: u32,
}

impl Default for ListingData {
    fn default() -> Self {
        let l = Listing::default();
        Self { objective_states: l.states, objective_linger_states: l.linger_states, objective_keep_open: l.keep_open,
            objective_linger_updates: l.linger_updates }
    }
}

impl From<ListingData> for Listing {
    fn from(d: ListingData) -> Self {
        Self { states: d.objective_states, linger_states: d.objective_linger_states, keep_open: d.objective_keep_open,
            linger_updates: d.objective_linger_updates }
    }
}

/// The rows a list shows, by index (a missing linger = none left).
pub(crate) fn listed(rows: &[ObjectiveData], states: &[State], lingers: &[u32], listing: &Listing) -> Vec<usize> {
    let rows: Vec<ListRow> = rows.iter().zip(states).enumerate()
        .map(|(i, (r, &state))| ListRow { state, linger: lingers.get(i).copied().unwrap_or(0), displayed: r.display_in_hud, master: r.master })
        .collect();
    listing.listed(&rows)
}

/// `challenges.py` `highlight_definition`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct HighlightJson {
    pub pre: f32,
    pub post: f32,
    pub owned: SceneJson,
    pub killed: SceneJson,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct SceneJson {
    pub scene: String,
    #[serde(default)]
    pub located: bool,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub direction: [f32; 3],
}

impl HighlightJson {
    pub(crate) fn definition(&self) -> skate_core::challenges::highlights::HighlightDefinition {
        let scene = |s: &SceneJson| skate_core::challenges::highlights::SceneDef {
            scene: s.scene.clone(), located: s.located, position: s.position, direction: s.direction,
        };
        skate_core::challenges::highlights::HighlightDefinition { pre: self.pre, post: self.post, owned: scene(&self.owned), killed: scene(&self.killed) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct FailureData {
    pub key: String,
    #[serde(default)]
    pub condition: Option<serde_json::Value>,
    /// The presentation events the row plays when it fires.
    #[serde(default)]
    pub presentation: EventList,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct InlineFailure {
    #[serde(default)]
    pub condition: Option<serde_json::Value>,
    /// The failure text id (None: the challenge type's default).
    #[serde(default)]
    pub text: Option<String>,
}

impl ObjectiveData {
    /// The inline failure behind a fired failure row: rows past the with-events ones are the inline list.
    pub(crate) fn inline_failure(&self, row: usize) -> Option<&InlineFailure> {
        row.checked_sub(self.failures.len()).and_then(|j| self.failures_inline.get(j))
    }
}

/// One exported presentation event (`progression.presentation_events`: 16-byte records, research b892 / b943).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct EventRow {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub args: [Option<String>; 2],
    #[serde(default)]
    pub mask: u32,
}

/// A row's presentation events; an export from before the event lists has only their count.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum EventList {
    Count(usize),
    Events(Vec<EventRow>),
}

impl Default for EventList {
    fn default() -> Self {
        Self::Count(0)
    }
}

/// Starts a challenge's presentation group (owner = the row id); the group id to wait for with `Presenter::take_finished`,
/// None when there is nothing to play (no events, an export with counts only) or the queue dropped it.
pub(crate) fn start_presentation(presenter: Option<&mut crate::presentation_run::Presenter>, owner: &str, slot: &str, events: &EventList) -> Option<String> {
    let events = events.events();
    let p = presenter.filter(|_| !events.is_empty())?;
    let id = format!("{owner}/{slot}");
    let started = p.manager.start(skate_core::presentation::Group { id: id.clone(), owner: owner.to_owned(), events });
    info!("CHALLENGE_PRESENTATION {id} {started:?}");
    (started != skate_core::presentation::Started::Dropped).then_some(id)
}

impl EventList {
    pub fn len(&self) -> usize {
        match self {
            Self::Count(n) => *n,
            Self::Events(e) => e.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The events for the presentation manager (none from a count-only export).
    pub fn events(&self) -> Vec<skate_core::presentation::Event> {
        match self {
            Self::Count(_) => Vec::new(),
            Self::Events(e) => e.iter().map(|r| skate_core::presentation::Event { kind: r.kind.clone(), args: r.args.clone(), mask: r.mask }).collect(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ObjectiveSets {
    #[serde(default)]
    pub owned: Vec<ObjectiveData>,
    #[serde(default)]
    pub killed: Vec<ObjectiveData>,
}

/// ObjectiveFlow's default when a challenge row chain lacks it: mode 0, window 1.
pub(crate) fn default_flow() -> [u32; 2] {
    [0, 1]
}

/// eTriggerActivationMode to the group's modes (b864). Modes 1 and 2 / 3 without their activation volume read as
/// immediate [inferred]; own the spot uses 0 and 5.
fn activation(mode: u32, volume: Option<&str>) -> Activation {
    let volume = volume.and_then(|v| u64::from_str_radix(v, 16).ok());
    match (mode, volume) {
        (2 | 3, Some(volume)) => Activation::Volume { volume, fail_on_exit: mode == 3 },
        (4, _) => Activation::Wipeout,
        (5, _) => Activation::Sequence,
        _ => Activation::Immediate,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DataObjectives {
    group: Group,
    /// The rows with ActivationMode 1, which the challenge start turns active (82C61158).
    start_rows: Vec<usize>,
    programs: Vec<(Program, Option<Program>)>,
    /// Per objective: its failure rows' programs by row index (None: the row never fires).
    failures: Vec<Vec<Option<Program>>>,
    /// Per objective: its hint rows' programs by row index (None: the row never fires).
    hints: Vec<Vec<Option<Program>>>,
    names: Names,
    vars: Vec<Vec<Value>>,
    globals: Vec<Value>,
    /// The challenge's volumes as (`name`, id) for EnteredVolume's `DISTRICT|name` argument.
    volumes: Vec<(String, u64)>,
    /// The volumes the player is in (IsInVolume), kept ahead of the group's own message handling.
    inside: Vec<u64>,
    /// This frame's skater flags (ObjectiveLocomotion / Wipeout).
    pub skater: SkaterFacts,
    /// Per objective: the HUD counter SetFractionValue set (+0x508), and its FractionTotal.
    counts: Vec<i32>,
    totals: Vec<i16>,
    /// Leader.AddFollowIndicator / RemoveFollowIndicator (competitor, on) in call order, for the follow the leader host.
    pub follow_indicator: Vec<(u32, bool)>,
    /// Trick group key -> member trick keys (b863), and the tricks announced this frame.
    trick_groups: TrickGroups,
    pub(crate) world: skate_core::challenges::api::WorldSnapshot,
    /// A park tutorial's dropper state; its natives error without one.
    pub(crate) park: Option<skate_core::challenges::park::ParkScene>,
    pub tricks_this_frame: Vec<u64>,
    /// The tricks announced this frame (BeganTrick).
    pub tricks_began: Vec<u64>,
}

pub(crate) type TrickGroups = std::sync::Arc<std::collections::BTreeMap<u64, std::collections::BTreeSet<u64>>>;

/// The install's challenge trick groups (`skate_data::objective_program::trick_groups`), read once per asset root and
/// shared by every challenge host.
pub(crate) fn trick_groups(asset_root: &std::path::Path) -> TrickGroups {
    trick_data(asset_root).0
}

/// Scoring trick key -> label text id (`skate_data::objective_program::trick_labels`), the ABD list's text.
pub(crate) type TrickLabels = std::sync::Arc<std::collections::BTreeMap<u64, String>>;

pub(crate) fn trick_labels(asset_root: &std::path::Path) -> TrickLabels {
    trick_data(asset_root).1
}

fn trick_data(asset_root: &std::path::Path) -> (TrickGroups, TrickLabels) {
    type Cached = (std::path::PathBuf, TrickGroups, TrickLabels);
    static CACHE: std::sync::Mutex<Option<Cached>> = std::sync::Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, groups, labels)) = cache.as_ref().filter(|(root, ..)| root == asset_root) {
        return (groups.clone(), labels.clone());
    }
    let collections = skate_data::collections::Collections::load(asset_root).ok();
    let groups = std::sync::Arc::new(collections.as_ref().map(skate_data::objective_program::trick_groups).unwrap_or_default());
    let labels = std::sync::Arc::new(collections.as_ref().map(skate_data::objective_program::trick_labels).unwrap_or_default());
    info!("CHALLENGE_TRICK_GROUPS {} (labels {})", groups.len(), labels.len());
    *cache = Some((asset_root.to_path_buf(), groups.clone(), labels.clone()));
    (groups, labels)
}

fn trick_key(name: &str) -> u64 {
    skate_data::attrib_hash::hash(name)
}

struct Eval<'a> {
    programs: &'a [(Program, Option<Program>)],
    failures: &'a [Vec<Option<Program>>],
    hints: &'a [Vec<Option<Program>>],
    names: &'a Names,
    vars: &'a mut [Vec<Value>],
    globals: &'a mut [Value],
    volumes: &'a [(String, u64)],
    inside: &'a [u64],
    statuses: Vec<State>,
    flow: Vec<FlowCommand>,
    /// AwardSequencePointsImmediately calls as (objective index, the line's score).
    awards: Vec<(usize, i32)>,
    /// SetFractionValue calls as (objective, count), in call order.
    counts: Vec<(usize, i32)>,
    skater: SkaterFacts,
    tricks_this_frame: &'a [u64],
    tricks_began: &'a [u64],
    trick_groups: &'a std::collections::BTreeMap<u64, std::collections::BTreeSet<u64>>,
    world: &'a skate_core::challenges::api::WorldSnapshot,
    park: Option<&'a mut skate_core::challenges::park::ParkScene>,
}

impl Eval<'_> {
    fn run(&mut self, p: &Program, i: usize, o: &Objective, ctx: Context, default: bool) -> bool {
        let volumes = self.volumes;
        let lookup = move |arg: &str| {
            let name = arg.rsplit('|').next().unwrap_or(arg);
            volumes.iter().find(|(n, _)| n == name).map(|(_, id)| *id)
        };
        let before = self.flow.len();
        let inner = ObjectiveApi { names: &self.names.api, objective: o, ctx, volume: &lookup, inside: self.inside,
            statuses: &self.statuses, flow: &mut self.flow, skater: self.skater, tricks_this_frame: self.tricks_this_frame,
            tricks_began: self.tricks_began, trick_groups: self.trick_groups, key: &trick_key, world: self.world };
        let mut api = skate_core::challenges::park::WithPark { names: &self.names.api, park: self.park.as_deref_mut(), inner };
        let result = condition(p, &mut api, &mut self.vars[i], self.globals, default);
        // AwardSequencePointsImmediately belongs to the objective whose program called it.
        let mut kept = Vec::new();
        for c in self.flow.drain(before..) {
            match c {
                FlowCommand::AwardImmediately { score } => self.awards.push((i, score)),
                FlowCommand::Fraction(count) => self.counts.push((i, count)),
                other => kept.push(other),
            }
        }
        self.flow.extend(kept);
        result
    }
}

/// Test aid (scripted runs only): SKATE_FILM_FORCE_LINE=1 keeps IsInSequence true, so the autopilot rolling into a
/// line's first volume counts as being in a line; the row's own volumes and its clean line end still decide.
pub(crate) fn force_line() -> bool {
    static FORCE_LINE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FORCE_LINE.get_or_init(|| std::env::var("SKATE_FILM_FORCE_LINE").is_ok_and(|v| v == "1"))
}

impl Conditions for Eval<'_> {
    fn completion(&mut self, i: usize, o: &Objective, ctx: Context) -> bool {
        let programs = self.programs;
        self.run(&programs[i].0, i, o, ctx, true)
    }
    fn points_valid(&mut self, i: usize, o: &Objective, ctx: Context) -> bool {
        let programs = self.programs;
        programs[i].1.as_ref().is_some_and(|p| self.run(p, i, o, ctx, false))
    }
    /// 82C75490: the rows in order, the first that holds wins (later rows do not run; they share the objective's vars).
    fn failure(&mut self, i: usize, o: &Objective, ctx: Context) -> Option<usize> {
        let failures = self.failures;
        self.first_row(failures.get(i)?, i, o, ctx)
    }
    /// 82C755B8: the same walk over the hint rows (research b942).
    fn hint(&mut self, i: usize, o: &Objective, ctx: Context) -> Option<usize> {
        let hints = self.hints;
        self.first_row(hints.get(i)?, i, o, ctx)
    }
}

impl Eval<'_> {
    fn first_row(&mut self, rows: &[Option<Program>], i: usize, o: &Objective, ctx: Context) -> Option<usize> {
        rows.iter().enumerate().find_map(|(row, p)| p.as_ref().filter(|p| self.run(p, i, o, ctx, false)).map(|_| row))
    }
}

/// Compiles one kind of side rows (failures, hints) after the group's own API check: a row that does not load, or that
/// needs an unported API, drops that kind for this group only (the group still runs from data).
fn side_rows<'a>(id: &str, kind: &str, lists: impl Iterator<Item = &'a [FailureData]>, names: &mut Names) -> Vec<Vec<Option<Program>>> {
    let before = names.api.len();
    let mut error = None;
    let mut out: Vec<Vec<Option<Program>>> = lists
        .map(|rows| {
            rows.iter()
                .map(|f| match f.condition.as_ref().map(|c| program(c, names)).transpose() {
                    Ok(p) => p,
                    Err(e) => {
                        error.get_or_insert(format!("{} ({e})", f.key));
                        None
                    }
                })
                .collect()
        })
        .collect();
    let unported: Vec<String> = names.api[before..].iter().filter(|n| !skate_core::challenges::api::ported(n)).cloned().collect();
    if error.is_some() || !unported.is_empty() {
        info!("SKATE_CHALLENGE {id} {kind} rows NOT RETAIL YET: {error:?} unported API {unported:?}");
        out.iter_mut().for_each(Vec::clear);
    }
    out
}

/// What a banked sequence did to the group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Banked {
    /// An objective completed (the spot reached in a landed line).
    pub completed: bool,
    pub all_complete: bool,
    pub points: i32,
}

impl DataObjectives {
    /// MakeObjectivesFromGroup's +0x78 (b1056): the row's TrackUniqueTrickGroup key; tracked only when it names a
    /// loaded trick group (retail: the reference resolves to a collection).
    pub(crate) fn track_unique(&mut self, key: Option<u64>) {
        self.group.unique.members = key.and_then(|k| self.trick_groups.get(&k).cloned());
    }

    pub(crate) fn tracks_unique(&self) -> bool {
        self.group.unique.members.is_some()
    }

    /// Objectives.AddLastUniqueTrickToList (82C61900); the committed count.
    pub(crate) fn add_last_unique_trick(&mut self) -> usize {
        self.group.unique.add_last()
    }

    /// The committed unique tricks (group +0x80), in order.
    pub(crate) fn unique_tricks(&self) -> &[u64] {
        &self.group.unique.committed
    }

    /// The group for one objective set (own the spot: the owned set); None when the export has none or a program
    /// does not load (logged; the native check runs instead).
    pub(crate) fn new(id: &str, rows: &[ObjectiveData], volumes: Vec<(String, u64)>, trick_groups: TrickGroups) -> Option<Self> {
        if rows.is_empty() {
            return None;
        }
        let mut names = Names::default();
        let mut programs = Vec::new();
        for r in rows {
            let loaded = program(&r.condition, &mut names)
                .and_then(|c| Ok((c, r.points_valid.as_ref().map(|p| program(p, &mut names)).transpose()?)));
            match loaded {
                Ok(p) => programs.push(p),
                Err(e) => {
                    warn!("SKATE_CHALLENGE {id} objective {} does not load ({e}): native check", r.key);
                    return None;
                }
            }
        }
        let mut group = Group::new(rows.iter().map(|r| {
            let mut mask = [false; MASK_BYTES];
            for (i, on) in r.triggers.iter().take(MASK_BYTES).enumerate() {
                mask[i] = *on;
            }
            Definition { activation: activation(r.activation, r.activation_volume.as_deref()), mask, failure_first: r.failure_first, completes_group: r.completes_group }
        }));
        group.master = rows.iter().position(|r| r.master);
        let unported: Vec<&String> = names.api.iter().filter(|n| !skate_core::challenges::api::ported(n)).collect();
        if !unported.is_empty() {
            info!("SKATE_CHALLENGE {id} objectives NOT RETAIL YET: unported API {unported:?}");
            return None;
        }
        let mut failures = side_rows(id, "failure", rows.iter().map(|r| r.failures.as_slice()), &mut names);
        // The inline rows follow the with-events rows of their objective (b940), loaded on their own so one kind's
        // unported call does not drop the other; a dropped with-events list keeps its row count (None rows).
        let inline: Vec<Vec<FailureData>> = rows.iter().map(|r| r.failures_inline.iter().enumerate().map(|(j, f)| FailureData {
            key: format!("{}/inline{j}", r.key), condition: f.condition.clone(), presentation: EventList::Count(0) }).collect()).collect();
        let inline = side_rows(id, "inline failure", inline.iter().map(Vec::as_slice), &mut names);
        for ((list, r), extra) in failures.iter_mut().zip(rows).zip(inline) {
            list.resize(r.failures.len(), None);
            list.extend(extra);
        }
        let hints = side_rows(id, "hint", rows.iter().map(|r| r.hints.as_slice()), &mut names);
        let count = |l: &[Vec<Option<Program>>]| l.iter().map(Vec::len).sum::<usize>();
        let vars = vec![vec![Value::Nil; names.vars.len()]; rows.len()];
        let globals = vec![Value::Nil; names.globals.len()];
        info!("SKATE_CHALLENGE {id} objectives from data: {} rows, {} failure rows, {} hint rows, api {:?}", rows.len(),
            count(&failures), count(&hints), names.api);
        let start_rows = rows.iter().enumerate().filter(|(_, r)| r.activation == 1).map(|(i, _)| i).collect();
        Some(Self { group, start_rows, programs, failures, hints, names, vars, globals, volumes, inside: Vec::new(), skater: SkaterFacts::default(), counts: vec![0; rows.len()], totals: rows.iter().map(|r| r.fraction_total).collect(), follow_indicator: Vec::new(),
            trick_groups, tricks_this_frame: Vec::new(), tricks_began: Vec::new(), world: Default::default(), park: None })
    }

    pub(crate) fn handle(&mut self, message: Message) -> Vec<Event> {
        match message {
            Message::TriggerEnter { volume } if !self.inside.contains(&volume) => self.inside.push(volume),
            Message::TriggerExit { volume } => self.inside.retain(|&v| v != volume),
            // 82C71BD8: a waiting objective with trigger byte 13 clears its variables on a wipeout (Objective_ClearVars).
            Message::Wipeout => {
                for (o, vars) in self.group.objectives.iter().zip(self.vars.iter_mut()) {
                    if o.state == State::Armed && o.definition.mask[13] {
                        vars.fill(Value::Nil);
                    }
                }
            }
            _ => {}
        }
        let statuses = self.group.objectives.iter().map(|o| o.state).collect();
        let mut eval = Eval { programs: &self.programs, failures: &self.failures, hints: &self.hints, names: &self.names, vars: &mut self.vars, globals: &mut self.globals,
            volumes: &self.volumes, inside: &self.inside, statuses, flow: Vec::new(), awards: Vec::new(), counts: Vec::new(), skater: self.skater,
            tricks_this_frame: &self.tricks_this_frame, tricks_began: &self.tricks_began, trick_groups: &self.trick_groups, world: &self.world, park: self.park.as_mut() };
        let mut events = self.group.handle_with(message, &mut eval);
        for (i, score) in std::mem::take(&mut eval.awards) {
            if let Some(o) = self.group.objectives.get_mut(i) {
                o.points += score;
            }
        }
        for (i, count) in std::mem::take(&mut eval.counts) {
            if let Some(c) = self.counts.get_mut(i) {
                *c = count;
            }
        }
        for command in std::mem::take(&mut eval.flow) {
            match command {
                FlowCommand::Activate(i) => self.group.activate(i, &mut events),
                FlowCommand::Deactivate(i) => self.group.deactivate(i),
                // ResetAt 82C6F4D0 / ResetAll 82C6F430 both end in the activate pass (laptop round 20).
                FlowCommand::Reset(i) => {
                    self.group.reset(i, true);
                    self.clear_count(i);
                    if i < self.group.objectives.len() {
                        let [mode, count] = self.group.flow;
                        self.group.activate_flow(mode, count, &mut events);
                    }
                }
                FlowCommand::FailAll => self.group.fail_all(&mut events),
                FlowCommand::ResetAll => {
                    self.group.reset_all();
                    self.counts.fill(0);
                    self.vars.iter_mut().for_each(|v| v.fill(Value::Nil));
                    let [mode, count] = self.group.flow;
                    self.group.activate_flow(mode, count, &mut events);
                }
                FlowCommand::Fraction(_) => {}
                FlowCommand::FollowIndicator { competitor, on } => self.follow_indicator.push((competitor, on)),
                FlowCommand::AwardImmediately { .. } => {}
            }
        }
        events
    }

    /// ResetObjectives: every objective back to the start, activated, and a sequence begun.
    pub(crate) fn reset(&mut self, requirement: i32) {
        self.group.reset_all();
        self.counts.fill(0);
        self.group.requirement = requirement;
        self.vars.iter_mut().for_each(|v| v.fill(Value::Nil));
        let [mode, count] = self.group.flow;
        self.group.activate_flow(mode, count, &mut Vec::new());
        self.handle(Message::SequenceBegin);
    }

    /// A clean air's spin and body flips into every active objective (82C74738: obj+0x470 / +0x474).
    pub(crate) fn record_air(&mut self, spin_degrees: u32, flips: u32) {
        for o in self.group.objectives.iter_mut().filter(|o| o.state == State::Active) {
            o.records.air_spin_degrees = spin_degrees;
            o.records.air_body_flips = flips;
        }
    }

    pub(crate) fn record_powerslide(&mut self, length: f32) {
        self.group.record_powerslide(length);
    }

    /// A landed air into the first Skate's film measures.
    pub(crate) fn record_tweak(&mut self, stick: f32) {
        self.group.record_tweak(stick);
    }

    pub(crate) fn record_landed_air(&mut self, air: &skate_core::challenges::contest_run::CompletedAir) {
        self.group.record_landed_air(air);
    }

    /// An air's ObjectiveContextual records into every active objective (82C74738 -> 82C74C40).
    pub(crate) fn record_contextual(&mut self, records: &[skate_core::challenges::objectives::Contextual]) {
        self.group.record_contextual(records);
    }

    /// A completed grind's length into every active objective (82C74528: last, the line's sum and max).
    pub(crate) fn record_grind(&mut self, length: f32, rail: Option<[u64; 2]>) {
        self.group.record_grind(length, rail);
    }

    /// Reset.ResetAllObjectives (a tutorial's restart; ActivateStartObjectives follows): ResetAll 82C6F430 ends in the
    /// activate pass unconditionally (laptop round 20).
    pub(crate) fn reset_only(&mut self) {
        self.group.reset_all();
        self.counts.fill(0);
        self.vars.iter_mut().for_each(|v| v.fill(Value::Nil));
        let [mode, count] = self.group.flow;
        self.group.activate_flow(mode, count, &mut Vec::new());
    }

    /// A challenge start: the group's activate pass (82C6D168 by the challenge's ObjectiveFlow; mode 0 = every row
    /// through 82C75850, mode 0 -> active, the others armed), then ActivateChallengeStartObjectives (82C61158, b934):
    /// every row with ActivationMode 1 goes active.
    pub(crate) fn activate_first(&mut self) {
        let [mode, count] = self.group.flow;
        self.group.activate_flow(mode, count, &mut Vec::new());
        for &i in &self.start_rows {
            self.group.start_active(i);
        }
        self.handle(Message::SequenceBegin);
    }

    /// The objectives_shared start and re-arm: the group's activate pass (82C6D168) by its ObjectiveFlow (b934 §1): mode
    /// 0 (most films) every objective, so they can be done in any order; modes 1 / 2 a window of rows (anywhere films
    /// (1, 2), anywhere photos (1, 1)). [inferred: the first flow pass at the start; b934 reads it for the re-arm]
    pub(crate) fn activate_flow(&mut self) {
        let [mode, count] = self.group.flow;
        self.group.activate_flow(mode, count, &mut Vec::new());
        self.handle(Message::SequenceBegin);
    }

    /// The challenge row's ObjectiveFlow (82C60700 reads CE53161A0E754F51, default (0, 1); laptop round 18).
    pub(crate) fn set_flow(&mut self, flow: [u32; 2]) {
        self.group.flow = flow;
    }

    pub(crate) fn set_listing(&mut self, listing: ListingData) {
        self.group.listing = listing.into();
    }

    /// The goals the HUD and the View Objectives page list now, as indices into the group's `rows`.
    pub(crate) fn listed(&self, rows: &[ObjectiveData]) -> Vec<usize> {
        let lingers: Vec<u32> = self.group.objectives.iter().map(|o| o.linger).collect();
        listed(rows, &self.states(), &lingers, &self.group.listing)
    }

    /// The group row's PointRequirement (group +0x4C), the master objective's target.
    pub(crate) fn set_requirement(&mut self, requirement: i32) {
        self.group.requirement = requirement;
    }

    /// Group +0x218: WipeoutOver adds the bail's score (a Hall of Meat challenge, 82C6D890).
    pub(crate) fn set_wipeout_points(&mut self, on: bool) {
        self.group.wipeout_points = on;
    }
    /// Every objective's HUD counter (SetFractionValue), in row order.
    pub(crate) fn counts(&self) -> &[i32] {
        &self.counts
    }

    /// A single objective reset (82C73EB8) clears the counter only on a counter row (FractionTotal > 1).
    fn clear_count(&mut self, i: usize) {
        if self.totals.get(i).is_some_and(|&t| t > 1) {
            self.counts[i] = 0;
        }
    }

    /// Every objective's state, in row order (the objective HUD's rows).
    pub(crate) fn states(&self) -> Vec<State> {
        self.group.objectives.iter().map(|o| o.state).collect()
    }

    /// The graph's ResetObjective(group, i, true, false) on objectivefailed: progress cleared, state kept (b936).
    pub(crate) fn reset_one(&mut self, i: usize) {
        self.group.reset(i, false);
        self.clear_count(i);
    }

    pub(crate) fn enter(&mut self, volume: u64) {
        self.handle(Message::TriggerEnter { volume });
    }

    pub(crate) fn exit(&mut self, volume: u64) {
        self.handle(Message::TriggerExit { volume });
    }

    /// A banked sequence (cMsgSequenceComplete), then the next sequence's begin.
    pub(crate) fn bank(&mut self, score: i32, wiped_out: bool, requirement: i32) -> Banked {
        self.group.requirement = requirement;
        let events = self.handle(Message::SequenceComplete { score, clean: !wiped_out });
        self.handle(Message::SequenceBegin);
        Banked {
            completed: events.iter().any(|e| matches!(e, Event::Completed(_))),
            all_complete: events.contains(&Event::AllComplete),
            points: self.group.accumulated(),
        }
    }
}

/// One frame of what the player did, for the objective groups of a run (tutorials, films, follow the leader).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FeedInput<'a> {
    /// The world scripts' shared vars and ped states (WorldScripting.GetSharedVars, Pedestrian.GetState).
    pub world: Option<&'a skate_core::challenges::api::WorldSnapshot>,
    pub entered: &'a [u64],
    pub exited: &'a [u64],
    /// Banked sequences as (score, wiped out or session marker).
    pub banked: &'a [(i32, bool)],
    /// The score steps' awards (cMsgPointsAwarded, posted after the step's SequenceComplete).
    pub awarded: &'a [i32],
    /// 60 Hz challenge ticks this frame.
    pub ticks: u32,
    /// The player's physical state id and whether a sequence is running (scoring).
    pub state_id: u32,
    pub in_sequence: bool,
    /// Session marker this frame: true = used (Go To Marker), false = set (Place Marker).
    pub markers: &'a [bool],
    /// Trick keys done this frame (retail's trick-done message, b865) and begun this frame (BeganTrick).
    pub tricks: &'a [u64],
    pub began: &'a [u64],
    pub right_stick_y: f32,
    pub triggers: [f32; 2],
    /// The manual held now: (tail, seconds).
    pub manual: Option<(bool, f32)>,
    /// New push contacts this frame.
    pub pushes: u32,
    /// The player's counted grinds that ended this frame, by length (cMsgGrindCompleted).
    pub grinds: &'a [f32],
    pub pump_acceleration: f32,
    pub pump_user: bool,
    pub grind_rail: Option<[u64; 2]>,
    pub time_to_grind: f32,
    pub board_adjust: u32,
    /// A security guard runs after the player.
    pub chased: bool,
    /// Wipeout.IsWipeoutOver ([`wipeout_over`]).
    pub wipeout_over: bool,
    /// cMsgWipeout's IsAPhysicsTeleport ([`physics_teleport`]): such a bail arms and clears nothing.
    pub physics_teleport: bool,
    /// The wipeout's auto-reset requested (PhysOut_State +0x44 or +0x45, [`bail_reset`]).
    pub bail_reset: bool,
    /// The body tweak pose the last bail closed in (ObjectiveHOM.DidSpecificBodyTweakThisFrame).
    pub bail_pose: Option<usize>,
    /// The last closed bail's Hall of Meat total (ObjectiveHOM.GetScore).
    pub bail_score: u32,
    pub bail: skate_core::hall_of_meat::BailSummary,
    /// Leader.* distances to competitors 1..4 (follow the leader).
    pub competitor_distances: [Option<f32>; 4],
    /// The anywhere photographer's distance from the player's root while placed (AnywherePhoto.*, b1057).
    pub photographer: Option<f32>,
    pub live: LiveFacts,
}

/// The pose output's push-off fields (+605 flag, +588 score; b1059), read live.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PushOff {
    pub flag: bool,
    pub score: f32,
}

/// The live skater and pad values the objective API reads besides the edges (b894 §3 / §4 / §6).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LiveFacts {
    pub spin_half_turns: u32,
    pub fakie: bool,
    pub body_flips: u32,
    pub switch: bool,
    /// The natural stance is regular (the profile setting, not the riding stance).
    pub regular: bool,
    pub bumpers: [bool; 2],
    pub sticks: [f32; 2],
    pub right_stick_x: f32,
    pub speed: f32,
    pub sequence_score: i32,
    pub push_off: PushOff,
    /// A gesture plays (its publication to MotionGraph +0xCE4, 8258FB30): Gesture.IsGesturing.
    pub gesturing: bool,
    /// The line timer runs (`Trick.IsLineTimerOn`).
    pub line_timer: bool,
    /// The last finished air's contextual records (the physics air collector, b1100).
    pub air_context: skate_core::challenges::context_set::AirRecords,
}

/// The air states 200..202, the same test for the air collector and AirCompleted.
pub(crate) fn in_air_state(state_id: u32) -> bool {
    (200..=202).contains(&state_id)
}

/// XInput bumper bits in `RawInput::buttons` (input/platform.rs left_shoulder / right_shoulder).
const LEFT_BUMPER: u16 = 0x0100;
const RIGHT_BUMPER: u16 = 0x0200;

pub(crate) fn live_facts(skater: &crate::physics::SkaterRuntime, raw: &crate::input::RawInput) -> LiveFacts {
    let v = skater.centre_of_mass_output.velocity;
    let length = |a: [f32; 2]| (a[0] * a[0] + a[1] * a[1]).sqrt().min(1.0);
    LiveFacts {
        spin_half_turns: skater.scoring.half_turns(),
        fakie: skater.animation.packet.riding_fakie,
        body_flips: skater.scoring.body_flips(),
        switch: skater.animation.packet.riding_switch,
        regular: skater.animation.packet.regular_stance,
        bumpers: [raw.buttons & LEFT_BUMPER != 0, raw.buttons & RIGHT_BUMPER != 0],
        sticks: [length(raw.left), length(raw.right)],
        right_stick_x: raw.right[0],
        speed: (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(),
        sequence_score: skater.scoring.sequence_score() as i32,
        push_off: PushOff { flag: skater.player_input.physical.skeleton.response_changed_605 != 0,
            score: skater.player_input.physical.skeleton.response_change_588 },
        gesturing: skater.animation.motion.gesture_publication.is_some(),
        line_timer: skater.scoring.line_time() > 0.0,
        air_context: skater.air_context.last,
    }
}

/// The skater's edge facts and trick lists waiting for the next objective evaluation.
#[derive(Default)]
struct Pending {
    sequence_completed: bool,
    went_off_board: bool,
    went_on_board: bool,
    air_completed: bool,
    tricks: Vec<u64>,
    began: Vec<u64>,
}

/// At most this many objective evaluations catch up in one frame (a long frame does not replay seconds of them).
pub(crate) const MAX_EVALUATIONS_PER_FRAME: u32 = 4;

/// Feeds a run's objective groups from the player each frame: the skater facts, the frame's messages (volumes, air
/// completed, pushes, tricks, markers, banked sequences) and one evaluation per 60 Hz tick; the frame's edges wait for
/// the next evaluation and are spent once. Shared by the tutorial and the objectives_shared host.
#[derive(Default)]
pub(crate) struct ObjectiveFeed {
    was_off_board: bool,
    last_state: u32,
    pending: Pending,
    /// The spin of the air in progress (half turns), kept for its landing (GetDegreesOfSpin).
    air_half_turns: u32,
    air_tweak: f32,
    /// The body flips of the air in progress, kept for its landing (GetNumBodyFlips).
    air_flips: u32,
    /// The current manual's distance, m (speed integrated while it is held).
    manual_distance: f32,
    /// The push-off score last reported: our pose output keeps +605 set once written, so a push-off is reported when
    /// the flag is set and the score changed since the last evaluation [inferred: retail's clear of +605 is not read].
    last_push_off: Option<f32>,
    /// The rail of the grind in progress or last ground, for its GrindCompleted ids (msg+0x20 / +0x28).
    last_rail: Option<[u64; 2]>,
    /// The HoM wipeout scorer's "in bail" (82DAE4F0 +0x8B4): wiping out and no auto-reset requested.
    in_bail: bool,
    /// Wipeout / WipeoutOver waiting for the next evaluation.
    open_pending: bool,
    close_pending: bool,
    /// The air collector result last seen, so one air's records are recorded once.
    air_context_serial: u32,
    line_timer: bool,
}

impl ObjectiveFeed {
    /// Every group's events this frame, tagged with the group's index. Without `evaluating` the facts still update
    /// and the edges are still spent, but no message reaches the groups.
    pub(crate) fn step(&mut self, groups: &mut [&mut DataObjectives], input: &FeedInput, evaluating: bool) -> Vec<(usize, Event)> {
        let off = crate::tutorial_run::off_board(input.state_id);
        let in_air = in_air_state;
        let air_completed = in_air(self.last_state) && !in_air(input.state_id) && input.state_id != 300;
        // Wipeout arms the mode 4 objectives on the edge into the wipeout (82DA4010 collector kind 3); WipeoutOver
        // re-arms them when "in bail" falls (82DAE4F0: wiping out without an auto-reset request, so the reset
        // teleport's request ends the bail before the state leaves the wipeout).
        let bail_opened = input.state_id == 300 && self.last_state != 300;
        let in_bail = input.state_id == 300 && !input.bail_reset;
        let bail_closed = self.in_bail && !in_bail;
        self.in_bail = in_bail;
        self.last_state = input.state_id;
        if in_air(input.state_id) {
            self.air_half_turns = input.live.spin_half_turns;
            if input.triggers.iter().any(|t| *t > 0.0) {
                self.air_tweak = self.air_tweak.max(input.live.right_stick_x.abs()).max(input.right_stick_y.abs());
            }
            self.air_flips = input.live.body_flips;
        }
        self.manual_distance = if input.manual.is_some() { self.manual_distance + input.live.speed * input.ticks as f32 / 60.0 } else { 0.0 };
        let facts = SkaterFacts {
            in_sequence: input.in_sequence,
            sequence_completed: input.banked.iter().any(|(_, dirty)| !dirty),
            wiping_out: input.state_id == 300,
            wipeout_over: input.state_id == 300 && input.wipeout_over,
            bail_pose: input.bail_pose,
            bail_score: input.bail_score,
            bail: input.bail,
            off_board: off,
            went_off_board: off && !self.was_off_board,
            went_on_board: !off && self.was_off_board,
            grinding: (400..=405).contains(&input.state_id),
            on_board: !off && input.state_id != 300 && input.state_id < 700,
            on_ground: (100..=105).contains(&input.state_id),
            air_completed,
            in_air: in_air(input.state_id),
            right_stick_y: input.right_stick_y,
            triggers: input.triggers,
            manual: input.manual,
            pump_acceleration: input.pump_acceleration,
            last_pump_user: input.pump_user,
            grind_rail: input.grind_rail,
            time_to_grind: input.time_to_grind,
            board_adjust: input.board_adjust,
            competitor_distances: input.competitor_distances,
            spin_half_turns: input.live.spin_half_turns,
            fakie: input.live.fakie,
            switch: input.live.switch,
            regular: input.live.regular,
            // single player only so far (multiplayer sessions set it)
            online_game: false,
            bumpers: input.live.bumpers,
            sticks: input.live.sticks,
            right_stick_x: input.live.right_stick_x,
            speed: input.live.speed,
            manual_distance: self.manual_distance,
            sequence_score: input.live.sequence_score,
            finished_sequence_score: input.banked.iter().find(|(_, dirty)| !dirty).map_or(0, |(s, _)| *s),
            photographer_placed: input.photographer.is_some(),
            photographer_distance: input.photographer.unwrap_or(skate_core::challenges::photographer::NOT_PLACED),
            push_off: input.live.push_off.flag && self.last_push_off != Some(input.live.push_off.score),
            push_off_score: input.live.push_off.score,
            gesturing: input.live.gesturing,
            chased: input.chased,
        };
        if input.live.push_off.flag && input.ticks > 0 {
            self.last_push_off = Some(input.live.push_off.score);
        }
        for g in groups.iter_mut() {
            g.skater = facts;
            g.world = input.world.cloned().unwrap_or_default();
            g.tricks_this_frame = input.tricks.to_vec();
            g.tricks_began = input.began.to_vec();
        }
        self.was_off_board = off;
        let mut messages = Vec::new();
        messages.extend(input.exited.iter().map(|&volume| Message::TriggerExit { volume }));
        messages.extend(input.entered.iter().map(|&volume| Message::TriggerEnter { volume }));
        let air_context = &input.live.air_context;
        let new_air_context = air_context.serial != self.air_context_serial;
        self.air_context_serial = air_context.serial;
        if air_completed {
            // 82C74738: a clean air's spin (obj+0x470) and contextual records (AirOff, AirOnto, AirOver) into every
            // active objective before the message's evaluation.
            for g in groups.iter_mut() {
                g.record_air(self.air_half_turns * 180, self.air_flips);
                g.record_tweak(self.air_tweak);
                if new_air_context {
                    g.record_contextual(air_context.as_slice());
                }
            }
            self.air_half_turns = 0;
            self.air_tweak = 0.0;
            self.air_flips = 0;
            messages.push(Message::AirCompleted);
        }
        if input.grind_rail.is_some() {
            self.last_rail = input.grind_rail;
        }
        for &length in input.grinds {
            for g in groups.iter_mut() {
                g.record_grind(length, self.last_rail);
            }
            messages.push(Message::GrindCompleted);
        }
        // Queued posts (MsgBus_Post from 82DF0878): the post office drains after the world step that published them
        // and its objective tick (8285C968), so they land after this frame's first evaluation.
        self.open_pending |= bail_opened && !input.physics_teleport;
        self.close_pending |= bail_closed;
        messages.extend((0..input.pushes).map(|_| Message::SkaterPushed));
        messages.extend(input.tricks.iter().map(|&key| Message::TrickDone { key }));
        messages.extend(input.markers.iter().map(|&used| if used { Message::MarkerUsed } else { Message::MarkerSet }));
        // A line that lands with the timer running joins it; the timer's end drops what it held.
        let timer = input.live.line_timer;
        let edge = timer != std::mem::replace(&mut self.line_timer, timer);
        if edge && timer {
            messages.push(Message::LineTimer { on: true });
        }
        for &(score, dirty) in input.banked {
            messages.push(Message::SequenceComplete { score, clean: !dirty });
            messages.push(Message::SequenceBegin);
        }
        if edge && !timer {
            messages.push(Message::LineTimer { on: false });
        }
        messages.extend(input.awarded.iter().map(|&score| Message::PointsAwarded { score }));
        let mut events = Vec::new();
        let send = |groups: &mut [&mut DataObjectives], m: Message, events: &mut Vec<(usize, Event)>| {
            if evaluating {
                for (i, g) in groups.iter_mut().enumerate() {
                    events.extend(g.handle(m).into_iter().map(|e| (i, e)));
                }
            }
        };
        for m in messages {
            send(groups, m, &mut events);
        }
        // The objectives evaluate once per 60 Hz challenge tick, whatever the frame rate (a row's own counters keep
        // their time); the frame's edges wait for the next evaluation and are spent once. [inferred: retail's
        // evaluation rate is open, b1006]
        if !groups.is_empty() {
            let p = &mut self.pending;
            p.sequence_completed |= facts.sequence_completed;
            p.went_off_board |= facts.went_off_board;
            p.went_on_board |= facts.went_on_board;
            p.air_completed |= facts.air_completed;
            p.tricks.extend_from_slice(input.tricks);
            p.began.extend_from_slice(input.began);
        }
        for n in 0..input.ticks.min(MAX_EVALUATIONS_PER_FRAME) {
            let p = std::mem::take(&mut self.pending);
            let first = n == 0;
            for g in groups.iter_mut() {
                g.skater.sequence_completed = first && p.sequence_completed;
                g.skater.went_off_board = first && p.went_off_board;
                g.skater.went_on_board = first && p.went_on_board;
                g.skater.air_completed = first && p.air_completed;
                g.tricks_this_frame = if first { p.tricks.clone() } else { Vec::new() };
                g.tricks_began = if first { p.began.clone() } else { Vec::new() };
            }
            send(groups, Message::Tick { gated: false }, &mut events);
            if first && std::mem::take(&mut self.open_pending) {
                send(groups, Message::Wipeout, &mut events);
            }
            if first && std::mem::take(&mut self.close_pending) {
                send(groups, Message::WipeoutOver { score: i32::try_from(input.bail_score).unwrap_or(i32::MAX) }, &mut events);
            }
        }
        if evaluating {
            for g in groups.iter_mut() {
                g.group.advance_linger(input.ticks.saturating_sub(MAX_EVALUATIONS_PER_FRAME));
            }
        }
        events
    }
}

/// Wipeout.IsWipeoutOver (82C64890): the filtered state is the wipeout (mode 4) and the pose's over flag (+599) is set,
/// or the wipeout started its automatic reset: PhysOut_State +0x44 teleport countdown / +0x45 reset request, our state
/// flags 68 / 69 (research b1026 section 4).
pub(crate) fn wipeout_over(skater: &crate::physics::SkaterRuntime) -> bool {
    let physical = &skater.player_input.physical;
    over(physical.filtered_state_0, physical.skeleton.over_599, &skater.player_state.state_flags)
}

/// cMsgWipeout's IsAPhysicsTeleport (Score_DispatchPlayerEvents 82DF0878): PhysOut_State +0x45, the wipeout's auto-reset
/// teleport request, our state flag 69.
pub(crate) fn physics_teleport(skater: &crate::physics::SkaterRuntime) -> bool {
    skater.player_state.state_flags[69 - 52]
}

/// PhysOut_State +0x44 / +0x45 (state flags 68 / 69): the auto-reset teleport countdown or request.
pub(crate) fn bail_reset(skater: &crate::physics::SkaterRuntime) -> bool {
    let flags = &skater.player_state.state_flags;
    flags[68 - 52] || flags[69 - 52]
}

fn over(filtered: u32, over_599: u8, flags: &[bool; 36]) -> bool {
    filtered == skate_core::physics::filtered_state::FilteredCategory::Wipeout as u32
        && (over_599 == 1 || flags[69 - 52] || flags[68 - 52])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_goal_inside_a_volume_names_it() {
        assert_eq!(activation(2, Some("00000000000000ff")), Activation::Volume { volume: 255, fail_on_exit: false });
        assert_eq!(activation(3, Some("00000000000000ff")), Activation::Volume { volume: 255, fail_on_exit: true });
        assert_eq!(activation(2, None), Activation::Immediate);
        assert_eq!(activation(5, Some("00000000000000ff")), Activation::Sequence);
    }

    #[test]
    fn set_fraction_value_counts_on_its_own_objective_and_a_reset_clears_only_counter_rows() {
        let set = |v: f64| serde_json::json!([{"return": {"api": "ObjectiveGameInfo.SetFractionValue", "args": [{"lit": v}]}}]);
        let mut counter = tick_row("c_0", 0, set(2.6));
        counter.fraction_total = 3;
        let rows = [counter, tick_row("c_1", 0, set(1.0))];
        let mut d = DataObjectives::new("c", &rows, Vec::new(), Default::default()).unwrap();
        d.activate_first();
        d.handle(Message::Tick { gated: false });
        assert_eq!(d.counts(), [3, 1], "rounded, per objective");
        let hud = crate::ftl_host::group_rows(&rows, &d);
        assert_eq!((hud[0].kind, hud[0].value.as_str()), (0, "#3/3"));
        assert_eq!((hud[1].kind, hud[1].value.as_str()), (crate::hud_challenge::CHECK_ROW, ""));
        d.reset_one(0);
        d.reset_one(1);
        assert_eq!(d.counts(), [0, 1], "82C73EB8 clears the count on a counter row only");
        d.reset_only();
        assert_eq!(d.counts(), [0, 0]);
    }

    #[test]
    fn the_challenge_start_activates_every_mode_1_row() {
        let never = || serde_json::json!([{"return": {"lit": false}}]);
        let rows = [tick_row("t_0", 1, never()), tick_row("t_1", 0, never()), tick_row("t_2", 4, never()), tick_row("t_3", 1, never())];
        let mut d = DataObjectives::new("t", &rows, Vec::new(), Default::default()).unwrap();
        d.activate_first();
        assert_eq!(d.states(), [State::Active, State::Active, State::Armed, State::Active], "mode 0 by the pass, mode 1 by the start, mode 4 waits for a bail");
        let mut d = DataObjectives::new("t", &rows[1..2], Vec::new(), Default::default()).unwrap();
        d.activate_first();
        assert_eq!(d.states(), [State::Active], "a mode-0-only group (tut_sksc_09)");
    }

    #[test]
    fn a_change_lingers_as_long_at_any_frame_rate() {
        let rows = [tick_row("t_0", 0, serde_json::json!([{"return": {"lit": false}}]))];
        let after = |frames: u32, ticks: u32, evaluating: bool| {
            let mut d = DataObjectives::new("t", &rows, Vec::new(), Default::default()).unwrap();
            d.activate_first();
            let mut feed = ObjectiveFeed::default();
            for _ in 0..frames {
                feed.step(&mut [&mut d], &FeedInput { ticks, state_id: 100, ..Default::default() }, evaluating);
            }
            d.group.objectives[0].linger
        };
        assert_eq!([after(30, 1, true), after(10, 3, true), after(3, 10, true)], [30; 3]);
        assert_eq!(after(30, 1, false), 60, "it stands still while the group is not evaluated");
    }

    fn tick_row(key: &str, activation: u32, body: serde_json::Value) -> ObjectiveData {
        let mut triggers = vec![false; 14];
        triggers[12] = true;
        ObjectiveData { key: key.into(), activation, activation_volume: None, fraction_total: 0, master: false, triggers, condition: serde_json::json!({"locals": 0, "body": body}),
            points_valid: None, failures: Vec::new(), failures_inline: Vec::new(), failure_first: false, completes_group: false, hints: Vec::new(),
            title_id: None, title_arg: None, display_in_hud: true, highlight: None, auto_highlight_timing: false }
    }

    #[test]
    fn the_wipeout_is_over_when_the_body_rests_or_the_auto_reset_starts() {
        let wipeout = skate_core::physics::filtered_state::FilteredCategory::Wipeout as u32;
        let mut flags = [false; 36];
        assert!(!over(wipeout, 0, &flags));
        assert!(over(wipeout, 1, &flags), "the pose's over flag (+599)");
        flags[68 - 52] = true;
        assert!(over(wipeout, 0, &flags), "the teleport countdown (+0x44)");
        flags = [false; 36];
        flags[69 - 52] = true;
        assert!(over(wipeout, 0, &flags), "the reset request (+0x45)");
        assert!(!over(wipeout + 1, 1, &flags), "only in the wipeout category");
    }

    /// Hall of Meat rows with activation mode 4 (b967): the bail opening arms them, `Wipeout.IsWipeoutOver` reads the
    /// pose's over flag while bailing, and the bail closing re-arms them for the next one.
    #[test]
    fn a_wipeout_objective_arms_on_the_bail_and_reads_wipeout_over() {
        use skate_core::challenges::objectives::State as S;
        let row = tick_row("hom_a_0", 4, serde_json::json!([{"return": {"api": "Wipeout.IsWipeoutOver", "args": []}}]));
        let mut d = DataObjectives::new("hom_a", &[row], Vec::new(), Default::default()).unwrap();
        d.activate_flow();
        let mut feed = ObjectiveFeed::default();
        let mut step = |d: &mut DataObjectives, state_id: u32, wipeout_over: bool| {
            feed.step(&mut [d], &FeedInput { ticks: 1, state_id, wipeout_over, ..Default::default() }, true)
        };
        step(&mut d, 100, false);
        assert_ne!(d.states()[0], S::Active, "mode 4 waits for a bail");
        step(&mut d, 300, false);
        assert_eq!(d.states()[0], S::Active, "the bail opening arms it");
        let events = step(&mut d, 300, true);
        assert!(events.iter().any(|(_, e)| matches!(e, Event::Completed(0))), "{events:?}");
        assert!(!step(&mut d, 100, true).iter().any(|(_, e)| matches!(e, Event::Completed(_))), "over only while bailing");
    }

    /// ObjectiveFlow (1, 1) (anywhere photos): the activate pass opens a window of one row.
    #[test]
    fn a_windowed_flow_activates_only_its_window() {
        use skate_core::challenges::objectives::State as S;
        let never = || serde_json::json!([{"return": {"lit": false}}]);
        let rows = [tick_row("p_0", 0, never()), tick_row("p_1", 0, never())];
        let mut d = DataObjectives::new("p", &rows, Vec::new(), Default::default()).unwrap();
        d.set_flow([1, 1]);
        d.activate_flow();
        assert_eq!(d.states(), [S::Active, S::Inactive]);
        let mut d = DataObjectives::new("p", &rows, Vec::new(), Default::default()).unwrap();
        d.activate_flow();
        assert_eq!(d.states(), [S::Active, S::Active], "the default (0, 1): every row");
    }

    /// 82C71BD8 acts only when cMsgWipeout's IsAPhysicsTeleport is 0 (the auto-reset teleport request, flag 69).
    #[test]
    fn a_physics_teleport_bail_arms_nothing() {
        use skate_core::challenges::objectives::State as S;
        let row = tick_row("hom_t_0", 4, serde_json::json!([{"return": {"lit": false}}]));
        let mut d = DataObjectives::new("hom_t", &[row], Vec::new(), Default::default()).unwrap();
        d.activate_flow();
        let mut feed = ObjectiveFeed::default();
        feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 100, ..Default::default() }, true);
        feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 300, physics_teleport: true, ..Default::default() }, true);
        assert_eq!(d.states()[0], S::Armed, "a teleport bail");
        feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 100, ..Default::default() }, true);
        feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 300, ..Default::default() }, true);
        assert_eq!(d.states()[0], S::Active, "a real bail");
    }

    /// 82DAE4F0: the bail ends when the auto-reset is requested, still in the wipeout state; the queued WipeoutOver
    /// lands after that frame's evaluation, so a row reading Wipeout.IsWipeoutOver still completes.
    #[test]
    fn the_auto_reset_request_ends_the_bail_after_the_frames_evaluation() {
        use skate_core::challenges::objectives::State as S;
        let over = tick_row("hom_r_0", 4, serde_json::json!([{"return": {"api": "Wipeout.IsWipeoutOver", "args": []}}]));
        let never = tick_row("hom_r_1", 4, serde_json::json!([{"return": {"lit": false}}]));
        let mut d = DataObjectives::new("hom_r", &[over, never], Vec::new(), Default::default()).unwrap();
        d.activate_flow();
        let mut feed = ObjectiveFeed::default();
        feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 100, ..Default::default() }, true);
        feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 300, ..Default::default() }, true);
        assert_eq!(d.states(), [S::Active, S::Active]);
        let events = feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 300, wipeout_over: true, bail_reset: true, ..Default::default() }, true);
        assert!(events.iter().any(|(_, e)| matches!(e, Event::Completed(0))), "{events:?}");
        assert_eq!(d.states()[1], S::Armed, "re-armed while still in the wipeout state");
        let events = feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 100, ..Default::default() }, true);
        assert!(events.is_empty(), "no second close on leaving the state: {events:?}");
    }

    /// 82C71BD8: a wipeout clears the variables of a waiting row with trigger byte 13, not of the others.
    #[test]
    fn a_wipeout_clears_the_variables_of_waiting_byte_13_rows() {
        let never = || serde_json::json!([{"return": {"lit": false}}]);
        let mut clears = tick_row("hom_v_0", 4, never());
        clears.triggers[13] = true;
        let mut active = tick_row("hom_v_2", 0, never());
        active.triggers[13] = true;
        let rows = [clears, tick_row("hom_v_1", 4, never()), active];
        let mut d = DataObjectives::new("hom_v", &rows, Vec::new(), Default::default()).unwrap();
        d.activate_flow();
        for v in d.vars.iter_mut() {
            *v = vec![Value::Num(1.0)];
        }
        d.handle(Message::Wipeout);
        assert_eq!(d.vars, [vec![Value::Nil], vec![Value::Num(1.0)], vec![Value::Num(1.0)]],
            "only the waiting byte 13 row; an active one keeps its variables");
    }

    /// ObjectiveHOM.DidSpecificBodyTweakThisFrame compares its pose with the one the last bail closed in (P+0x3540).
    #[test]
    fn a_body_tweak_objective_reads_the_pose_the_bail_closed_in() {
        let row = tick_row("hom_c_0", 0, serde_json::json!([{"return": {"api": "ObjectiveHOM.DidSpecificBodyTweakThisFrame",
            "args": [{"lit": 2}]}}]));
        let mut d = DataObjectives::new("hom_c", &[row], Vec::new(), Default::default()).unwrap();
        d.activate_flow();
        let mut feed = ObjectiveFeed::default();
        let mut step = |d: &mut DataObjectives, bail_pose: Option<usize>| {
            feed.step(&mut [d], &FeedInput { ticks: 1, state_id: 100, bail_pose, ..Default::default() }, true)
        };
        assert!(step(&mut d, Some(1)).is_empty(), "another pose");
        assert!(step(&mut d, Some(2)).iter().any(|(_, e)| matches!(e, Event::Completed(0))));
    }

    /// The ObjectiveHOM record getters read the last closed bail (b880 §3): hom_indu_01's "hit a vehicle" and
    /// hom_indu_08's "two bones at level 2 or more" shapes.
    #[test]
    fn hall_of_meat_record_getters_read_the_last_closed_bail() {
        let vehicle = tick_row("hom_indu_01_0", 0, serde_json::json!([{"return": {"cmp": "ge", "args": [
            {"api": "ObjectiveHOM.GetNumVehiclesHit", "args": []}, {"lit": 1}]}}]));
        let bones = tick_row("hom_indu_08_0", 0, serde_json::json!([{"return": {"cmp": "ge", "args": [
            {"api": "ObjectiveHOM.GetNumBonesGTOEDamageLevel", "args": [{"lit": 2}]}, {"lit": 2}]}}]));
        let mut d = DataObjectives::new("hom_x", &[vehicle, bones], Vec::new(), Default::default()).unwrap();
        d.activate_flow();
        let mut feed = ObjectiveFeed::default();
        let mut bail = skate_core::hall_of_meat::BailSummary::default();
        let mut step = |d: &mut DataObjectives, bail| {
            feed.step(&mut [d], &FeedInput { ticks: 1, state_id: 100, bail, ..Default::default() }, true)
        };
        assert!(step(&mut d, bail).is_empty());
        bail.vehicles = 1;
        bail.levels[3] = 2;
        bail.levels[7] = 4;
        let events = step(&mut d, bail);
        assert!(events.iter().any(|(_, e)| matches!(e, Event::Completed(0))) && events.iter().any(|(_, e)| matches!(e, Event::Completed(1))), "{events:?}");
        assert_eq!((bail.bones_at(2), bail.bones_at_least(2), bail.bones_at_least(0)), (1, 2, 2));
    }

    /// b894 §1: a counted grind sets the length getters and records the rail it was on (DidSpecificGrind).
    #[test]
    fn a_counted_grind_feeds_the_grind_length_getters_and_the_rail_list() {
        let long = tick_row("g_0", 0, serde_json::json!([{"return": {"cmp": "ge", "args": [
            {"api": "Grind.GetLastGrindLength", "args": []}, {"lit": 8.0}]}}]));
        let rail = tick_row("g_1", 0, serde_json::json!([{"return": {"api": "Grind.DidSpecificGrind", "args": [{"lit": 7.0}]}}]));
        let mut d = DataObjectives::new("g", &[long, rail], Vec::new(), Default::default()).unwrap();
        d.activate_flow();
        let mut feed = ObjectiveFeed::default();
        let grinding = FeedInput { ticks: 1, state_id: 400, grind_rail: Some([7, 9]), ..Default::default() };
        assert!(feed.step(&mut [&mut d], &grinding, true).is_empty());
        let short = feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 100, grinds: &[3.0], ..Default::default() }, true);
        assert_eq!(short.iter().filter(|(_, e)| matches!(e, Event::Completed(_))).count(), 1, "rail only: {short:?}");
        let events = feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 100, grinds: &[9.5], ..Default::default() }, true);
        assert!(events.iter().any(|(_, e)| matches!(e, Event::Completed(0))), "{events:?}");
    }

    /// b1100: a clean air's AirOver record reaches ObjectiveContextual.DidAchievement once, on the AirCompleted edge.
    #[test]
    fn an_air_over_a_dumpster_feeds_did_achievement() {
        use skate_core::challenges::context_set::{AirCollector, ContextSet};
        let row = tick_row("otl_0", 0, serde_json::json!([{"return": {"api": "ObjectiveContextual.DidAchievement",
            "args": [{"lit": 25.0}, {"lit": 2.0}]}}]));
        let mut d = DataObjectives::new("otl", &[row], Vec::new(), Default::default()).unwrap();
        d.activate_flow();
        let mut feed = ObjectiveFeed::default();
        let mut collector = AirCollector::default();
        let mut dumpster = ContextSet::default();
        dumpster.add(3, 42, 25);
        let mut frame = |d: &mut DataObjectives, collector: &mut AirCollector, state_id: u32, set: &ContextSet| {
            collector.step(set, in_air_state(state_id));
            let live = LiveFacts { air_context: collector.last, ..Default::default() };
            feed.step(&mut [d], &FeedInput { ticks: 1, state_id, live, ..Default::default() }, true)
        };
        assert!(frame(&mut d, &mut collector, 100, &ContextSet::default()).is_empty());
        assert!(frame(&mut d, &mut collector, 200, &ContextSet::default()).is_empty());
        assert!(frame(&mut d, &mut collector, 200, &dumpster).is_empty());
        let events = frame(&mut d, &mut collector, 100, &ContextSet::default());
        assert!(events.iter().any(|(_, e)| matches!(e, Event::Completed(0))), "{events:?}");
    }

    /// ResetAll 82C6F430: every row reset to inactive, then the activate pass (82C6F4B8) re-activates by the flow.
    #[test]
    fn reset_all_objectives_resets_then_reactivates_by_the_flow() {
        use skate_core::challenges::objectives::State as S;
        let reset = tick_row("hom_b_0", 0, serde_json::json!([{"call": {"api": "Reset.ResetAllObjectives", "args": [{"lit": true}]}},
            {"return": {"lit": false}}]));
        let other = tick_row("hom_b_1", 0, serde_json::json!([{"return": {"lit": false}}]));
        let mut d = DataObjectives::new("hom_b", &[reset, other], Vec::new(), Default::default()).unwrap();
        d.activate_flow();
        let mut feed = ObjectiveFeed::default();
        feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 100, ..Default::default() }, true);
        assert!(d.states().iter().all(|s| *s == S::Active), "flow (0, 1): every row again: {:?}", d.states());
        d.set_flow([1, 1]);
        feed.step(&mut [&mut d], &FeedInput { ticks: 1, state_id: 100, ..Default::default() }, true);
        assert_eq!(d.states(), [S::Active, S::Inactive], "flow (1, 1): a window of one");
    }

    /// The shape of retail's own the spot rows (b840): the spot (mode 5, byte 1, EnteredVolume, PointsValid
    /// IsSequenceNewlyCompletePoints) and the points objective (bytes 1 and 4, group points >= requirement).
    fn rows() -> Vec<ObjectiveData> {
        let mut spot_triggers = vec![false; 14];
        spot_triggers[1] = true;
        let mut points_triggers = spot_triggers.clone();
        points_triggers[4] = true;
        vec![
            ObjectiveData { key: "ots_a_0".into(), activation: 5, activation_volume: None, fraction_total: 0, master: false, triggers: spot_triggers,
                condition: serde_json::json!({"locals": 0, "body": [{"return": {"api": "ObjectiveTrigger.EnteredVolume",
                    "args": [{"lit": "1"}, {"lit": "DIST_DownTown|ots_a_spotvolume_01"}]}}]}),
                points_valid: Some(serde_json::json!({"locals": 0, "body": [{"return": {"api": "ObjectivePoints.IsSequenceNewlyCompletePoints", "args": []}}]})),
                failures: Vec::new(), failures_inline: Vec::new(), failure_first: false, completes_group: false, hints: Vec::new(), title_id: None, title_arg: None, display_in_hud: true, highlight: None, auto_highlight_timing: false },
            ObjectiveData { key: "global_points_objective".into(), activation: 0, activation_volume: None, fraction_total: 0, master: false, triggers: points_triggers,
                condition: serde_json::json!({"locals": 0, "body": [{"return": {"cmp": "ge", "args": [
                    {"api": "GetGroupAccumulatedPoints", "args": []}, {"api": "GetGroupPointsRequirement", "args": []}]}}]}),
                points_valid: None, failures: Vec::new(), failures_inline: Vec::new(), failure_first: false, completes_group: false, hints: Vec::new(), title_id: None, title_arg: None, display_in_hud: true, highlight: None, auto_highlight_timing: false },
        ]
    }

    #[test]
    fn own_the_spot_runs_from_the_exported_rows() {
        let mut d = DataObjectives::new("ots_a", &rows(), vec![("ots_a_spotvolume_01".into(), 0x55)], Default::default()).unwrap();
        d.reset(1000);
        assert_eq!(d.bank(5000, false, 1000), Banked::default(), "a line outside the spot");
        d.enter(0x55);
        assert_eq!(d.bank(600, false, 1000), Banked { completed: true, all_complete: false, points: 600 }, "not enough");
        d.reset(1000);
        d.enter(0x55);
        assert_eq!(d.bank(1500, true, 1000).completed, false, "a bail");
        d.enter(0x55);
        assert_eq!(d.bank(1500, false, 1000), Banked { completed: true, all_complete: true, points: 1500 });
    }

    /// Follow the leader's shape (b1006): the end volume to complete, the leader distance as the inline failure after
    /// one with-events row that never holds; the fired row indexes past the with-events rows.
    #[test]
    fn inline_failures_fire_after_the_with_events_rows() {
        let mut triggers = vec![false; 14];
        triggers[12] = true;
        let never = FailureData { key: "never".into(), condition: Some(serde_json::json!({"locals": 0, "body": [{"return": {"lit": false}}]})),
            presentation: EventList::Count(0) };
        let row = ObjectiveData { key: "ftl_0".into(), activation: 0, activation_volume: None, fraction_total: 0, master: false, triggers, points_valid: None,
            condition: serde_json::json!({"locals": 0, "body": [{"return": {"api": "ObjectiveTrigger.IsInVolume",
                "args": [{"lit": "1"}, {"lit": "DIST_DownTown|ftl_end"}]}}]}),
            failures: vec![never], failures_inline: vec![InlineFailure { condition: Some(serde_json::json!({"locals": 0, "body": [{"return":
                {"cmp": "ge", "args": [{"api": "Leader.GetDistanceToNearestAISkater", "args": []}, {"lit": 40.0}]}}]})), text: None }],
            failure_first: false, completes_group: false, hints: Vec::new(), title_id: None, title_arg: None, display_in_hud: true, highlight: None, auto_highlight_timing: false };
        let mut d = DataObjectives::new("ftl", std::slice::from_ref(&row), vec![("ftl_end".into(), 7)], Default::default()).unwrap();
        d.activate_first();
        d.skater.competitor_distances = [Some(25.0), None, None, None];
        assert!(d.handle(Message::Tick { gated: false }).is_empty(), "close enough");
        d.skater.competitor_distances = [Some(45.0), None, None, None];
        let events = d.handle(Message::Tick { gated: false });
        assert!(events.contains(&Event::FailureCondition { objective: 0, row: 1 }), "{events:?}");
        assert_eq!(row.inline_failure(1), row.failures_inline.first());
        assert_eq!(row.inline_failure(0), None);
    }
}
