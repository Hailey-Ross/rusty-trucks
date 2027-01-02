//! Contests in play (street / vert contests, demos), player first: a contest from `private/challenges.json` `contests`
//! runs through `skate_core::challenges::contest_run`. Start: the sign-up prompt at the contest's sign-up sphere
//! (challenges.rs), or `SKATE_CONTEST=<id>` on that contest's map. Details: docs/hails-additions/42-challenges.md#contests
use bevy::prelude::*;
use serde::Deserialize;
use crate::hud_challenge::{ChallengeHudState, Component, LeaderboardHud, LeaderboardRow, LEADERBOARD_NO_VARIANT,
    LEADERBOARD_RANK_NAME_FLOATSCORE, LEADERBOARD_RANK_NAME_SCORE};
use skate_core::challenges::contest_run::{Command, ContestRun, Event, Params, Round, RunType, State};
use skate_core::challenges::timers::TICKS_PER_SECOND;

#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct ContestRound {
    #[serde(default)]
    pub run_type: i32,
    /// eContestType (the round's scorer: Sequence 0 .. Grind_Only 16).
    #[serde(default)]
    pub variant: i32,
    #[serde(default)]
    pub round_time: i32,
    #[serde(default = "one")]
    pub ai_adjustment: f32,
    #[serde(default)]
    pub cumulative: bool,
    #[serde(default)]
    pub cumulative_min: i32,
    #[serde(default = "one_i")]
    pub solo_runs: i32,
    #[serde(default)]
    pub solo_ai_min: i32,
    #[serde(default)]
    pub solo_ai_max: i32,
    #[serde(default)]
    pub demo_target: Option<i32>,
    /// UseDemoSponsorCompetitors: the demo's pros ride the round's lines (contest_shared setup_round@380-389).
    #[serde(default)]
    pub demo_sponsors: bool,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub start_matrix: Option<[[f32; 4]; 4]>,
    /// Competitor n's start (child n of the start locator; the player is 0): setup_round's
    /// AI.RepositionAI(id, StartLocation, id).
    #[serde(default)]
    pub start_slots: Vec<[[f32; 4]; 4]>,
    /// ResultsScreenHALIDCol1..3: the results tables' column titles.
    #[serde(default)]
    pub result_columns: Vec<String>,
    /// The round's lead lines and timings (doc 42, Contest announcer).
    #[serde(default)]
    pub speech: RoundSpeech,
    /// The round's own course pieces (`RequiredChallengeHulls`), loaded for this round only (doc 42 "Challenge courses").
    #[serde(default)]
    pub hulls: Vec<String>,
    /// The round's `Paths` (AI.FilterPaths): which lines its riders may take.
    #[serde(default)]
    pub ai_paths: RoundPathsJson,
    /// RoundBoundary (inBoundary) and SpotVolumes (hitSpotVol), with their shapes.
    #[serde(default)]
    pub boundary_volume: Option<crate::challenges::Volume>,
    /// Areas that count as inside too (the first Skate's rounds may have several).
    #[serde(default)]
    pub more_boundaries: Vec<crate::challenges::Volume>,
    #[serde(default)]
    pub spot_volume_shapes: Vec<crate::challenges::Volume>,
    /// PathEndVolume: where a run ends (run_round triggerentercollision @197-378).
    #[serde(default)]
    pub path_end_volume: Option<crate::challenges::Volume>,
    /// RestartLastChanceVolume, one per start slot (None where the shape did not resolve): any of them makes the
    /// player restart at the start after a bail (setup_round@209-218).
    #[serde(default)]
    pub restart_volumes: Vec<Option<crate::challenges::Volume>>,
    /// RestartOnWipeout: the riders respawn at the start (setup_round@192-207, @229-252; AI.SetAIRespawnBehaviour).
    #[serde(default)]
    pub restart_on_wipeout: bool,
    #[serde(default)]
    pub presentation: RoundPresentation,
}

/// The round's own groups: before its countdown, and at its start (doc 42 "Contest round start").
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct RoundPresentation {
    #[serde(default)]
    pub intro: crate::challenge_objectives::EventList,
    #[serde(default)]
    pub start: crate::challenge_objectives::EventList,
}

/// Where a round's setup stands between the placement and its countdown (doc 42 "Contest round start").
#[derive(Clone, Debug, PartialEq)]
enum RoundWait {
    Load(f32),
    Intro(String),
    PostNis(f32),
}

/// `ai_paths` as exported: `{names, all_paths, param}`, or a bare name list (exports before 2026-11-11, which did not
/// keep the FilterDisabled flag; taken as filter on).
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum RoundPathsJson {
    Full {
        #[serde(default)]
        names: Vec<String>,
        #[serde(default = "yes")]
        all_paths: bool,
        #[serde(default)]
        param: u32,
    },
    Names(Vec<String>),
}

impl Default for RoundPathsJson {
    fn default() -> Self {
        Self::Names(Vec::new())
    }
}

fn yes() -> bool {
    true
}

impl RoundPathsJson {
    pub(crate) fn paths(&self) -> skate_core::challenges::path_filter::RoundPaths {
        use skate_core::challenges::path_filter::RoundPaths;
        match self {
            Self::Full { names, all_paths, param } => RoundPaths { names: names.clone(), all_paths: *all_paths, param: *param },
            Self::Names(names) => RoundPaths { names: names.clone(), all_paths: names.is_empty(), param: 0 },
        }
    }
}

fn one() -> f32 {
    1.0
}
fn one_i() -> i32 {
    1
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Contest {
    pub id: String,
    #[serde(default)]
    pub map: Option<String>,
    #[serde(default)]
    pub demo: bool,
    /// Mission.GetTitle on the results dialog: the localized title from setup, else its text id.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub title_id: Option<String>,
    #[serde(default)]
    pub competitors: Vec<crate::race_host::CompetitorRow>,
    #[serde(default)]
    pub music_playlist: Option<String>,
    #[serde(flatten)]
    pub sign_up: crate::challenges::SignUpFields,
    pub rounds: Vec<ContestRound>,
    /// C.OutroNIS: the scene a single player win plays (research b1078).
    #[serde(default)]
    pub outro_nis: Option<crate::challenge_objectives::SceneJson>,
    /// C.IntroNIS: the scene a team contest plays before setup_challenge (nis_with_characters, research b1080).
    #[serde(default)]
    pub intro_nis: Option<crate::challenge_objectives::SceneJson>,
    /// C.IntroPresentationEvents: the group nis_overview plays first (b1080 section 1).
    #[serde(default)]
    pub intro: crate::challenge_objectives::EventList,
    /// The scene of the first sign-up, before the contest starts (SignupPresentationManager 8255CCB0).
    #[serde(default)]
    pub sign_up_events: crate::challenge_objectives::EventList,
    /// The record that keeps whether that scene was seen; None = the contest's own.
    #[serde(default)]
    pub sign_up_seen: Option<String>,
    #[serde(default)]
    pub teams: TeamsRow,
    /// CentralMessageHALIDNewLeadYou / CentralMessageHALIDNewLead (UpdateScore@611-631).
    #[serde(default)]
    pub lead_messages: LeadMessages,
    /// CentralMessageHALIDReturnToChallengeArea (run_round triggerexitcollision @31-34).
    #[serde(default)]
    pub return_to_area: Option<String>,
    /// CentralMessageHALIDTeamIndication: the round 1 countdown's team banner (countdown.stateenter @0-31).
    #[serde(default)]
    pub team_indication: Option<String>,
    /// TeamIntroductionDelay (framework default; countdown@1-30), else the run's 3 s.
    #[serde(default)]
    pub team_intro_delay: Option<f32>,
    /// The challenge's announcer character (its local data row, audio system +1036, research b1095); 104 = nobody.
    #[serde(default)]
    pub announcer: Option<u32>,
    /// The line its cutscenes ask for as the challenge's own (audio system +936); exports before 2026-12-31 lack it.
    #[serde(default)]
    pub announcer_line: Option<u32>,
}

/// A round's tSpeechInfo: the speaking character and the script line id (b1096).
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct SpeechInfo {
    pub character: u32,
    pub line: u16,
}

/// CurRound.AudioNewLeader / AudioLeadLate / AudioLeadEarly and their timings (seconds, points).
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct RoundSpeech {
    #[serde(default)]
    pub new_leader: Option<SpeechInfo>,
    #[serde(default)]
    pub lead_late: Option<SpeechInfo>,
    #[serde(default)]
    pub lead_early: Option<SpeechInfo>,
    #[serde(default)]
    pub new_leader_points: i32,
    #[serde(default)]
    pub new_leader_time: i32,
    #[serde(default)]
    pub lead_late_time: i32,
    #[serde(default)]
    pub lead_early_time: i32,
    #[serde(default)]
    pub round_start: Option<SpeechInfo>,
    #[serde(default)]
    pub round_start_history: Option<SpeechInfo>,
    #[serde(default)]
    pub round_end: Option<SpeechInfo>,
    #[serde(default)]
    pub round_end_warning: Option<SpeechInfo>,
    #[serde(default)]
    pub out_of_bounds_warning: Option<SpeechInfo>,
    #[serde(default)]
    pub round_end_warning_time: Option<i32>,
    #[serde(default)]
    pub out_of_bounds_warning_time: Option<i32>,
    #[serde(default)]
    pub run_complete: Option<SpeechInfo>,
    #[serde(default)]
    pub results: Option<SpeechInfo>,
    #[serde(default)]
    pub results_win: Option<SpeechInfo>,
    #[serde(default)]
    pub results_lose: Option<SpeechInfo>,
    #[serde(default)]
    pub eliminated: Option<SpeechInfo>,
}

/// countdown.stateenter (@103-180): AudioRoundStart with the round number as its modifier (event 0x6000: word 7 =
/// 1 << (n - 1), sub_824AA378); from round 2 AudioRoundStartHistory when every earlier round's winner is the player.
fn round_start_lines(speech: &RoundSpeech, round: usize, winners: &[Option<usize>]) -> Vec<crate::world_audio::AnnouncerSpeechEvent> {
    let mut out: Vec<_> = lead_line(speech.round_start, None)
        .map(|mut e| {
            e.words = vec![0; 8];
            e.words[7] = if round >= 1 { 1 << (round - 1) } else { 0 };
            e
        })
        .into_iter()
        .collect();
    if round > 1 && winners.iter().all(|w| *w == Some(0)) {
        out.extend(lead_line(speech.round_start_history, None));
    }
    out
}

/// results_screen.stateenter @776-831: AudioResultsScreen with the round number (word 7 bit, as 0x600B fills it),
/// then the win or lose line by who tops the round standings. Elimination contests (none on the disc) say
/// AudioEliminated instead when the player is out.
fn results_lines(speech: &RoundSpeech, round: usize, won: bool) -> Vec<crate::world_audio::AnnouncerSpeechEvent> {
    let mut out: Vec<_> = lead_line(speech.results, None)
        .map(|mut e| {
            e.words = vec![0; 8];
            e.words[7] = if round >= 1 { 1 << (round - 1) } else { 0 };
            e
        })
        .into_iter()
        .collect();
    out.extend(lead_line(if won { speech.results_win } else { speech.results_lose }, None));
    out
}

/// The round's earlier winner the countdown records (RoundWinnerIndex[n - 1]): with teams the player when the
/// player's team won every round so far, else none; without teams the standings' first place.
fn round_winner(teams: bool, player_team_wins: u32, round: usize, leader: usize) -> Option<usize> {
    if teams {
        (player_team_wins as usize == round - 1).then_some(0)
    } else {
        Some(leader)
    }
}

/// The standings' first place after the round scores change: a competitor passes the leader only with a strictly
/// higher score (UpdateScore's one place at a time past strictly lower scores).
fn next_leader(scores: &[f32], leader: usize) -> usize {
    let mut best = leader;
    for (c, s) in scores.iter().enumerate() {
        if *s > scores.get(best).copied().unwrap_or(f32::MIN) {
            best = c;
        }
    }
    best
}

/// One lead line: the script id names the announcer event (`411` -> `411_new_lead`); `pro` the skater it is about
/// (IndexToCharacterId: the player 0, a rider its voice; None = PlayNPCSpeechUsingAttribute without an index).
fn lead_line(info: Option<SpeechInfo>, pro: Option<u32>) -> Option<crate::world_audio::AnnouncerSpeechEvent> {
    let info = info.filter(|i| i.line != 0 && i.character != NO_ANNOUNCER)?;
    Some(crate::world_audio::AnnouncerSpeechEvent { event: crate::world_audio::AnnouncerLine::Name(info.line.to_string()), pro, words: Vec::new() })
}

/// What UpdateScore says when competitor `c` takes the lead (setup_code @504-731), in order.
fn lead_lines(speech: &RoundSpeech, teams: bool, solo: bool, elapsed: f32, left: f32, c: usize, pro: Option<u32>)
    -> (Vec<crate::world_audio::AnnouncerSpeechEvent>, bool) {
    let mut out = Vec::new();
    if teams {
        out.extend(lead_line(speech.new_leader, None));
        return (out, false);
    }
    let late = c == 0 && left < speech.lead_late_time as f32;
    let mut timer = false;
    if solo {
        out.extend(lead_line(speech.new_leader, pro));
    } else if elapsed < speech.lead_early_time as f32 {
        out.extend(lead_line(speech.lead_early, pro));
    } else {
        timer = true;
    }
    if late {
        out.extend(lead_line(speech.lead_late, pro));
    }
    (out, timer)
}

/// run_round.timerexpired's NewLeaderTimerID (@249-297): the rank 1 competitor, when it leads rank 2 by at least
/// AudioNewLeaderPoints.
fn new_leader_on_expiry(scores: &[f32], min_points: i32) -> Option<usize> {
    let mut order: Vec<usize> = (0..scores.len()).collect();
    order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]).then(a.cmp(b)));
    let first = *order.first()?;
    let second = order.get(1).map_or(0.0, |&i| scores[i]);
    (min_points as f32 <= scores[first] - second).then_some(first)
}

/// A contest's new lead text ids.
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct LeadMessages {
    #[serde(default)]
    pub you: Option<String>,
    #[serde(default)]
    pub other: Option<String>,
}

/// The announcer character value for nobody (sub_82488330 writes it for no running challenge).
const NO_ANNOUNCER: u32 = 104;
/// `PlayAnnouncerSpeech(307, n)`'s event (script id 307 -> 24684 `307_TypeWrong`, table 8224ED38, research b1095).
const TYPE_WRONG_EVENT: u16 = 24684;

/// `PlayAnnouncerSpeech(483)`'s event (`483_GloryRun`, 24724): a competitor took the lead in a solo run round.
const GLORY_RUN_EVENT: u16 = 24724;
/// eRunType SoloRun / SoloRunCycle (values by the enum's string order, b877 [inferred]; the disc uses 1 only).
const SOLO_RUN: i32 = 1;
const SOLO_RUN_CYCLE: i32 = 2;

/// UpdateScore's TookTheLead (contest_shared setup_code@415-503, read 2026-12-17): the scorer bubbles up one place
/// at a time past a competitor with a strictly lower round score, and passing into first place takes the lead; so do
/// the round's first points. A scorer tied with the leader before the score counts as not leading [inferred: retail's
/// tie order follows the earlier places].
fn took_the_lead(before: &[f32], after: &[f32], scorer: usize, first_points: bool) -> bool {
    if first_points {
        return true;
    }
    let others = |s: &[f32]| s.iter().enumerate().filter(|(i, _)| *i != scorer).map(|(_, v)| *v).fold(f32::MIN, f32::max);
    let (was, now) = (before.get(scorer).copied().unwrap_or(0.0), after.get(scorer).copied().unwrap_or(0.0));
    was <= others(before) && now > others(after)
}

/// UpdateScore's new lead message in a contest's other rounds (@611-631): the player gets CentralMessageHALIDNewLeadYou,
/// a rider CentralMessageHALIDNewLead in White with its name, both in the modified slot.
fn new_lead_message(texts: &LeadMessages, competitor: usize, name: Option<&String>) -> Option<crate::hud_central::CentralMessage> {
    if competitor == 0 {
        return texts.you.clone().map(crate::hud_central::CentralMessage::modified);
    }
    // The names are text ids (the look's name id) or `#` literals; as an argument the text goes in.
    let (arg, localize) = match name.map(|n| n.strip_prefix('#').map_or((n.clone(), true), |l| (l.to_owned(), false))) {
        Some((a, l)) => (Some(a), l),
        None => (None, false),
    };
    texts.other.clone().map(|t| crate::hud_central::CentralMessage { args: arg, localize_args: localize, ..crate::hud_central::CentralMessage::modified(t) })
}

/// The request words of `307_TypeWrong` with the variant's modifier: word 17 = 1 << (n - 1) (sub_824AA378, b1095).
fn type_wrong_words(modifier: u32) -> Vec<u32> {
    let mut words = vec![0; 18];
    words[17] = if modifier >= 1 { 1 << (modifier - 1) } else { 0 };
    words
}

/// The running contest names the announcer (sub_82488330 binds +1036 from the challenge's row when the running
/// challenge changes); a contest that ends leaves it to nobody. Written only when this host's choice changes, so a
/// film's or activity's character (`ftl_host::sync_announcer`) stands while no contest runs.
fn sync_announcer(contests: Res<Contests>, audio: Option<ResMut<crate::world_audio::LivingWorldAudio>>, mut last: Local<Option<u32>>) {
    let Some(mut audio) = audio else { return };
    let wanted = contests.run.as_ref().and_then(|s| s.contest.announcer).filter(|&m| m != NO_ANNOUNCER);
    if *last != wanted {
        info!("SKATE_CONTEST announcer {wanted:?}");
        *last = wanted;
        audio.announcer = wanted;
        audio.challenge_line = contests.run.as_ref().and_then(|s| s.contest.announcer_line);
    }
}

/// A team row's fields (Teams, IsGVR, TeamNames; research b1080 §6, b1092).
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct TeamsRow {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub gvr: bool,
    #[serde(default)]
    pub names: Vec<String>,
    /// IsGVR rows: the riders for a regular player, and for a goofy one (RaceCompetitors_Get 8256D970 reads one of
    /// these instead of Competitors by the player's stance setting; doc 42 "Team contests").
    #[serde(default)]
    pub competitors_regular: Vec<crate::race_host::CompetitorRow>,
    #[serde(default)]
    pub competitors_goofy: Vec<crate::race_host::CompetitorRow>,
    /// Per team its logo texture, `current_singleplayer` / `current` = the player's career logo (challenge field
    /// E10D67CDC096505D, research b1098).
    #[serde(default)]
    pub logos: Vec<String>,
}

/// The out-of-bounds static's time (contest_shared run_round.timerexpired @238, LOADK 5.0).
const OOB_EFFECT_SECONDS: f32 = 5.0;
/// How long a round start waits for its courses before it goes on without them (ours: retail waits on the load).
pub(crate) const COURSE_WAIT_SECONDS: f32 = 10.0;

/// 825A5B20's defaults when a team has no logo: element (v mod 8) of online_unranked_red / _blue, element 0 =
/// logo_team_red_7 / logo_team_blue_3. NOT RETAIL YET: v (82742E78) is not read; element 0 stands in.
pub(crate) const DEFAULT_TEAM_LOGOS: [&str; 2] = ["logo_object_team_logo_team_red_7_mat", "logo_object_team_logo_team_blue_3_mat"];

/// The two teams' logo textures for the team results (82561D50 fills the team table's logo keys from the
/// challenge's list: the career markers take the player's logo row; image_renderer's LoadTeamLogo shows them). An
/// IsGVR row's list is [logo_goofy, logo_regular]: team 0 takes goofy when the stance check is 1, else regular.
/// NOT RETAIL YET: that check (830CFD94 +0xC4 player, vt+0x80 == 1) is read as "the player rides goofy", not checked.
pub(crate) fn team_logo_assets(row: &TeamsRow, career_logo: Option<&str>, goofy: bool) -> [String; 2] {
    let swap = row.gvr && !goofy;
    [0, 1].map(|t| match row.logos.get(if swap { 1 - t } else { t }).map(String::as_str) {
        Some("current" | "current_singleplayer") => career_logo.map(|k| format!("logo_object_team_{k}_mat")).unwrap_or_default(),
        Some(asset) => asset.to_owned(),
        None => DEFAULT_TEAM_LOGOS[t].to_owned(),
    })
}

/// The AI riders' rows: on a team row the player's team first (the player plus `competitors - 1` teammates,
/// slots 1 .. N/2), then the listed competitors (8256D970 reads the selection, then Competitors). On a Goofy vs
/// Regular row the teammates are the player's own stance list shuffled; on other rows slot k is joined teammate k,
/// else `ambient_skater_0<k+1>` (8256D4F0's two name tables, at most two slots; doc 42 "Team contests").
/// 8256D4F0's second table (83043F2C): who rides a slot no joined teammate fills.
pub(crate) const FILL_INS: [&str; 2] = ["ambient_skater_01", "ambient_skater_02"];

pub(crate) fn rider_rows(contest: &Contest, teammates: &[String], regular: bool) -> Vec<String> {
    let gvr = if regular { &contest.teams.competitors_regular } else { &contest.teams.competitors_goofy };
    let rows = if contest.teams.gvr && !gvr.is_empty() { gvr } else { &contest.competitors };
    let listed = rows.iter().map(|c| c.character.clone());
    if contest.demo {
        return if contest.rounds.iter().any(|r| r.demo_sponsors) { listed.collect() } else { Vec::new() };
    }
    if !contest.teams.enabled {
        return listed.collect();
    }
    let mates = contest.competitors.len().saturating_sub(1);
    let own = if regular { &contest.teams.competitors_goofy } else { &contest.teams.competitors_regular };
    if contest.teams.gvr && !own.is_empty() {
        // 8256D704: positions 1.. upward, j = pool[cursor] % (i + 1); the pool at sel +0x28 stays zero (research b1104).
        let pool = [0u32; 8];
        let mut order: Vec<usize> = (0..own.len().min(8)).collect();
        let mut cursor = 0;
        for i in 1..order.len() {
            cursor = (cursor + 1) % pool.len();
            order.swap(i, pool[cursor] as usize % (i + 1));
        }
        return order.iter().take(mates).map(|&i| own[i].character.clone()).chain(listed).collect();
    }
    (0..mates.min(FILL_INS.len())).map(|k| teammates.get(k).cloned().unwrap_or_else(|| FILL_INS[k].to_owned())).chain(listed).collect()
}

/// The two team names as leaderboard names (text ids or #literals): teams::names with the player's team name.
pub(crate) fn team_display_names(row: &TeamsRow, regular: bool, player_team: Option<&str>, pick: usize) -> [String; 2] {
    use skate_core::challenges::teams::{names, NameTexts, TeamName};
    names(row.gvr, regular, &row.names, pick, &NameTexts::default()).map(|n| match n {
        TeamName::Text(id) => id,
        TeamName::PlayerTeam => format!("#{}", player_team.unwrap_or_default()),
        TeamName::Literal(s) => if s.starts_with('#') { s } else { format!("#{s}") },
    })
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    contests: Vec<Contest>,
}

pub(crate) fn load(assets: &std::path::Path) -> Result<Vec<Contest>, String> {
    let path = assets.join("private/challenges.json");
    let file: File = serde_json::from_slice(&std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(file.contests)
}

/// The contest's values for the run (eRunType 0 normal, 1 SoloRun, 3 TimedRunSingle; 4 TimedRunMulti and 5 run as
/// normal rounds: NOT RETAIL YET).
pub(crate) fn params(contest: &Contest, seed: u32, riders: usize) -> Params {
    let rounds = contest.rounds.iter().map(|r| Round {
        round_time: r.round_time.max(1) as f32,
        run_type: match r.run_type {
            1 => RunType::SoloRun { runs: r.solo_runs.max(1) as u32, ai_min: r.solo_ai_min as f32, ai_max: r.solo_ai_max as f32 },
            3 => RunType::TimedRunSingle,
            _ => RunType::Normal,
        },
        cumulative: r.cumulative,
        cumulative_min: r.cumulative_min as f32,
        ai_adjustment: r.ai_adjustment,
        demo_target: r.demo_target.map(|t| t as f32),
        out_of_bounds_reposition: r.speech.out_of_bounds_warning_time.map(|t| t as f32 + 3.0),
        restart_on_bail: !r.restart_volumes.is_empty(),
    }).collect();
    let mut p = Params::new(rounds, riders);
    p.demo = contest.demo;
    p.teams = contest.teams.enabled && !contest.demo;
    if let Some(d) = contest.team_intro_delay {
        p.team_intro_delay = d;
    }
    p.seed = seed;
    p
}

/// setup_round's UseIntScore (contest_shared setup_round.stateenter@742-785): Sequence and its trick types (0..6),
/// Air_Spin 12, Best_Line 14, Air_Only 15, Grind_Only 16 score in whole points (layout RankNameScore); the distance,
/// height, time, length and speed variants in floats (RankNameFloatscore). Enum values by the image's string order
/// (b877; the same order gives eRunType's values).
pub(crate) fn uses_int_score(variant: i32) -> bool {
    matches!(variant, 0..=6 | 12 | 14..=16)
}

/// The leaderboard rows' places: round score descending, a tie keeps the place above (end_round's PointSorter).
fn round_ranks(scores: &[f32]) -> Vec<i32> {
    scores.iter().map(|s| 1 + scores.iter().filter(|o| *o > s).count() as i32).collect()
}

/// The AI competitors' scores until AI riders exist. NOT RETAIL (retail's AI riders land their own tricks, native
/// code not read; research b1009 §8): one second before a normal round ends each AI scores the player's round score
/// times a seeded factor in this range. A mod can replace the range.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct AiScoreStandIn {
    pub min: f32,
    pub max: f32,
}

impl Default for AiScoreStandIn {
    fn default() -> Self {
        Self { min: 0.7, max: 1.3 }
    }
}

pub(crate) struct ContestState {
    pub contest: Contest,
    /// The hand port, and retail's contest_shared while Graph Challenges is on (the port answers the queries).
    pub run: crate::challenge_graph_contests::ContestDriver,
    /// A team row's two team names (teams::names; text ids or #literals).
    team_names: Option<[String; 2]>,
    /// The teams' logo textures (`team_logo_assets`).
    team_logos: [String; 2],
    carry: f32,
    rng: u32,
    ai_scored: bool,
    /// The leaderboard names: the player's, then each competitor's look name id.
    names: Vec<String>,
    go_shown: f32,
    /// The AI competitors riding the contest's lines (none for a demo or without exported lines).
    ai: Option<crate::contest_ai_host::ContestAi>,
    /// The round results dialog is open (the run waits for its Continue).
    dialog_open: bool,
    dialog_seconds: f32,
    /// The win's OutroNIS is playing (the run waits for its end, b1078).
    outro: bool,
    /// Its scene goes on behind the end dialog.
    scene_behind: bool,
    /// The next setup_round fades in: docs/hails-additions/42-challenges.md#round-fades
    fade_in_due: bool,
    /// The pause menu's Restart or Quit, for the next update.
    menu_request: Option<crate::challenge_menu::Request>,
    /// Per competitor (player 0): run_round's volume state, reset at setup_round.
    gates: Vec<skate_core::challenges::contest_run::Gates>,
    /// Per competitor: inside the round boundary, and which spot volumes hold it (bit per volume), last tick.
    inside: Vec<(bool, u64)>,
    wrong: skate_core::challenges::contest_run::WrongTricks,
    player_sequence: bool,
    /// UpdateScore's PointsScoredInThisRound: some competitor scored points this round (reset at the round's start).
    points_this_round: bool,
    /// The demo's objective completed this round (setup_round resets it).
    demo_complete: bool,
    /// NewLeaderTimerID: seconds left on the new leader line's timer.
    new_leader_timer: Option<f32>,
    /// Each competitor's voice for the lead lines' skater (the player 0).
    voices: Vec<Option<u32>>,
    /// RoundStandings[1].CIndex: the standings' first place, kept into the next round's countdown.
    leader: usize,
    /// RoundWinnerIndex: each finished round's winner as the countdowns record it.
    round_winners: Vec<Option<usize>>,
    /// AudioRoundEndWarningTimerID and OOBTimerID: seconds left.
    end_warning_timer: Option<f32>,
    out_of_bounds_timer: Option<f32>,
    /// Seconds of out-of-bounds static left before the player goes back inside the area.
    oob_static: Option<f32>,
    /// The run's Reposition came while the static still builds: the player goes there once it is full.
    oob_put_back: Option<[[f32; 4]; 4]>,
    /// The team intro plays: the start commands wait for its end (nis_with_characters.nischallengenotify).
    intro: Option<Vec<Command>>,
    /// The sign-up scene plays, before anything else: as `overview`.
    sign_up_scene: Option<(String, Vec<Command>, bool)>,
    /// nis_overview's intro group plays: its id, the held start commands and the player's stance for the team intro.
    overview: Option<(String, Vec<Command>, bool)>,
    /// wait_for_assetload's 0.5 s after that group (WaitOnPresEntitiesTimerID): seconds left, then as `overview`.
    asset_wait: Option<(f32, Vec<Command>, bool)>,
    /// The player inside the round's PathEndVolume, last tick.
    in_path_end: bool,
    /// The player's bail as run_round sees it: wipeout on the fall (state 300), wipeoutover when it closes.
    was_bailing: bool,
    bails_seen: u32,
    /// The start teleport and what followed it, held until the round's courses are in (course_hulls.rs), with the
    /// seconds waited.
    held: Vec<Command>,
    held_for: f32,
    released: bool,
    /// The round's setup after the placement, with the commands that follow it.
    round_wait: Option<(RoundWait, Vec<Command>)>,
}

/// The current round's own course pieces while the round is set up, run and scored; none once it cleans up (retail
/// contest_shared adds a round's hulls for the round and removes them at its end; the exact states are inferred,
/// research b1160).
pub(crate) fn round_hulls(state: &ContestState) -> Vec<String> {
    match state.run.state() {
        State::SetupRound | State::Countdown | State::RunRound | State::EndRound | State::Results => state
            .contest
            .rounds
            .get(state.run.round().saturating_sub(1))
            .map(|r| r.hulls.clone())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

#[derive(Resource, Default)]
pub(crate) struct Contests {
    pub contests: Vec<Contest>,
    loaded: bool,
    generation: Option<u64>,
    pub run: Option<ContestState>,
    /// Mission music triggers with the contest's playlist key (`game_audio::music_zones`).
    pub music: Vec<(u8, Option<String>)>,
    /// The last finished contest's result line (tests, the autopilot).
    pub result: Option<String>,
    pending: Vec<Command>,
    graph: crate::challenge_graph_runtime::GraphCache,
}

impl ContestState {
    pub(crate) fn menu_request(&mut self, request: crate::challenge_menu::Request) {
        self.menu_request = Some(request);
    }

    /// The team that won, once the outro plays.
    pub(crate) fn winning_team(&self) -> Option<usize> {
        if (self.outro || self.scene_behind) && self.run.teams() { crate::nis_overlays::contest_winner(self.run.team_totals()) } else { None }
    }
}

impl Contests {
    /// The contests and demos on `map` with a sign-up sphere, for the sign-up prompt (challenges.rs).
    pub(crate) fn offers<'a>(&'a self, map: Option<&'a std::path::Path>) -> impl Iterator<Item = crate::challenges::Offer> + 'a {
        self.contests.iter().filter_map(move |c| c.sign_up.offer(&c.id, if c.demo { "demos" } else { "contests" }, c.map.as_deref(),
            c.title_id.as_ref(), c.title.as_ref(), map).map(|mut o| {
                o.team_size = (c.teams.enabled && !c.demo).then_some(c.competitors.len());
                o.team_gvr = c.teams.gvr;
                o
            }))
    }
}

/// A new map: read the contests once, drop a run from the old map, start `SKATE_CONTEST` if it is on this one; a
/// sign-up (the prompt at the contest's sign-up sphere) starts its contest when nothing else runs.
fn arm(mut contests: ResMut<Contests>, config: Res<crate::config::Config>, map: Res<crate::map_transition::CurrentMap>,
    mut population: Option<ResMut<crate::living_world::PopulationState>>,
    mut signed: MessageReader<crate::challenges::ChallengeSignUp>, mut challenges: Option<ResMut<crate::challenges::Challenges>>,
    career: Option<Res<crate::career::CareerState>>, skater: Option<Res<crate::physics::SkaterRuntime>>,
    mut presenter: Option<ResMut<crate::presentation_run::Presenter>>, living: Option<Res<crate::living_world::LivingWorldSettings>>,
    poster: Option<Res<crate::poster_host::PosterScreen>>) {
    let mut wanted = None;
    if contests.generation != Some(map.generation) {
        contests.generation = Some(map.generation);
        if !contests.loaded {
            contests.loaded = true;
            contests.contests = load(&config.asset_root).unwrap_or_else(|e| {
                info!("SKATE_CONTESTS none ({e})");
                Vec::new()
            });
        }
        if let Some(mut run) = contests.run.take() {
            if let Some(p) = presenter.as_deref().filter(|_| run.fade_in_due) {
                p.clear_fade();
            }
            info!("SKATE_CONTEST {} dropped by the map change", run.contest.id);
            stop_intro(run.intro.is_some() || run.outro || run.scene_behind, presenter.as_deref());
            if (run.overview.is_some() || run.sign_up_scene.is_some() || run.round_wait.is_some())
                && let Some(p) = presenter.as_deref_mut() {
                p.manager.remove_owner(&run.contest.id, &mut p.handlers);
            }
            if let (Some(ai), Some(pop)) = (run.ai.as_mut(), population.as_deref_mut()) {
                ai.remove(pop);
            }
        }
        wanted = std::env::var("SKATE_CONTEST").ok();
    }
    let busy = contests.run.is_some() || challenges.as_deref().is_some_and(|c| c.run.is_some() || c.tutorial.is_some());
    for s in signed.read().filter(|s| s.body == crate::trigger_volumes::PLAYER && contests.contests.iter().any(|c| c.id == s.challenge)) {
        if busy {
            info!("SKATE_CONTEST sign-up {} ignored: a challenge is running", s.challenge);
        } else {
            info!("SKATE_CONTEST sign-up {}", s.challenge);
            wanted.get_or_insert_with(|| s.challenge.clone());
        }
    }
    let Some(wanted) = wanted else { return };
    let Some(contest) = contests.contests.iter().find(|c| c.id == wanted).cloned() else {
        info!("SKATE_CONTEST {wanted} not found");
        return;
    };
    if contest.map.as_deref().is_some_and(|m| map.path.as_deref().is_some_and(|p| !crate::teleport_menu::same_map(p, m))) {
        info!("SKATE_CONTEST {wanted} is not on {}", map.name);
        return;
    }
    let seed = (map.generation as u32).wrapping_mul(2_654_435_761) | 1;
    let joined = career.as_deref().map(|c| crate::poster_host::joined(&c.career.team)).unwrap_or_default();
    let teammates = match poster.as_deref() {
        Some(p) => p.riders(&contest.id, joined),
        None => joined,
    };
    let mut contest = contest;
    crate::race_host::pick_from_groups(&mut contest.competitors, u64::from(seed));
    let rows = rider_rows(&contest, &teammates, skater.as_deref().is_some_and(|s| s.animation.regular_stance()));
    let port = ContestRun::new(params(&contest, seed, rows.len()));
    let looks = crate::race_ai_host::looks(&config.asset_root);
    let mut names = vec![format!("#{}", crate::multiplayer::local_player_name(&config.asset_root))];
    names.extend(rows.iter().map(|c| looks.get(c).map_or_else(|| format!("#{c}"), |l| l.name_id.clone())));
    let ai = if contest.demo && rows.is_empty() { None } else {
        crate::contest_ai_host::ContestAi::load_with(&config.asset_root, &contest.id, &rows, crate::race_ai_host::start_seed(map.generation),
            !contest.teams.enabled)
    };
    let regular = skater.as_deref().is_some_and(|s| s.animation.regular_stance());
    // A row whose riders failed to load stays on the port: the graph would wait for them forever.
    let graph = if !rows.is_empty() && ai.is_none() {
        info!("SKATE_GRAPH_CONTEST {}: its riders did not load, the hand port runs it", contest.id);
        None
    } else {
        contest_graph_run(&mut contests.graph, crate::challenges::graph_assets(living.as_deref(), &config), challenges.as_deref(), &contest, rows.len())
    };
    let mut run = match graph {
        Some(g) => {
            {
                let mut a = g.contest.lock().unwrap();
                a.regular = regular;
                a.team_pick = seed as usize;
                a.team_name = career.as_deref().map(|c| c.career.team.name.clone()).unwrap_or_default();
            }
            crate::challenge_graph_contests::ContestDriver::with_graph(&contest.id, port, g)
        }
        None => crate::challenge_graph_contests::ContestDriver::port(&contest.id, port),
    };
    info!("SKATE_CONTEST start {} rounds={} ai={} demo={} teams={} riders={rows:?} graph={}", contest.id, contest.rounds.len(), rows.len(), contest.demo,
        contest.teams.enabled, run.on_graph());
    let commands = run.start();
    let n = rows.len() + 1;
    let npc_voices = std::fs::read(config.asset_root.join("private/living_world/skater_profiles.json"))
        .map(|b| crate::living_world::npc_voices(&b)).unwrap_or_default();
    let voices = std::iter::once(Some(0)).chain(rows.iter().map(|r| looks.get(r).and_then(|l| npc_voices.get(&l.look).copied()))).collect();
    let team_names = (contest.teams.enabled && !contest.demo).then(|| {
        team_display_names(&contest.teams, skater.as_deref().is_some_and(|s| s.animation.regular_stance()),
            career.as_deref().map(|c| c.career.team.name.as_str()), seed as usize)
    });
    let team_logos = team_logo_assets(&contest.teams, career.as_deref().and_then(|c| c.career.team.logo.as_deref()),
        !skater.as_deref().is_some_and(|s| s.animation.regular_stance()));
    contests.run = Some(ContestState { contest, run, team_names, team_logos, carry: 0.0, rng: seed, ai_scored: false, names, go_shown: 0.0, ai, dialog_open: false, dialog_seconds: 0.0, outro: false, scene_behind: false, fade_in_due: true, menu_request: None,
        gates: vec![Default::default(); n], inside: vec![(true, 0); n], wrong: Default::default(), player_sequence: false,
        points_this_round: false, demo_complete: false, new_leader_timer: None, voices, leader: 0, round_winners: Vec::new(), end_warning_timer: None,
        out_of_bounds_timer: None, oob_static: None, oob_put_back: None, in_path_end: false, was_bailing: false, bails_seen: challenges.as_deref().map_or(0, |c| c.bails_closed), intro: None, sign_up_scene: None, overview: None, asset_wait: None, held: Vec::new(), held_for: 0.0, released: false, round_wait: None });
    let regular = skater.as_deref().is_some_and(|s| s.animation.regular_stance());
    if let Some(state) = contests.run.as_mut() {
        let id = state.contest.id.clone();
        let seen = state.contest.sign_up_seen.clone().unwrap_or_else(|| id.clone());
        if challenges.as_deref().is_some_and(|c| c.records.get(&seen).discovery != crate::challenge_records::SEEN_INTRO)
            && let Some(group) = crate::challenge_objectives::start_presentation(presenter.as_deref_mut(), &id, "sign_up", &state.contest.sign_up_events)
        {
            info!("SKATE_CONTEST {id} sign-up scene {group}");
            if let Some(c) = challenges.as_deref_mut() {
                c.mark_seen(&seen);
            }
            state.sign_up_scene = Some((group, commands, regular));
            return;
        }
        if let Some(group) = crate::challenge_objectives::start_presentation(presenter.as_deref_mut(), &id, "intro", &state.contest.intro) {
            info!("SKATE_CONTEST {id} intro presentation {group}");
            state.overview = Some((group, commands, regular));
            return;
        }
    }
    match (contests.run.as_mut(), presenter.as_deref()) {
        (Some(state), Some(p)) if play_intro(state, p, regular) => {
            info!("SKATE_CONTEST {} intro {}", state.contest.id, state.contest.intro_nis.as_ref().map_or("", |s| s.scene.as_str()));
            state.intro = Some(commands);
        }
        _ => contests.pending = commands,
    }
}

/// Graph Challenges for a contest: the run on `contest_shared`, or None (opt-in off, data missing, a mod changed the
/// row, a row the translation does not cover, the graph setting up another competitor count than the host); every
/// reason but the opt-in is logged.
fn contest_graph_run(cache: &mut crate::challenge_graph_runtime::GraphCache, graph_assets: Option<&std::path::Path>,
    challenges: Option<&crate::challenges::Challenges>, contest: &Contest, ai: usize) -> Option<crate::challenge_graph_contests::GraphContest> {
    use crate::challenge_graph_contests::{port_only, GraphContest, GRAPH};
    let assets = graph_assets?;
    let id = &contest.id;
    if challenges.is_some_and(|c| c.mods.overrides.keys().any(|(_, o)| o == id)) {
        info!("SKATE_GRAPH_CONTEST {id}: a mod overrides its values, the hand port runs it");
        return None;
    }
    if let Some(why) = port_only(contest) {
        info!("SKATE_GRAPH_CONTEST {id}: {why}, the hand port runs it");
        return None;
    }
    let loaded = crate::challenges::graph_data(cache, assets, GRAPH, "SKATE_GRAPH_CONTEST")?;
    let mut probe = GraphContest::for_challenge(id, loaded).map_err(|e| warn!("SKATE_GRAPH_CONTEST {e}; the hand port runs it")).ok()?;
    probe.start();
    if probe.competitors() != ai + 1 {
        info!("SKATE_GRAPH_CONTEST {id}: the graph sets up {} competitors, the host {}; the hand port runs it", probe.competitors(), ai + 1);
        return None;
    }
    GraphContest::for_challenge(id, loaded).map_err(|e| warn!("SKATE_GRAPH_CONTEST {e}; the hand port runs it")).ok()
}

impl Contests {
    /// The player is pinned at its start slot: setup_round pins every competitor, run_round unpins them and end_round
    /// pins them again until the contest's cleanup (contest_shared, b877).
    pub(crate) fn player_pinned(&self) -> bool {
        self.run.as_ref().is_some_and(|r| !matches!(r.run.state(), State::RunRound | State::EndChallenge | State::EndOptions | State::Complete))
    }

    fn take_pending(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.pending)
    }
}

fn update(
    mut contests: ResMut<Contests>,
    challenges: Res<crate::challenges::Challenges>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    stand_in: Res<AiScoreStandIn>,
    (mut npc_events, npc_transforms, mut central): (
        MessageReader<crate::living_world::npc_skaters::NpcSkaterEvent>,
        Query<&Transform, With<crate::living_world::npc_skaters::NpcSkater>>,
        MessageWriter<crate::hud_central::CentralMessage>,
    ),
    mut hud: ResMut<ChallengeHudState>,
    mut end_dialog: Option<ResMut<crate::end_dialog_host::EndDialogScreen>>,
    mut autopilot: Option<ResMut<crate::autopilot::Autopilot>>,
    (time, mut oob, courses): (Res<Time>, Option<ResMut<crate::oob_static::OobStatic>>, Option<Res<crate::course_hulls::CourseHulls>>),
    (mut population, index, mut clocks, mut commands_ecs): (
        Option<ResMut<crate::living_world::PopulationState>>,
        Option<Res<crate::living_world::npc_skaters::NpcSkaterIndex>>,
        Query<&mut crate::living_world::npc_skaters::NpcRaceClock>,
        Commands,
    ),
    (mut career, mut presenter, mut announce, mut looks, mut scene_dialog): (MessageWriter<crate::career::ChallengeResult>, Option<ResMut<crate::presentation_run::Presenter>>,
        MessageWriter<crate::world_audio::AnnouncerSpeechEvent>, Option<ResMut<crate::screen_looks::ScreenLooks>>,
        Option<ResMut<crate::nis_player::SceneEndDialog>>),
) {
    let mut commands = contests.take_pending();
    let Some(state) = contests.run.as_mut() else { return };
    if hud.team_logos != state.team_logos {
        hud.team_logos.clone_from(&state.team_logos);
    }
    let names = state.team_names.clone().unwrap_or_default();
    if hud.team_names != names {
        hud.team_names = names;
    }
    // The outro's end (NISMan_Complete -> cMsgNISChallengeNotify, b1078 / b1084): played out or skipped alike, the
    // single player handler goes on to cleanup_challenge. A win scene opens the end dialog first and goes on behind it
    // (docs/hails-additions/43-career.md "Win scenes and the photo flash").
    if state.outro && scene_dialog.as_deref_mut().is_some_and(|s| s.take_due()) {
        if let Some(d) = end_dialog.as_deref_mut() {
            open_end_options(state, d, true);
            state.run.outro_dialog();
            (state.outro, state.scene_behind, state.dialog_open, state.dialog_seconds) = (false, true, true, 0.0);
        }
    }
    if state.outro {
        match presenter.as_deref().and_then(|p| p.nis.lock().ok().map(|h| h.finished)) {
            Some(false) => return,
            _ => {
                state.outro = false;
                info!("SKATE_CONTEST {} outro ended", state.contest.id);
                commands.extend(state.run.handle(Event::Continue));
            }
        }
    }
    if let Some((group, _, _)) = state.sign_up_scene.as_ref() {
        if !presenter.as_deref_mut().is_none_or(|p| p.take_finished(group)) {
            return;
        }
        let Some((_, held, regular)) = state.sign_up_scene.take() else { return };
        let id = state.contest.id.clone();
        info!("SKATE_CONTEST {id} sign-up scene ended");
        if let Some(group) = crate::challenge_objectives::start_presentation(presenter.as_deref_mut(), &id, "intro", &state.contest.intro) {
            state.overview = Some((group, held, regular));
            return;
        }
        if presenter.as_deref().is_some_and(|p| play_intro(state, p, regular)) {
            state.intro = Some(held);
            return;
        }
        commands.extend(held);
    }
    // nis_overview.presentationeventgroupfinished -> wait_for_assetload -> the team intro or setup_challenge.
    if let Some((group, _, _)) = state.overview.as_ref() {
        if !presenter.as_deref_mut().is_none_or(|p| p.take_finished(group)) {
            return;
        }
        let Some((_, held, regular)) = state.overview.take() else { return };
        info!("SKATE_CONTEST {} intro presentation ended", state.contest.id);
        state.asset_wait = Some((ASSET_WAIT_SECONDS, held, regular));
    }
    if let Some((left, _, _)) = state.asset_wait.as_mut() {
        *left -= time.delta_secs();
        if *left > 0.0 {
            return;
        }
        let Some((_, held, regular)) = state.asset_wait.take() else { return };
        if presenter.as_deref().is_some_and(|p| play_intro(state, p, regular)) {
            state.intro = Some(held);
            return;
        }
        commands.extend(held);
    }
    if state.intro.is_some() {
        if presenter.as_deref().and_then(|p| p.nis.lock().ok().map(|h| h.finished)) == Some(false) {
            return;
        }
        info!("SKATE_CONTEST {} intro ended", state.contest.id);
        commands.extend(state.intro.take().unwrap_or_default());
    }
    if let Some(request) = state.menu_request.take() {
        use crate::challenge_menu::Request;
        if state.round_wait.take().is_some()
            && let Some(p) = presenter.as_deref_mut() {
            p.manager.remove_owner(&state.contest.id, &mut p.handlers);
        }
        commands.extend(state.run.handle(match request {
            Request::Restart => Event::RestartChallenge,
            Request::Quit => Event::Abandon,
        }));
        if request == Request::Restart {
            // restartchallenge @143-158: a short fade out, and setup_round fades back in.
            if let Some(p) = presenter.as_deref() {
                p.start_fade(skate_core::presentation_fade::FadeMode::Out, RESTART_FADE_OUT_SECONDS);
            }
            state.fade_in_due = true;
        }
    }
    if state.dialog_open {
        use skate_core::challenges::end_dialog::Action;
        state.dialog_seconds += time.delta_secs();
        // The autopilot has no pad: it continues for the player after a short look (ours, test runs).
        if autopilot.as_ref().is_some_and(|a| a.requested) && state.dialog_seconds > AUTOPILOT_DIALOG_SECONDS {
            if let Some(d) = end_dialog.as_deref_mut().filter(|d| d.choice.is_none() && d.open) {
                info!("SKATE_CONTEST {} round results: the autopilot continues", state.contest.id);
                d.choice = Some(Action::Continue);
                d.open = false;
            }
        }
        match end_dialog.as_deref_mut() {
            Some(d) => {
                let event = match d.choice.take() {
                    Some(Action::Continue) => Some(Event::Continue),
                    Some(Action::Retry { .. }) => Some(Event::Retry),
                    _ => None,
                };
                if let Some(event) = event {
                    (d.results, d.other) = (None, None);
                    state.dialog_open = false;
                    stop_intro(std::mem::take(&mut state.scene_behind), presenter.as_deref());
                    state.fade_in_due |= event == Event::Retry;
                    commands.extend(state.run.handle(event));
                }
            }
            None => state.dialog_open = false,
        }
    }
    // run_round's volume and sequence handlers, then sequencecomplete with its gates (b1009 §2): every competitor's
    // banked line (the player's from the scoring runtime, a rider's own NpcSkaterEvent) is gated, then
    // UpdateScore(CIndex, points) (the run applies AIScoreAdjustment). A bailed line scores nothing.
    use crate::living_world::npc_skaters::NpcSkaterEvent;
    use skate_core::challenges::contest_run::{air_contest, air_points, gate_line, grind_points, uses_sequence, variant as kind, wrong_type_modifier, Gate, LineFacts};
    let round = state.contest.rounds.get(state.run.round().saturating_sub(1));
    let variant = round.map_or(0, |r| r.variant);
    let running = state.run.state() == State::RunRound;
    let npc_list: Vec<NpcSkaterEvent> = npc_events.read().cloned().collect();
    let rider_of = |state: &ContestState, id| state.ai.as_ref().and_then(|ai| ai.riders.iter().find(|r| r.npc == Some(id))).map(|r| r.id as usize);
    // Positions (hips height; [inferred]: retail tests the skater's own trigger body): the player, then each rider.
    let mut points: Vec<Option<[f32; 3]>> = vec![None; state.gates.len()];
    if let Some(p) = points.get_mut(0) {
        *p = Some(crate::trigger_volumes::player_points(&skater)[2]);
    }
    if let (Some(ai), Some(index)) = (state.ai.as_ref(), index.as_deref()) {
        for r in &ai.riders {
            let at = r.npc.and_then(|id| index.0.get(&id)).and_then(|e| npc_transforms.get(*e).ok()).map(|t| t.translation);
            if let (Some(t), Some(p)) = (at, points.get_mut(r.id as usize)) {
                *p = Some([t.x, t.y + 1.0, t.z]);
            }
        }
    }
    if let (true, Some(round)) = (running, round) {
        let boundary: Vec<_> = round.boundary_volume.iter().chain(&round.more_boundaries).map(|v| v.volume.shape.oriented_box()).collect();
        let spots: Vec<_> = round.spot_volume_shapes.iter().map(|v| v.volume.shape.oriented_box()).collect();
        // run_round.wipeout / wipeoutover: the player's bail and its end (the career host's closed bail count).
        let bailing = skater.physical_state_id() == 300;
        if bailing && !state.was_bailing {
            commands.extend(state.run.handle(Event::Wipeout { competitor: 0 }));
        }
        state.was_bailing = bailing;
        if challenges.bails_closed != state.bails_seen {
            state.bails_seen = challenges.bails_closed;
            commands.extend(state.run.handle(Event::WipeoutOver { competitor: 0 }));
        }
        // triggerentercollision @197-264: the player entering PathEndVolume while scoring says AudioRunComplete;
        // @353-366 a TimedRunSingle round then ends (the core's PathEnd).
        if let (Some(v), Some(at)) = (round.path_end_volume.as_ref(), points.first().copied().flatten()) {
            let now_in = v.volume.shape.oriented_box().contains_point(at);
            if now_in && !state.in_path_end {
                info!("SKATE_CONTEST player reached the path end");
                if let Some(line) = lead_line(round.speech.run_complete, None) {
                    info!("SKATE_CONTEST run complete: announcer {:?}", line.event);
                    announce.write(line);
                }
                commands.extend(state.run.handle(Event::PathEnd));
            }
            state.in_path_end = now_in;
        }
        for (c, at) in points.iter().enumerate() {
            let Some(at) = *at else { continue };
            let (was_in, was_mask) = state.inside[c];
            if !boundary.is_empty() {
                let now_in = boundary.iter().any(|b| b.contains_point(at));
                if now_in != was_in {
                    state.gates[c].boundary(now_in);
                    commands.extend(state.run.handle(Event::Boundary { competitor: c, inside: now_in }));
                    if c == 0 {
                        info!("SKATE_CONTEST player {} the round boundary", if now_in { "entered" } else { "left" });
                        // triggerexitcollision @31-34: HUD2.ShowCentralMessage(CentralMessageHALIDReturnToChallengeArea).
                        if !now_in {
                            let text = state.contest.return_to_area.clone().unwrap_or_else(|| crate::challenges::RETURN_TO_AREA.to_string());
                            // The first Skate's text names the seconds left.
                            let args = round.speech.out_of_bounds_warning_time.map(|t| (t + 3).to_string());
                            central.write(crate::hud_central::CentralMessage { args, ..crate::hud_central::CentralMessage::new(text) });
                        }
                        // triggerexitcollision @35-44 starts OOBTimerID (AudioOutOfBoundsWarningTime) when the round
                        // has the line; triggerentercollision @44-54 removes it.
                        // triggerentercollision @38-43: Effects.ResetEffect(OOB) for the local player.
                        if now_in {
                            state.oob_static = None;
                            state.oob_put_back = None;
                            if let Some(o) = oob.as_mut() {
                                o.reset();
                            }
                        }
                        state.out_of_bounds_timer = if now_in {
                            None
                        } else {
                            round.speech.out_of_bounds_warning.and(round.speech.out_of_bounds_warning_time).map(|t| t as f32)
                        };
                    }
                }
                state.inside[c].0 = now_in;
            }
            let mut mask = 0u64;
            for (i, s) in spots.iter().enumerate().take(64) {
                if s.contains_point(at) {
                    mask |= 1 << i;
                }
            }
            if variant != skate_core::challenges::contest_run::variant::BEST_LINE {
                for _ in 0..(mask & !was_mask).count_ones() {
                    state.gates[c].enter_spot();
                }
                for _ in 0..(was_mask & !mask).count_ones() {
                    state.gates[c].exit_spot();
                }
            }
            for index in (0..spots.len().min(64)).filter(|i| (mask ^ was_mask) & (1 << i) != 0) {
                commands.extend(state.run.handle(Event::SpotVolume { competitor: c, index, inside: mask & (1 << index) != 0 }));
            }
            state.inside[c].1 = mask;
        }
    }
    // sequencebegin: the player's scoring runtime opening a sequence, a rider's SequenceBegin.
    let player_active = skater.scoring.sequence_active();
    if running && player_active && !state.player_sequence {
        state.gates[0].sequence_begin(variant);
        commands.extend(state.run.handle(Event::SequenceBegin { competitor: 0 }));
    }
    state.player_sequence = player_active;
    // The lines: (competitor, points, tricks, flipped).
    for e in &npc_list {
        if let NpcSkaterEvent::SequenceBegin { id } = e
            && running
            && let Some(c) = rider_of(state, *id).filter(|c| *c < state.gates.len())
        {
            state.gates[c].sequence_begin(variant);
            commands.extend(state.run.handle(Event::SequenceBegin { competitor: c }));
        }
    }
    // setup_round @228-252: SetAIRespawnBehaviour(true, StartLocation) in a RestartOnWipeout round with restart volumes
    // (mods only; no disc round has them): a bailed rider comes back on its own start slot, not on its path.
    if running && round.is_some_and(|r| r.restart_on_wipeout && !r.restart_volumes.is_empty()) {
        for e in &npc_list {
            let NpcSkaterEvent::Respawned { id, .. } = e else { continue };
            let (Some(c), Some(r)) = (rider_of(state, *id), round) else { continue };
            let Some(start) = r.start_matrix.or_else(|| r.start_slots.first().copied()) else { continue };
            if let (Some(ai), Some(pop)) = (state.ai.as_mut(), population.as_deref_mut()) {
                let done = ai.reposition(c as u32, &start, &r.start_slots, &r.ai_paths.paths(), pop);
                info!("SKATE_CONTEST competitor {c} respawned at its start slot: {done}");
            }
        }
    }
    let lines = frame_lines(&challenges.banked_this_frame, &npc_list, |id| rider_of(state, id));
    let spot_count = round.map_or(0, |r| r.spot_volume_shapes.len());
    // run_round.sequencecomplete scores lines only with UseSequence. NOT RETAIL YET: Speed (8) still scores lines (its
    // own handler is not ported).
    let lines: Vec<_> = if uses_sequence(variant) || variant == kind::SPEED { lines } else { Vec::new() };
    for (c, raw, tricks, flipped) in lines {
        let gates = state.gates.get(c).copied().unwrap_or_default();
        let gate = gate_line(variant, spot_count, &gates, LineFacts { tricks: &tricks[..], flipped });
        let points = if gate == Gate::Scored { raw } else { 0.0 };
        if c == 0 && running && state.wrong.line(gate, points) {
            info!("SKATE_CONTEST wrong trick type warning (ID_CONTEST_WRONG_TYPE, speech 307 modifier {})", wrong_type_modifier(variant));
            // The message takes the text id alone (default style, no format strings), then PlayAnnouncerSpeech(307, n).
            central.write(crate::hud_central::CentralMessage::modified("ID_CONTEST_WRONG_TYPE"));
            announce.write(crate::world_audio::AnnouncerSpeechEvent { event: crate::world_audio::AnnouncerLine::Id(TYPE_WRONG_EVENT),
                pro: None, words: type_wrong_words(wrong_type_modifier(variant)) });
        }
        if c > 0 || gate != Gate::Scored {
            info!("SKATE_CONTEST competitor {c} line {raw} -> {points} ({gate:?})");
        }
        let before = state.run.round_scores().to_vec();
        let teams_before = state.run.team_round_scores();
        commands.extend(state.run.handle(Event::Score { competitor: c, points }));
        let first = !state.points_this_round && points > 0.0;
        state.points_this_round |= points > 0.0;
        let round = state.contest.rounds.get(state.run.round().saturating_sub(1));
        let solo = round.is_some_and(|r| matches!(r.run_type, SOLO_RUN | SOLO_RUN_CYCLE));
        let teams = state.contest.teams.enabled;
        let took = if teams {
            let (t, after) = (state.run.team_of(c), state.run.team_round_scores());
            teams_before[t] <= teams_before[1 - t] && after[t] > after[1 - t]
        } else {
            took_the_lead(&before, state.run.round_scores(), c, first)
        };
        if took && let Some(round) = round {
            let total = round.round_time as f32;
            let left = state.run.round_ticks().map_or(total, |t| t as f32 / TICKS_PER_SECOND);
            let (lines, timer) = lead_lines(&round.speech, teams, solo, total - left, left, c, state.voices.get(c).copied().flatten());
            if timer {
                state.new_leader_timer = Some(round.speech.new_leader_time as f32);
            }
            for line in lines {
                info!("SKATE_CONTEST competitor {c} took the lead: announcer {:?}", line.event);
                announce.write(line);
            }
        }
        if !teams && took {
            if solo {
                info!("SKATE_CONTEST competitor {c} took the lead: announcer 483 (483_GloryRun)");
                announce.write(crate::world_audio::AnnouncerSpeechEvent { event: crate::world_audio::AnnouncerLine::Id(GLORY_RUN_EVENT),
                    pro: None, words: Vec::new() });
            } else if let Some(message) = new_lead_message(&state.contest.lead_messages, c, state.names.get(c)) {
                info!("SKATE_CONTEST competitor {c} took the lead: {}", message.text);
                central.write(message);
            }
        }
    }
    // run_round.grindcompleted / aircompleted: every competitor's counted grinds (Grind_Length) and clean airs (the air
    // rounds) score by their measure after that competitor's gates: the player's, and each riding rider's own.
    let (grinds, airs) = frame_moves(skater.physical_state_id() != 300, &challenges.grinds_this_frame, &challenges.airs_this_frame,
        &npc_list, |id| rider_of(state, id));
    if variant == kind::GRIND_LENGTH {
        for (c, length) in grinds {
            let gates = state.gates.get(c).copied().unwrap_or_default();
            let (points, gate) = grind_points(&gates, length);
            info!("SKATE_CONTEST competitor {c} grind {length} -> {points} ({gate:?})");
            commands.extend(state.run.handle(Event::Grind { competitor: c, points, length }));
        }
    }
    if air_contest(variant) {
        for (c, air) in airs {
            let gates = state.gates.get(c).copied().unwrap_or_default();
            let raw = air_points(variant, &air).unwrap_or(0.0);
            let gate = gate_line(variant, spot_count, &gates, LineFacts::default());
            let points = if gate == Gate::Scored { raw } else { 0.0 };
            info!("SKATE_CONTEST competitor {c} air {raw} -> {points} ({gate:?})");
            commands.extend(state.run.handle(Event::Air { competitor: c, points, air }));
        }
    }
    let target = state.contest.rounds.get(state.run.round().saturating_sub(1)).and_then(|r| r.demo_target).filter(|_| state.contest.demo);
    if demo_objective(&mut state.demo_complete, state.run.state() == State::RunRound, state.run.round_scores()[0], target) {
        info!("SKATE_CONTEST demo target {target:?} reached: its objective completes");
        crate::screen_looks::post(looks.as_deref_mut(), crate::screen_looks::Look::ObjectiveComplete);
    }
    if state.run.state() == State::RunRound && !state.ai_scored && state.run.round_ticks().is_some_and(|t| t <= TICKS_PER_SECOND as i32) {
        state.ai_scored = true;
        let player = state.run.round_scores()[0];
        // The stand-in only for competitors without a riding rider (no exported line set, or not spawned).
        let riding: Vec<usize> = state.ai.as_ref().map_or_else(Vec::new, |ai| ai.riders.iter().filter(|r| r.npc.is_some()).map(|r| r.id as usize).collect());
        for c in (1..state.run.round_scores().len()).filter(|c| !riding.contains(c)) {
            state.rng ^= state.rng << 13;
            state.rng ^= state.rng >> 17;
            state.rng ^= state.rng << 5;
            let f = stand_in.min + (stand_in.max - stand_in.min) * (state.rng as f32 / u32::MAX as f32);
            commands.extend(state.run.handle(Event::Score { competitor: c, points: player * f }));
        }
    }
    if let Some(left) = state.new_leader_timer.as_mut() {
        *left -= time.delta_secs();
        if *left <= 0.0 {
            state.new_leader_timer = None;
            let speech = state.contest.rounds.get(state.run.round().saturating_sub(1)).map(|r| r.speech.clone()).unwrap_or_default();
            if state.run.state() == State::RunRound
                && let Some(leader) = new_leader_on_expiry(state.run.round_scores(), speech.new_leader_points)
                && let Some(line) = lead_line(speech.new_leader, state.voices.get(leader).copied().flatten()) {
                info!("SKATE_CONTEST new leader timer: competitor {leader} leads, announcer {:?}", line.event);
                announce.write(line);
            }
        }
    }
    // run_round.timerexpired: AudioRoundEndWarningTimerID (@212-228) and OOBTimerID (@229-248), single player.
    let speech = state.contest.rounds.get(state.run.round().saturating_sub(1)).map(|r| r.speech.clone()).unwrap_or_default();
    let oob_armed = state.out_of_bounds_timer.is_some();
    for (timer, info, name) in [(&mut state.end_warning_timer, speech.round_end_warning, "round end warning"),
        (&mut state.out_of_bounds_timer, speech.out_of_bounds_warning, "out of bounds warning")] {
        if let Some(left) = timer.as_mut() {
            *left -= time.delta_secs();
            if *left <= 0.0 {
                *timer = None;
                if let Some(line) = lead_line(info, None) {
                    info!("SKATE_CONTEST {name}: announcer {:?}", line.event);
                    announce.write(line);
                }
            }
        }
    }
    // run_round.timerexpired @233-239: Effects.StartEffect(OOB, 5.0). The run's Reposition (outOfBoundsTimerID,
    // timerexpired@481-500) comes 3 s into it; in retail the player is seen going back only once the static is full
    // (user's play), so a Reposition during the static waits for its end (doc 42 "Out-of-bounds static").
    if oob_armed && state.out_of_bounds_timer.is_none() {
        info!("SKATE_CONTEST out of bounds static");
        state.oob_static = Some(OOB_EFFECT_SECONDS);
        if let Some(o) = oob.as_mut() {
            o.start(OOB_EFFECT_SECONDS);
        }
    }
    if let Some(left) = state.oob_static.as_mut() {
        *left -= time.delta_secs();
        if *left <= 0.0 {
            state.oob_static = None;
            if let Some(m) = state.oob_put_back.take() {
                info!("SKATE_CONTEST {} static full: player back to the start {:?}", state.contest.id, &m[3][..3]);
                if let Err(e) = skater.travel_ex(m, None, true) {
                    warn!("SKATE_CONTEST teleport {e}");
                }
                if let Some(a) = autopilot.as_mut() {
                    a.host_teleported = true;
                }
            }
        }
    }
    let id = state.contest.id.clone();
    let courses_ready = |state: &ContestState| courses.as_deref().is_none_or(|c| c.ready_for(&state.contest.id, &round_hulls(state)));
    if let Some((mut wait, after)) = state.round_wait.take() {
        // Contest round start: docs/hails-additions/42-challenges.md#contest-round-start
        let done = match &mut wait {
            RoundWait::Load(left) | RoundWait::PostNis(left) => {
                *left -= time.delta_secs();
                *left <= 0.0
            }
            RoundWait::Intro(group) => presenter.as_deref_mut().is_none_or(|p| p.take_finished(group)),
        };
        let mut next = Some(wait.clone()).filter(|_| !done);
        if done && matches!(wait, RoundWait::Load(_)) {
            let n = state.run.round();
            let events = state.contest.rounds.get(n.saturating_sub(1)).map(|r| r.presentation.intro.clone()).unwrap_or_default();
            next = crate::challenge_objectives::start_presentation(presenter.as_deref_mut(), &id, &format!("round_intro_{n}"), &events)
                .map(RoundWait::Intro);
        }
        if done && next.is_none() && !matches!(wait, RoundWait::PostNis(_)) {
            if let Some(p) = presenter.as_deref().filter(|_| std::mem::take(&mut state.fade_in_due)) {
                p.start_fade(skate_core::presentation_fade::FadeMode::In, ROUND_FADE_IN_SECONDS);
            }
            next = Some(RoundWait::PostNis(POST_NIS_SECONDS));
        }
        match next {
            Some(wait) => state.round_wait = Some((wait, after)),
            None => {
                info!("SKATE_CONTEST {id} round {} set up", state.run.round());
                commands.splice(0..0, after);
            }
        }
    } else if state.held.is_empty() {
        state.carry += time.delta_secs() * TICKS_PER_SECOND;
        while state.carry >= 1.0 {
            state.carry -= 1.0;
            commands.extend(state.run.tick());
        }
    } else if courses_ready(state) || state.held_for >= COURSE_WAIT_SECONDS {
        if state.held_for >= COURSE_WAIT_SECONDS {
            warn!("SKATE_COURSE {id}: round {} courses not ready after {COURSE_WAIT_SECONDS} s, starting without them", state.run.round());
        }
        state.held_for = 0.0;
        let held = std::mem::take(&mut state.held);
        commands.splice(0..0, held);
        state.released = true;
    } else {
        state.held_for += time.delta_secs();
    }
    if state.run.state() == State::CleanupRound && !std::mem::replace(&mut state.fade_in_due, true) {
        if let Some(p) = presenter.as_deref() {
            p.start_fade(skate_core::presentation_fade::FadeMode::Out, ROUND_FADE_OUT_SECONDS);
        }
    }
    let playlist = state.contest.music_playlist.clone();
    let mut music = Vec::new();
    let mut finished = None;
    let mut queue: std::collections::VecDeque<Command> = commands.into();
    while let Some(c) = queue.pop_front() {
        match c {
            Command::MusicTrigger(code) => {
                // AudioRoundEndTimerID (RoundTime - 3 s) plays AudioRoundEnd before the AlmostOver music (@188-211).
                if code == 6
                    && let Some(line) = state.contest.rounds.get(state.run.round().saturating_sub(1)).and_then(|r| lead_line(r.speech.round_end, None)) {
                    info!("SKATE_CONTEST round end: announcer {:?}", line.event);
                    announce.write(line);
                }
                music.push((code, playlist.clone()));
            }
            Command::TeleportToStart { round } if !state.released && !courses_ready(state) => {
                // contest_shared waits for the round's hulls (RoundHullsLoaded, research b1160) before placing anyone.
                state.held.push(Command::TeleportToStart { round });
                state.held.extend(queue.drain(..));
            }
            Command::TeleportToStart { round } => {
                // setup_round @173-224: every competitor starts the round in bounds, in no spot volume.
                state.released = false;
                // A SoloRun's next attempt goes straight to its countdown (teleporttransitionfinished@1-10).
                if state.run.attempt() == 1 {
                    state.round_wait = Some((RoundWait::Load(LOAD_DELAY_SECONDS), Vec::new()));
                    if let Some(p) = presenter.as_deref().filter(|p| state.fade_in_due && !p.fading_out()) {
                        p.start_fade(skate_core::presentation_fade::FadeMode::Out, 0.0);
                    }
                }
                state.gates.iter_mut().for_each(|g| *g = Default::default());
                state.inside.iter_mut().for_each(|i| *i = (true, 0));
                state.in_path_end = false;
                if let Some(m) = state.contest.rounds.get(round.saturating_sub(1)).and_then(|r| r.start_matrix) {
                    let name = state.contest.rounds.get(round.saturating_sub(1)).and_then(|r| r.start.clone()).unwrap_or_default();
                    info!("SKATE_CONTEST {id} round {round} start {name} {:?}", &m[3][..3]);
                    let variant = state.contest.rounds.get(round.saturating_sub(1)).map_or(0, |r| r.variant);
                    let title = state.contest.title.as_ref().map(|t| format!("#{t}")).or_else(|| state.contest.title_id.clone()).unwrap_or_default();
                    leaderboard_setup(&mut hud, &state.names, variant, title);
                    if let Some(r) = state.contest.rounds.get(round.saturating_sub(1)) {
                        hud.leaderboard.variant = variant_line(r).into();
                    }
                    if let Some(names) = state.team_names.clone() {
                        let top = (0..state.names.len() as u32).filter(|&c| state.run.team_of(c as usize) == 0).collect();
                        hud.leaderboard.teams = Some(crate::hud_challenge::TeamBoard { names, ranks: [2, 2], scores: [0.0; 2], highlight: [false; 2], top });
                    }
                    if let (Some(ai), Some(pop)) = (state.ai.as_mut(), population.as_deref_mut()) {
                        let r = state.contest.rounds.get(round.saturating_sub(1));
                        let paths = r.map(|r| r.ai_paths.paths()).unwrap_or_default();
                        ai.place(&m, r.map_or(&[][..], |r| &r.start_slots[..]), &paths, pop);
                    }
                    // RepositionAI(id, StartLocation, id) puts the player (competitor 0) on slot 0 of the locator, like the
                    // race heats (b992); the locator itself can sit under the ground (street_dwtn_01 round 2: 1.3 m
                    // below the plaza, the player fell through). The locator when the round has no slots.
                    let player = state.contest.rounds.get(round.saturating_sub(1)).and_then(|r| r.start_slots.first().copied()).unwrap_or(m);
                    info!("SKATE_CONTEST {id} round {round} player slot 0 {:?}", &player[3][..3]);
                    if let Err(e) = skater.travel_ex(player, None, true) {
                        warn!("SKATE_CONTEST teleport {e}");
                    }
                    if let Some(a) = autopilot.as_mut() {
                        a.host_teleported = true;
                    }
                }
            }
            c @ (Command::StartCountdownHud { .. } | Command::TeamBanner { .. }) if state.round_wait.is_some() => {
                if let Some((_, after)) = state.round_wait.as_mut() {
                    after.push(c);
                    after.extend(queue.drain(..));
                }
            }
            Command::RoundStart { round, run, ticks } => {
                if let Some(r) = state.contest.rounds.get(round.saturating_sub(1)) {
                    crate::challenge_objectives::start_presentation(presenter.as_deref_mut(), &id, &format!("round_start_{round}"), &r.presentation.start);
                }
                state.ai_scored = false;
                state.points_this_round = false;
                state.new_leader_timer = None;
                state.out_of_bounds_timer = None;
                // run_round.stateenter @117-129: the warning at RoundTime - AudioRoundEndWarningTime.
                state.end_warning_timer = state.contest.rounds.get(round.saturating_sub(1))
                    .and_then(|r| r.speech.round_end_warning_time.map(|w| (r.round_time - w) as f32));
                state.go_shown = 0.0;
                hud.show(Component::Timer, true);
                if let Some(ai) = state.ai.as_mut() {
                    ai.go();
                }
                info!("SKATE_CONTEST {id} round {round} run {run} start {} s", ticks as f32 / TICKS_PER_SECOND);
            }
            Command::Scores { round, total } => {
                info!("SKATE_CONTEST {id} scores round={round:?} total={total:?}");
                state.leader = next_leader(&round, state.leader);
                leaderboard_scores(&mut hud, &round);
                // UpdateScore with teams: LeaderboardHUDSetTeamScore / SetTeamRank (setup_code @64-86, @337-415).
                if state.run.teams() {
                    let (scores, leader) = (state.run.team_round_scores(), state.run.team_leader());
                    if let Some(t) = hud.leaderboard.teams.as_mut() {
                        t.scores = scores;
                        t.ranks = [0, 1].map(|k| if leader == Some(k) { 1 } else { 2 });
                    }
                }
            }
            // countdown.stateenter: the round start speech @110-180 follows the HUD countdown @102, or on a team row's
            // round 1 the team banner @24 (its HUD countdown starts at the TeamIntroductionDelay's end).
            Command::StartCountdownHud { .. } if state.run.teams() && state.run.round() == 1 => {}
            Command::StartCountdownHud { .. } | Command::TeamBanner { .. } => {
                let n = state.run.round();
                if n > 1 {
                    let wins = state.run.team_totals()[state.run.team_of(0)];
                    let winner = round_winner(state.run.teams(), wins, n, state.leader);
                    state.round_winners.push(winner);
                }
                // HUD2.ShowTeamCentralMessage(CentralMessageHALIDTeamIndication, player team - 1, Normal, the player's
                // team name) (b1093 3, b1097).
                if matches!(c, Command::TeamBanner { .. })
                    && let (Some(text), Some(names)) = (state.contest.team_indication.clone(), state.team_names.as_ref()) {
                    let team = state.run.team_of(0);
                    info!("SKATE_CONTEST team banner {text} team {team} {:?}", names.get(team));
                    central.write(crate::hud_central::CentralMessage { args: names.get(team).cloned(), localize_args: true,
                        team: Some(team as i32), ..crate::hud_central::CentralMessage::new(text) });
                }
                let speech = state.contest.rounds.get(n.saturating_sub(1)).map(|r| r.speech.clone()).unwrap_or_default();
                for line in round_start_lines(&speech, n, &state.round_winners) {
                    info!("SKATE_CONTEST round {n} start: announcer {:?} words {:?}", line.event, line.words);
                    announce.write(line);
                }
            }
            // end_round: HUD off (setup_round shows the leaderboard again).
            Command::RoundStop => {
                state.end_warning_timer = None;
                state.out_of_bounds_timer = None;
                state.oob_static = None;
                state.oob_put_back = None;
                if let Some(o) = oob.as_mut() {
                    o.reset();
                }
                hud.show(Component::Timer, false);
                hud.show(Component::Leaderboard, false);
                if let Some(ai) = state.ai.as_mut() {
                    ai.stop();
                }
            }
            // timerexpired@481-500: RepositionAI(id, StartLocation, id, false, 0.0), the player on slot 0 as at the
            // round's setup, a rider on its own slot (ContestAi::reposition).
            Command::Reposition { competitor } => {
                let r = state.contest.rounds.get(state.run.round().saturating_sub(1));
                match r.and_then(|r| r.start_slots.first().copied().or(r.start_matrix)) {
                    Some(m) if competitor == 0 && state.oob_static.is_some() => {
                        info!("SKATE_CONTEST {id} player out of bounds too long: back to the start once the static is full");
                        state.oob_put_back = Some(m);
                    }
                    Some(m) if competitor == 0 => {
                        info!("SKATE_CONTEST {id} player back to the start (out of bounds too long or a bail) {:?}", &m[3][..3]);
                        if let Err(e) = skater.travel_ex(m, None, true) {
                            warn!("SKATE_CONTEST teleport {e}");
                        }
                        if let Some(a) = autopilot.as_mut() {
                            a.host_teleported = true;
                        }
                    }
                    Some(m) => {
                        let r = state.contest.rounds.get(state.run.round().saturating_sub(1));
                        let start = r.and_then(|r| r.start_matrix).unwrap_or(m);
                        let slots = r.map(|r| r.start_slots.clone()).unwrap_or_default();
                        let paths = r.map(|r| r.ai_paths.paths()).unwrap_or_default();
                        let done = match (state.ai.as_mut(), population.as_deref_mut()) {
                            (Some(ai), Some(pop)) => ai.reposition(competitor as u32, &start, &slots, &paths, pop),
                            _ => false,
                        };
                        info!("SKATE_CONTEST {id} competitor {competitor} back to its start slot: {done}");
                    }
                    None => info!("SKATE_CONTEST {id} competitor {competitor} back to the start: the round has no start"),
                }
            }
            // results_screen: the round results (Next) and the contest standings (Continue / Previous) in the end
            // dialog; without its movies the run continues at once.
            Command::RoundResults { round } => {
                info!("SKATE_CONTEST {id} round {round} results");
                if let Some(r) = state.contest.rounds.get(round.saturating_sub(1)) {
                    for line in results_lines(&r.speech, round, state.leader == 0) {
                        info!("SKATE_CONTEST round {round} results: announcer {:?} words {:?}", line.event, line.words);
                        announce.write(line);
                    }
                }
                match end_dialog.as_deref_mut().filter(|d| d.available) {
                    Some(d) => {
                        open_round_results(state, d, round);
                        state.dialog_open = true;
                        state.dialog_seconds = 0.0;
                    }
                    None => queue.extend(state.run.handle(Event::Continue)),
                }
            }
            // end_options: the final standings with Continue / Retry (Retry / Quit after a loss) in the end dialog.
            Command::EndOptions { won } => {
                info!("SKATE_CONTEST {id} end won={won}");
                if won && !state.contest.demo {
                    if let (Some(outro), Some(p)) = (state.contest.outro_nis.as_ref(), presenter.as_deref()) {
                        // Competitor ids in TotalStandings order (end_options.stateenter@659-733); the winner first.
                        let mut order: Vec<usize> = (0..state.run.totals().len()).collect();
                        let totals = state.run.totals().to_vec();
                        order.sort_by(|a, b| totals[*b].partial_cmp(&totals[*a]).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(b)));
                        if play_outro(p, outro, order.iter().map(|&c| c as i32).collect(), slot_looks(state)) {
                            info!("SKATE_CONTEST {id} outro {}", outro.scene);
                            if let Some(s) = scene_dialog.as_deref_mut().filter(|_| end_dialog.as_deref().is_some_and(|d| d.available)) {
                                s.host(&outro.scene);
                            }
                            state.outro = true;
                            continue;
                        }
                    }
                }
                match end_dialog.as_deref_mut().filter(|d| d.available) {
                    Some(d) => {
                        open_end_options(state, d, won);
                        state.dialog_open = true;
                        state.dialog_seconds = 0.0;
                    }
                    None => queue.extend(state.run.handle(Event::Continue)),
                }
            }
            Command::Complete(c) => finished = Some(c),
        }
    }
    if let (Some(ai), Some(index), Some(pop)) = (state.ai.as_mut(), index.as_deref(), population.as_deref()) {
        ai.step(pop.world.tick(), index, &mut clocks, &mut commands_ecs);
    }
    contest_hud(state, &mut hud, time.delta_secs());
    let totals = state.run.totals().to_vec();
    contests.music.extend(music);
    if finished.is_some() {
        if let (Some(ai), Some(pop)) = (contests.run.as_mut().and_then(|r| r.ai.as_mut()), population.as_deref_mut()) {
            ai.remove(pop);
        }
    }
    if let Some(c) = finished {
        info!("SKATE_CONTEST end {id} completion={c:?} totals={totals:?}");
        contests.result = Some(format!("contest={id} completion={c:?} totals={totals:?}"));
        // complete.stateenter: Challenge.CompleteChallenge(C, result) reaches the career like every family's (it was
        // never sent, so contests could not pay or advance the career).
        career.write(crate::career::ChallengeResult { challenge: id.clone(), completion: c, reactivate: false });
        contests.music.push((12, playlist));
        contests.run = None;
        for c in [Component::Countdown, Component::Timer, Component::Leaderboard] {
            hud.show(c, false);
        }
    }
}

const AUTOPILOT_DIALOG_SECONDS: f32 = 3.0;
/// contest_shared cleanup_round.stateenter@159-164 and setup_round.presentationeventgroupfinished@12-17.
const ROUND_FADE_OUT_SECONDS: f32 = 0.3;
const RESTART_FADE_OUT_SECONDS: f32 = 0.1;
const ROUND_FADE_IN_SECONDS: f32 = 1.0;
/// setup_round's LoadDelayTimerID and PostNISTimerID.
const LOAD_DELAY_SECONDS: f32 = 0.5;
const POST_NIS_SECONDS: f32 = 1.5;
const ASSET_WAIT_SECONDS: f32 = 0.5;

/// results_screen.stateenter@220-450 (single player, no elimination, no teams): block FinalResults = the standings by
/// total (title CONTEST_STANDINGS, Continue / Previous), block RoundResults = this round by round score (title
/// ROUND_RESULTS, Next; HighlightReel only with highlights, none recorded yet), shown first; layout by UseIntScore,
/// columns from the round row; OpenContinueRetryDialog(true).
fn open_round_results(state: &ContestState, d: &mut crate::end_dialog_host::EndDialogScreen, round: usize) {
    use skate_core::challenges::end_dialog::{CONTINUE, NEXT, NONE, PREVIOUS};
    use skate_core::challenges::results::{contest_results, ContestScore, MENU_FINAL_RESULTS, MENU_ROUND_RESULTS};
    let row = state.contest.rounds.get(round.saturating_sub(1));
    let int = uses_int_score(row.map_or(0, |r| r.variant));
    let columns = row.map(|r| r.result_columns.clone()).unwrap_or_default();
    let scores = |values: Vec<f32>| -> Vec<ContestScore> {
        values.into_iter().enumerate().map(|(i, score)| ContestScore { id: i as u32, name: state.names.get(i).cloned().unwrap_or_default(),
            local: i == 0, score }).collect()
    };
    let round_view = contest_results(&scores(state.run.round_scores().to_vec()), int, "ID_CHALLENGE_COMMON_ROUND_RESULTS", &columns, MENU_ROUND_RESULTS);
    let totals = state.run.totals().iter().map(|t| *t as f32).collect();
    let final_view = contest_results(&scores(totals), true, "ID_CHALLENGE_COMMON_CONTEST_STANDINGS", &columns, MENU_FINAL_RESULTS);
    d.dialog.passed = true;
    d.dialog.killed = false;
    d.dialog.slots = [NEXT, NONE, NONE, NONE];
    d.other = Some(([CONTINUE, PREVIOUS, NONE, NONE], final_view));
    d.results = Some(round_view);
    d.team_results = team_round_results(state, int);
    d.title = state.contest.title.as_ref().map(|t| format!("#{t}")).or_else(|| state.contest.title_id.clone());
    d.open = true;
    d.choice = None;
    // The dialog can still be open from the last pick (same movie, no reopen this frame): refill it (SetState 6).
    d.refill = true;
}

/// results_screen with teams (contest_shared @283-349 FinalResults, @455-776 RoundResults; research b1093 2.2, b1097
/// section 3): the team rows (rank by rounds won, ties both 2; round score; rounds won), then each team's round table
/// (TeamChallengeInt / Float by UseIntScore), the round tables active last.
fn team_round_results(state: &ContestState, int: bool) -> Option<skate_core::challenges::results::TeamResultsView> {
    use skate_core::challenges::results::{TeamHeader, TeamResultsView, TeamRow, LAYOUT_TEAM_FLOAT, LAYOUT_TEAM_INT};
    let names = state.team_names.as_ref().filter(|_| state.run.teams())?;
    let [won1, won2] = state.run.team_totals();
    let places = match won1.cmp(&won2) {
        std::cmp::Ordering::Greater => [1, 2],
        std::cmp::Ordering::Less => [2, 1],
        std::cmp::Ordering::Equal => [2, 2],
    };
    let round = state.run.team_round_scores();
    let teams = [0, 1].map(|t| TeamHeader { name: names[t].clone(), place: places[t], score: round[t] as i32,
        rounds_won: [won1, won2][t] as i32 });
    let tables = [0, 1].map(|t| state.run.round_scores().iter().enumerate().filter(|(i, _)| state.run.team_of(*i) == t)
        .map(|(i, s)| TeamRow { name: state.names.get(i).cloned().unwrap_or_default(), score: if int { *s as i32 } else { 0 },
            value: if int { 0.0 } else { *s }, local: i == 0, time: None })
        .collect());
    Some(TeamResultsView { title: "ID_CHALLENGE_COMMON_ROUND_RESULTS".into(), final_results: false, local_team: state.run.team_of(0),
        layout: if int { LAYOUT_TEAM_INT } else { LAYOUT_TEAM_FLOAT }, teams, tables, logos: state.team_logos.clone() })
}

/// end_options.stateenter with teams (contest_shared @210-398, doc 42 "Team results screen"): the team rows carry
/// place by rounds won and the rounds won as their score (3-arg SetPlayerData), the member tables (layout Name) list
/// each team in TeamStandings order (the last round's scores) with every score 0.
fn team_final_results(state: &ContestState) -> Option<skate_core::challenges::results::TeamResultsView> {
    use skate_core::challenges::results::{TeamHeader, TeamResultsView, TeamRow, LAYOUT_NAME};
    let names = state.team_names.as_ref().filter(|_| state.run.teams())?;
    let won = state.run.team_totals();
    let places = match won[0].cmp(&won[1]) {
        std::cmp::Ordering::Greater => [1, 2],
        std::cmp::Ordering::Less => [2, 1],
        std::cmp::Ordering::Equal => [2, 2],
    };
    let teams = [0, 1].map(|t| TeamHeader { name: names[t].clone(), place: places[t], score: won[t] as i32, rounds_won: 0 });
    let scores = state.run.round_scores();
    let tables = [0, 1].map(|t| {
        let mut members: Vec<usize> = (0..scores.len()).filter(|i| state.run.team_of(*i) == t).collect();
        members.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
        members.into_iter().map(|i| TeamRow { name: state.names.get(i).cloned().unwrap_or_default(), score: 0, value: 0.0,
            local: i == 0, time: None }).collect()
    });
    Some(TeamResultsView { title: "ID_CHALLENGE_COMMON_CONTEST_STANDINGS".into(), final_results: true,
        local_team: state.run.team_of(0), layout: LAYOUT_NAME, teams, tables, logos: state.team_logos.clone() })
}

/// end_options.stateenter (single player, no elimination, no teams; contest_shared @0-80, 192-212, 399-440, 659-757,
/// read 2026-11-11): block FinalResults, slots Continue_Retry / Retry_Quit / ChangeDifficulty after a loss, title
/// CONTEST_STANDINGS, rows by total (BestTrickNonElimInt), the last round's columns, no rows for a demo;
/// OpenContinueRetryDialog(won). A win plays the row's OutroNIS first (`Command::EndOptions`).
fn open_end_options(state: &ContestState, d: &mut crate::end_dialog_host::EndDialogScreen, won: bool) {
    use skate_core::challenges::end_dialog::{CHANGE_DIFFICULTY, CONTINUE_RETRY, NONE, RETRY_QUIT};
    use skate_core::challenges::results::{contest_results, ContestScore, MENU_FINAL_RESULTS};
    let columns = state.contest.rounds.last().map(|r| r.result_columns.clone()).unwrap_or_default();
    let scores: Vec<ContestScore> = if state.contest.demo { Vec::new() } else {
        state.run.totals().iter().enumerate().map(|(i, t)| ContestScore { id: i as u32,
            name: state.names.get(i).cloned().unwrap_or_default(), local: i == 0, score: *t as f32 }).collect()
    };
    d.dialog.passed = won;
    d.dialog.killed = false;
    d.dialog.slots = [CONTINUE_RETRY, RETRY_QUIT, if won { NONE } else { CHANGE_DIFFICULTY }, NONE];
    d.other = None;
    d.results = Some(contest_results(&scores, true, "ID_CHALLENGE_COMMON_CONTEST_STANDINGS", &columns, MENU_FINAL_RESULTS));
    d.team_results = team_final_results(state);
    d.title = state.contest.title.as_ref().map(|t| format!("#{t}")).or_else(|| state.contest.title_id.clone());
    d.open = true;
    d.choice = None;
    // The dialog can still be open from the last pick (same movie, no reopen this frame): refill it (SetState 6).
    d.refill = true;
}

/// Per competitor slot the look its rider wears (None for the player).
fn slot_looks(state: &ContestState) -> Vec<Option<String>> {
    (0..state.run.totals().len()).map(|c| state.ai.as_ref()
        .and_then(|ai| ai.riders.iter().find(|r| r.id as usize == c && c > 0)).map(|r| r.look.clone())).collect()
}

/// nis_with_characters.stateenter (b1080 section 1): a team contest plays its IntroNIS with team 1 in slots 1..3 and
/// team 2 after them; a Goofy vs Regular row with a regular stance player puts team 2 first.
fn play_intro(state: &ContestState, presenter: &crate::presentation_run::Presenter, regular: bool) -> bool {
    let Some(intro) = state.contest.intro_nis.as_ref().filter(|_| state.contest.teams.enabled && !state.contest.demo) else { return false };
    let teams: Vec<usize> = (0..state.run.totals().len()).map(|c| state.run.team_of(c)).collect();
    let first = usize::from(state.contest.teams.gvr && regular);
    play_outro(presenter, intro, skate_core::challenges::teams::intro_cast(&teams, first), slot_looks(state))
}

/// A dropped challenge ends its running intro.
pub(crate) fn stop_intro(playing: bool, presenter: Option<&crate::presentation_run::Presenter>) {
    if let Some(mut h) = presenter.filter(|_| playing).and_then(|p| p.nis.lock().ok()) {
        h.request = None;
        h.stop = true;
    }
}

/// EnterNISUsingDefinition (828490C8, b1078): the definition's scene, placed at its position and facing when located
/// (flags 0x100); false without a scene (retail then posts the end at once).
pub(crate) fn play_outro(presenter: &crate::presentation_run::Presenter, outro: &crate::challenge_objectives::SceneJson, cast: Vec<i32>,
    slot_looks: Vec<Option<String>>) -> bool {
    if outro.scene.is_empty() {
        return false;
    }
    let Ok(mut h) = presenter.nis.lock() else { return false };
    h.request = Some(outro.scene.clone());
    h.placement = outro.located.then_some((outro.position, outro.direction));
    h.cast = cast;
    h.slot_looks = slot_looks;
    h.stop = false;
    h.finished = false;
    true
}

/// setup_round's LeaderboardHUDReset + Init (layout by UseIntScore) with every round score 0 and rank 1.
/// setup_round.stateenter @353-372, 1005-1034 (single player): a SoloRun / SoloRunCycle round shows
/// ID_CONTEST_ROUND_VARIANT_SOLORUN; else LeaderboardHUDSetVariantType (828519E8) takes the eContestType row of the
/// JAM table (83025D78) for cumulative rounds, else of 83025D30. ID_COMMON_UNKNOWN rows hide the line.
fn variant_line(r: &ContestRound) -> &'static str {
    const PLAIN: [&str; 18] = ["ID_CONTEST_VARIANT_SEQUENCE", "ID_CONTEST_VARIANT_SEQUENCE_GRAB", "ID_CONTEST_VARIANT_SEQUENCE_GRIND",
        "ID_CONTEST_VARIANT_SEQUENCE_FLIP", "ID_CONTEST_VARIANT_SEQUENCE_FOOTPLANT", "ID_CONTEST_VARIANT_SEQUENCE_HANDPLANT",
        "ID_CONTEST_VARIANT_SEQUENCE_HIPPYJUMP", "ID_CONTEST_VARIANT_GRIND_LENGTH", "ID_CONTEST_VARIANT_SPEED",
        "ID_CONTEST_VARIANT_AIR_DISTANCE", "ID_CONTEST_VARIANT_AIR_GRAB_TIME", "ID_CONTEST_VARIANT_AIR_HEIGHT",
        "ID_CONTEST_VARIANT_AIR_SPIN", "ID_CONTEST_VARIANT_AIR_TIME", "ID_CONTEST_VARIANT_AIR_LINE", "ID_CONTEST_VARIANT_AIR_ONLY",
        "ID_CONTEST_VARIANT_GRIND_ONLY", LEADERBOARD_NO_VARIANT];
    const JAM: [&str; 18] = ["ID_CONTEST_VARIANT_SEQUENCE_JAM", "ID_CONTEST_VARIANT_SEQUENCE_GRAB_JAM",
        "ID_CONTEST_VARIANT_SEQUENCE_GRIND_JAM", "ID_CONTEST_VARIANT_SEQUENCE_FLIP_JAM", "ID_CONTEST_VARIANT_SEQUENCE_FOOTPLANT_JAM",
        "ID_CONTEST_VARIANT_SEQUENCE_HANDPLANT_JAM", "ID_CONTEST_VARIANT_SEQUENCE_HIPPYJUMP_JAM", "ID_CONTEST_VARIANT_GRIND_LENGTH_JAM",
        "ID_CONTEST_VARIANT_SPEED_JAM", "ID_CONTEST_VARIANT_AIR_DISTANCE_JAM", "ID_CONTEST_VARIANT_AIR_GRAB_TIME_JAM",
        "ID_CONTEST_VARIANT_AIR_HEIGHT_JAM", "ID_CONTEST_VARIANT_AIR_SPIN_JAM", "ID_CONTEST_VARIANT_AIR_TIME_JAM", LEADERBOARD_NO_VARIANT,
        "ID_CONTEST_VARIANT_AIR_ONLY_JAM", "ID_CONTEST_VARIANT_GRIND_ONLY_JAM", LEADERBOARD_NO_VARIANT];
    if matches!(r.run_type, 1 | 2) {
        return "ID_CONTEST_ROUND_VARIANT_SOLORUN";
    }
    let table = if r.cumulative { &JAM } else { &PLAIN };
    usize::try_from(r.variant).ok().and_then(|i| table.get(i).copied()).unwrap_or(LEADERBOARD_NO_VARIANT)
}

fn leaderboard_setup(hud: &mut ChallengeHudState, names: &[String], variant: i32, title: String) {
    let int = uses_int_score(variant);
    let rows = names.iter().enumerate().map(|(i, n)| LeaderboardRow { id: i as u32, rank: 1, score: 0.0,
        score_text: score_text(int, 0.0), name: n.clone(), highlight: i == 0 }).collect();
    hud.leaderboard = LeaderboardHud { layout: if int { LEADERBOARD_RANK_NAME_SCORE } else { LEADERBOARD_RANK_NAME_FLOATSCORE },
        title, variant: LEADERBOARD_NO_VARIANT.into(), rows, teams: None };
    hud.show(Component::Leaderboard, true);
}

/// A row's score text as the data block 8265DFD8 writes it: an int score grouped (Text_FormatIntGrouped 8290E178,
/// `1,234`), a float score as `%.1f` of the score clamped at 0 (8265DF38), which the HUD puts into the distance text.
fn score_text(int: bool, score: f32) -> String {
    if int {
        crate::fe_language::NumberFormat::current().int(score as i64)
    } else {
        format!("{:.1}", score.max(0.0))
    }
}

/// LeaderboardHUDSetRank / SetInt / SetFloat after a score change.
fn leaderboard_scores(hud: &mut ChallengeHudState, round: &[f32]) {
    let int = hud.leaderboard.layout == LEADERBOARD_RANK_NAME_SCORE;
    let ranks = round_ranks(round);
    let mut rows = hud.leaderboard.rows.clone();
    for row in &mut rows {
        let i = row.id as usize;
        let (Some(score), Some(rank)) = (round.get(i), ranks.get(i)) else { continue };
        row.rank = *rank;
        row.score = *score;
        row.score_text = score_text(int, *score);
    }
    if rows != hud.leaderboard.rows {
        hud.leaderboard.rows = rows;
    }
}

/// The 3-2-1-GO (the countdown state's 3 s HUD countdown, GO for a second into the round) and the round timer.
fn contest_hud(state: &mut ContestState, hud: &mut ChallengeHudState, dt: f32) {
    let seconds = match state.run.countdown_hud_ticks().filter(|_| state.round_wait.is_none()) {
        Some(t) => Some((t.max(0) + TICKS_PER_SECOND as i32 - 1) / TICKS_PER_SECOND as i32),
        None if state.run.state() == State::RunRound && state.go_shown < skate_core::challenges::race_run::GO_DISPLAY_TIME && hud.is_shown(Component::Countdown) => {
            state.go_shown += dt;
            Some(0)
        }
        None => None,
    };
    match seconds {
        Some(s) => {
            if hud.countdown != s {
                hud.countdown = s;
            }
            if !hud.is_shown(Component::Countdown) {
                hud.show(Component::Countdown, true);
            }
        }
        None if hud.is_shown(Component::Countdown) => hud.show(Component::Countdown, false),
        None => {}
    }
    if hud.is_shown(Component::Timer) {
        let (text, flag) = skate_core::challenges::timers::hud_text(state.run.round_ticks().unwrap_or(0));
        if hud.timer_text != text || hud.timer_flag != flag {
            hud.timer_text = text;
            hud.timer_flag = flag;
        }
    }
}

/// One banked line: (competitor, raw points, tricks by category, flipped).
type Line = (usize, f32, [u16; crate::scoring_runtime::SEQUENCE_CATEGORIES], bool);

/// The frame's banked lines: the player's (competitor 0) and each riding rider's own cMsgSequenceComplete (82DF18B0 ->
/// 82DF0878 for every skater, b1009 0); a line that ended in a bail is not listed (UpdateScore gets nothing).
fn frame_lines(player: &[crate::scoring_runtime::BankedSequence], npc: &[crate::living_world::npc_skaters::NpcSkaterEvent],
    rider: impl Fn(skate_core::living_world::LivingWorldId) -> Option<usize>) -> Vec<Line> {
    let mut lines: Vec<Line> = player.iter().filter(|s| !s.wiped_out).map(|s| (0, s.score as f32, s.tricks, s.flipped)).collect();
    for e in npc {
        if let crate::living_world::npc_skaters::NpcSkaterEvent::SequenceComplete { id, score, wiped_out: false, tricks, flipped, .. } = e
            && let Some(c) = rider(*id)
        {
            lines.push((c, *score as f32, *tricks, *flipped));
        }
    }
    lines
}

/// The frame's completed grinds and airs as (competitor, measure): the player's (competitor 0, not while wiping out)
/// and each riding rider's own (its scoring runtime's GrindCompleted / completed-air record).
fn frame_moves(player_ok: bool, grinds: &[f32], airs: &[skate_core::challenges::contest_run::CompletedAir],
    npc: &[crate::living_world::npc_skaters::NpcSkaterEvent], rider: impl Fn(skate_core::living_world::LivingWorldId) -> Option<usize>)
    -> (Vec<(usize, f32)>, Vec<(usize, skate_core::challenges::contest_run::CompletedAir)>) {
    use crate::living_world::npc_skaters::NpcSkaterEvent;
    let mut g: Vec<(usize, f32)> = if player_ok { grinds.iter().map(|l| (0, *l)).collect() } else { Vec::new() };
    let mut a: Vec<_> = if player_ok { airs.iter().map(|x| (0, *x)).collect() } else { Vec::new() };
    for e in npc {
        match e {
            NpcSkaterEvent::GrindCompleted { id, length } => g.extend(rider(*id).map(|c| (c, *length))),
            NpcSkaterEvent::AirCompleted { id, air } => a.extend(rider(*id).map(|c| (c, *air))),
            _ => {}
        }
    }
    (g, a)
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<Contests>()
        .init_resource::<AiScoreStandIn>()
        .add_systems(PreUpdate, arm.after(crate::map_transition::MapTransitionSet).run_if(crate::challenges::opted_in))
        .add_systems(Update, update.after(crate::challenges::CareerResultSet).run_if(crate::challenges::opted_in))
        .add_systems(Update, sync_announcer.after(update))
        .init_resource::<crate::manual_connector::ManualConnector>()
        .add_systems(Update, crate::manual_connector::sync.after(crate::challenges::CareerResultSet).before(score_gate))
        .add_systems(Update, score_gate.after(update));
}

/// Manuals connect tricks into one line (ChallengeManager.SetManualsAreConnectors, score input bit 30): always in free
/// skate, never in a race, in a contest only while a spot volume holds that competitor, in the other kinds as their row
/// says (manual_connector.rs). Doc 42 "Manuals as connectors".
fn score_gate(
    contests: Res<Contests>,
    races: Option<Res<crate::race_host::Races>>,
    connector: Res<crate::manual_connector::ManualConnector>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    index: Option<Res<crate::living_world::npc_skaters::NpcSkaterIndex>>,
    mut sims: Query<&mut crate::living_world::npc_sim::NpcSim>,
    living: Option<Res<crate::living_world::LivingWorldSettings>>,
) {
    let running = contests.run.is_some() || races.as_ref().is_some_and(|r| r.run.is_some());
    let off = !running && living.is_some_and(|l| !l.user_opt_ins.challenges);
    let connects = |s: &ContestState, c: usize| s.gates.get(c).is_some_and(|g| g.in_spot_volumes > 0);
    let gate = off || match &contests.run {
        Some(s) => connects(s, 0),
        None => races.is_none_or(|r| r.run.is_none()) && connector.connects_at(crate::trigger_volumes::player_points(&skater)[2]),
    };
    if skater.scoring.score_gate != gate {
        skater.scoring.score_gate = gate;
    }
    let (Some(s), Some(index)) = (&contests.run, index) else { return };
    for r in s.ai.iter().flat_map(|ai| &ai.riders) {
        if let Some(mut sim) = r.npc.and_then(|id| index.0.get(&id)).and_then(|e| sims.get_mut(*e).ok()) {
            sim.set_manuals_connect(connects(s, r.id as usize));
        }
    }
}

/// UpdateScore's demo branch (setup_code fn1 @776-808): the player's round score at DemoTargetScore forces the demo's
/// objective complete, once until setup_round resets it. True on the completing frame.
fn demo_objective(done: &mut bool, running: bool, score: f32, target: Option<i32>) -> bool {
    if !running {
        *done = false;
        return false;
    }
    let completes = !*done && target.is_some_and(|t| score >= t as f32);
    *done |= completes;
    completes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team_logos_take_the_career_logo_the_brand_or_the_defaults() {
        let row = TeamsRow { logos: vec!["current_singleplayer".into(), "logo_object_team_brand_logo_cliche_mat".into()], ..Default::default() };
        assert_eq!(team_logo_assets(&row, Some("logo_flip"), true), ["logo_object_team_logo_flip_mat".to_owned(), "logo_object_team_brand_logo_cliche_mat".to_owned()]);
        assert_eq!(team_logo_assets(&row, None, false)[0], "", "no career logo, no picture");
        assert_eq!(team_logo_assets(&TeamsRow::default(), None, true), DEFAULT_TEAM_LOGOS.map(str::to_owned));
        let gvr = TeamsRow { gvr: true, logos: vec!["goofy".into(), "regular".into()], ..Default::default() };
        assert_eq!(team_logo_assets(&gvr, None, true), ["goofy".to_owned(), "regular".to_owned()]);
        assert_eq!(team_logo_assets(&gvr, None, false), ["regular".to_owned(), "goofy".to_owned()], "a regular player's team takes regular");
    }

    #[test]
    fn passing_into_first_place_or_the_rounds_first_points_take_the_lead() {
        assert!(took_the_lead(&[0.0, 0.0], &[50.0, 0.0], 0, true), "the round's first points");
        assert!(took_the_lead(&[100.0, 300.0], &[400.0, 300.0], 0, false), "passed the leader");
        assert!(!took_the_lead(&[100.0, 300.0], &[300.0, 300.0], 0, false), "a tie does not pass");
        assert!(!took_the_lead(&[500.0, 300.0], &[600.0, 300.0], 0, false), "already leading");
        assert!(!took_the_lead(&[100.0, 300.0, 50.0], &[200.0, 300.0, 50.0], 0, false), "second is not the lead");
    }

    #[test]
    fn round_start_carries_the_round_bit_and_history_needs_every_round_won() {
        let info = |line| Some(SpeechInfo { character: 36, line });
        let speech = RoundSpeech { round_start: info(403), round_start_history: info(481), ..Default::default() };
        let first = round_start_lines(&speech, 1, &[]);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].words[7], 1);
        let third = round_start_lines(&speech, 3, &[Some(0), Some(0)]);
        assert_eq!(third.len(), 2);
        assert_eq!(third[0].words[7], 4);
        assert_eq!(round_start_lines(&speech, 3, &[Some(0), Some(2)]).len(), 1);
        assert_eq!(round_start_lines(&speech, 2, &[None]).len(), 1);
        assert!(round_start_lines(&RoundSpeech::default(), 1, &[]).is_empty());
        assert_eq!(round_winner(true, 1, 2, 3), Some(0));
        assert_eq!(round_winner(true, 0, 2, 0), None);
        assert_eq!(round_winner(false, 0, 2, 3), Some(3));
        assert_eq!(next_leader(&[0.0, 0.0, 0.0], 2), 2);
        assert_eq!(next_leader(&[5.0, 5.0, 3.0], 1), 1);
        assert_eq!(next_leader(&[6.0, 5.0, 3.0], 1), 0);
        assert_eq!(next_leader(&[0.0, 900.0, 1200.0, 700.0], 0), 2);
    }

    #[test]
    fn results_say_the_round_line_then_win_or_lose() {
        let info = |line| Some(SpeechInfo { character: 36, line });
        let speech = RoundSpeech { results: info(425), results_win: info(426), results_lose: info(427), ..Default::default() };
        let name = |l: &crate::world_audio::AnnouncerSpeechEvent| match &l.event {
            crate::world_audio::AnnouncerLine::Name(n) => n.clone(),
            other => panic!("{other:?}"),
        };
        let won = results_lines(&speech, 2, true);
        assert_eq!(won.iter().map(name).collect::<Vec<_>>(), ["425", "426"]);
        assert_eq!(won[0].words[7], 2);
        assert_eq!(results_lines(&speech, 1, false).iter().map(name).collect::<Vec<_>>(), ["425", "427"]);
        let only_win = RoundSpeech { results_win: info(426), ..Default::default() };
        assert!(results_lines(&only_win, 1, false).is_empty());
    }

    #[test]
    fn lead_lines_follow_update_score_and_the_new_leader_timer() {
        let info = |line| Some(SpeechInfo { character: 35, line });
        let speech = RoundSpeech { new_leader: info(411), lead_late: info(413), lead_early: info(0), new_leader_points: 300,
            new_leader_time: 2, lead_late_time: 20, lead_early_time: 1, ..Default::default() };
        let names = |(lines, timer): (Vec<crate::world_audio::AnnouncerSpeechEvent>, bool)| {
            (lines.into_iter().map(|l| match l.event { crate::world_audio::AnnouncerLine::Name(n) => (n, l.pro), other => panic!("{other:?}") }).collect::<Vec<_>>(), timer)
        };
        // Other rounds: the timer starts; the player's late lead adds 413; the lead early line (id 0) says nothing.
        assert_eq!(names(lead_lines(&speech, false, false, 30.0, 40.0, 2, Some(24))), (vec![], true));
        assert_eq!(names(lead_lines(&speech, false, false, 50.0, 10.0, 0, Some(0))), (vec![("413".into(), Some(0))], true));
        assert_eq!(names(lead_lines(&speech, false, false, 0.5, 59.5, 1, Some(24))), (vec![], false));
        // Solo runs: 411 about the leader at once, then the player's 413.
        assert_eq!(names(lead_lines(&speech, false, true, 50.0, 10.0, 0, Some(0))), (vec![("411".into(), Some(0)), ("413".into(), Some(0))], false));
        assert_eq!(names(lead_lines(&speech, false, true, 50.0, 10.0, 3, Some(7))), (vec![("411".into(), Some(7))], false));
        // Teams: 411 without a skater.
        assert_eq!(names(lead_lines(&speech, true, false, 50.0, 10.0, 0, Some(0))), (vec![("411".into(), None)], false));
        // The timer: rank 1 by at least the points over rank 2.
        assert_eq!(new_leader_on_expiry(&[100.0, 500.0, 150.0], 300), Some(1));
        assert_eq!(new_leader_on_expiry(&[100.0, 500.0, 250.0], 300), None);
        assert_eq!(new_leader_on_expiry(&[400.0], 300), Some(0));
    }

    #[test]
    fn the_new_lead_message_names_the_rider_or_tells_the_player() {
        let texts = LeadMessages { you: Some("ID_YOU_LEAD".into()), other: Some("ID_NEW_LEAD".into()) };
        let you = new_lead_message(&texts, 0, Some(&"#me".to_owned())).unwrap();
        assert_eq!((you.text.as_str(), you.modified, you.args), ("ID_YOU_LEAD", true, None));
        let rider = new_lead_message(&texts, 2, Some(&"ID_SKATER_NAME_ROB".to_owned())).unwrap();
        assert_eq!((rider.text.as_str(), rider.style, rider.args.as_deref(), rider.localize_args), ("ID_NEW_LEAD", 0, Some("ID_SKATER_NAME_ROB"), true));
        let literal = new_lead_message(&texts, 1, Some(&"#Rob Dyrdek".to_owned())).unwrap();
        assert_eq!((literal.args.as_deref(), literal.localize_args), (Some("Rob Dyrdek"), false));
        assert!(new_lead_message(&LeadMessages::default(), 1, None).is_none(), "no text on the row: no message");
    }

    #[test]
    fn the_wrong_type_line_carries_the_variants_modifier_bit_in_word_17() {
        use skate_core::challenges::contest_run::{variant, wrong_type_modifier};
        let words = type_wrong_words(wrong_type_modifier(variant::SEQUENCE_GRIND));
        assert_eq!((words.len(), words[0], words[17]), (18, 0, 1 << 3), "modifier 4: bit 3; word 0 = the contest's announcer");
        assert_eq!(type_wrong_words(1)[17], 1);
        assert_eq!(type_wrong_words(0)[17], 0);
    }

    #[test]
    fn a_row_score_is_a_grouped_int_or_one_decimal_for_the_distance_text() {
        assert_eq!(score_text(true, 12345.0), "12,345");
        assert_eq!(score_text(true, 0.0), "0");
        assert_eq!(score_text(false, 12.34), "12.3");
        assert_eq!(score_text(false, -2.0), "0.0");
    }

    #[test]
    fn a_riders_banked_line_scores_for_its_competitor_and_a_bailed_line_scores_nothing() {
        use skate_core::living_world::{Kind, LivingWorldId};
        let rider = LivingWorldId { kind: Kind::Skater, serial: 7 };
        let stranger = LivingWorldId { kind: Kind::Skater, serial: 9 };
        let done = |id, score, wiped_out| crate::living_world::npc_skaters::NpcSkaterEvent::SequenceComplete { id, score, wiped_out, tricks: [0; 14], flipped: false, first: None };
        let player = [crate::scoring_runtime::BankedSequence { score: 500, wiped_out: false, tricks: [0; 14], flipped: false, first: None },
            crate::scoring_runtime::BankedSequence { score: 900, wiped_out: true, tricks: [0; 14], flipped: false, first: None }];
        let npc = [done(rider, 1200, false), done(rider, 3000, true), done(stranger, 800, false)];
        let lines = frame_lines(&player, &npc, |id| (id == rider).then_some(2));
        let scored: Vec<(usize, f32)> = lines.iter().map(|l| (l.0, l.1)).collect();
        assert_eq!(scored, [(0, 500.0), (2, 1200.0)], "bailed lines and skaters that ride for no competitor drop");
    }

    #[test]
    fn riders_airs_and_grinds_score_for_their_competitor_and_the_players_wait_out_a_bail() {
        use crate::living_world::npc_skaters::NpcSkaterEvent;
        use skate_core::challenges::contest_run::CompletedAir;
        use skate_core::living_world::{Kind, LivingWorldId};
        let rider = LivingWorldId { kind: Kind::Skater, serial: 7 };
        let stranger = LivingWorldId { kind: Kind::Skater, serial: 9 };
        let air = |height| CompletedAir { height, ..Default::default() };
        let npc = [NpcSkaterEvent::GrindCompleted { id: rider, length: 6.0 }, NpcSkaterEvent::AirCompleted { id: rider, air: air(2.0) },
            NpcSkaterEvent::GrindCompleted { id: stranger, length: 9.0 }, NpcSkaterEvent::AirCompleted { id: stranger, air: air(5.0) }];
        let (grinds, airs) = frame_moves(true, &[4.0], &[air(1.5)], &npc, |id| (id == rider).then_some(3));
        assert_eq!(grinds, [(0, 4.0), (3, 6.0)]);
        assert_eq!(airs.iter().map(|(c, a)| (*c, a.height)).collect::<Vec<_>>(), [(0, 1.5), (3, 2.0)]);
        let (grinds, airs) = frame_moves(false, &[4.0], &[air(1.5)], &npc, |id| (id == rider).then_some(3));
        assert_eq!((grinds, airs.len()), (vec![(3, 6.0)], 1), "the player's wait while wiping out, the rider's still count");
    }

    #[test]
    fn int_score_variants_and_tied_places_follow_setup_round() {
        assert!([0, 3, 6, 12, 14, 15, 16].iter().all(|v| uses_int_score(*v)));
        assert!([7, 8, 9, 10, 11, 13].iter().all(|v| !uses_int_score(*v)));
        assert_eq!(round_ranks(&[500.0, 900.0, 500.0, 0.0]), [2, 1, 2, 4]);
    }

    #[test]
    fn a_win_outro_requests_its_scene_at_the_located_place() {
        use crate::challenge_objectives::SceneJson;
        let presenter = crate::presentation_run::Presenter::default();
        let row = |scene: &str, located| SceneJson { scene: scene.into(), located, position: [1.0, 2.0, 3.0], direction: [0.0, 0.0, 1.0] };
        assert!(!play_outro(&presenter, &row("", true), Vec::new(), Vec::new()), "no scene: the end follows at once");
        presenter.nis.lock().unwrap().finished = true;
        assert!(play_outro(&presenter, &row("Sk3_Win_Med_3_Stoked", true), vec![0, 2, 1], vec![None, Some("rob_dyrdek".into()), Some("danny_way".into())]));
        let h = presenter.nis.lock().unwrap();
        assert_eq!(h.request.as_deref(), Some("Sk3_Win_Med_3_Stoked"));
        assert_eq!(h.placement, Some(([1.0, 2.0, 3.0], [0.0, 0.0, 1.0])));
        assert_eq!(h.cast, vec![0, 2, 1]);
        assert_eq!(h.slot_looks[2].as_deref(), Some("danny_way"));
        assert!(!h.finished);
        drop(h);
        assert!(play_outro(&presenter, &row("Win_med_4", false), vec![0], vec![None]));
        assert_eq!(presenter.nis.lock().unwrap().placement, None, "unlocated: the record's own origin");
        stop_intro(false, Some(&presenter));
        assert!(!presenter.nis.lock().unwrap().stop, "no intro running: the scene stays");
        stop_intro(true, Some(&presenter));
        let h = presenter.nis.lock().unwrap();
        assert!(h.stop && h.request.is_none(), "a dropped challenge ends its intro");
    }

    #[test]
    fn the_variant_line_follows_the_round() {
        let row = |run_type, variant, cumulative| ContestRound { run_type, variant, cumulative, ..Default::default() };
        assert_eq!(variant_line(&row(0, 0, false)), "ID_CONTEST_VARIANT_SEQUENCE");
        assert_eq!(variant_line(&row(0, 7, true)), "ID_CONTEST_VARIANT_GRIND_LENGTH_JAM");
        assert_eq!(variant_line(&row(0, 14, true)), LEADERBOARD_NO_VARIANT, "no air line jam");
        assert_eq!(variant_line(&row(1, 3, true)), "ID_CONTEST_ROUND_VARIANT_SOLORUN");
        assert_eq!(variant_line(&row(0, 40, false)), LEADERBOARD_NO_VARIANT);
    }

    #[test]
    fn rows_become_params_with_solo_runs_and_timed_runs() {
        let row = |run_type, solo_runs| ContestRound { presentation: Default::default(), run_type, variant: 0, round_time: 90, ai_adjustment: 0.75, cumulative: true, cumulative_min: 0,
            solo_runs, solo_ai_min: 3500, solo_ai_max: 2000, demo_target: None, demo_sponsors: false, start: None, start_matrix: None, start_slots: Vec::new(), result_columns: Vec::new(), speech: Default::default(), hulls: Vec::new(), ai_paths: Default::default(), boundary_volume: None, more_boundaries: Vec::new(), spot_volume_shapes: Vec::new(), path_end_volume: None, restart_volumes: Vec::new(), restart_on_wipeout: false };
        let c = Contest { id: "street_univ_01".into(), map: None, sign_up_events: Default::default(), sign_up_seen: None, demo: false, competitors: vec![crate::race_host::CompetitorRow { character: "a".into(), kind: 0, pool: Vec::new() }; 3],
            music_playlist: None, title: None, title_id: None, sign_up: Default::default(), rounds: vec![row(1, 1), row(3, 1), row(4, 1)], outro_nis: None, intro_nis: None, intro: Default::default(),
            teams: Default::default(), announcer: Some(36), announcer_line: None, lead_messages: Default::default(), return_to_area: None, team_indication: None, team_intro_delay: None };
        let p = params(&c, 7, c.competitors.len());
        assert_eq!((p.ai, p.teams), (3, false));
        let mut t = c.clone();
        t.teams.enabled = true;
        let mates = ["teammate_01".to_string(), "teammate_02".into(), "teammate_03".into()];
        let rows = rider_rows(&t, &mates, true);
        assert_eq!(rows, ["teammate_01", "teammate_02", "a", "a", "a"], "the player's team (player + 2 teammates), then the listed three");
        let p = params(&t, 7, rows.len());
        assert_eq!((p.ai, p.teams), (5, true));
        assert_eq!(rider_rows(&c, &mates, true), ["a", "a", "a"]);
        assert_eq!(rider_rows(&t, &mates[..1], true), ["teammate_01", "ambient_skater_02", "a", "a", "a"], "8256D4F0: a slot without a joined teammate");
        assert_eq!(rider_rows(&t, &[], true)[..2], ["ambient_skater_01", "ambient_skater_02"]);
        // Goofy vs Regular (8256D970): the stance setting picks the list; regular the first, goofy the second.
        let rider = |n: &str| crate::race_host::CompetitorRow { character: n.into(), kind: 0, pool: Vec::new() };
        let mut g = t.clone();
        g.teams.gvr = true;
        g.teams.competitors_regular = vec![rider("r1"), rider("r2"), rider("r3")];
        g.teams.competitors_goofy = vec![rider("g1"), rider("g2"), rider("g3")];
        // 8256D4F0: the player's team comes from the other list, in retail's fixed order (b1104: a goofy player got
        // koston, busenitz from [busenitz, kalis, koston]).
        let r = rider_rows(&g, &mates, true);
        assert_eq!(r, ["g3", "g1", "r1", "r2", "r3"]);
        let r = rider_rows(&g, &mates, false);
        assert_eq!(r, ["r3", "r1", "g1", "g2", "g3"]);
        assert_eq!(p.rounds[0].run_type, RunType::SoloRun { runs: 1, ai_min: 3500.0, ai_max: 2000.0 });
        assert_eq!((p.rounds[1].run_type, p.rounds[2].run_type), (RunType::TimedRunSingle, RunType::Normal));
        assert_eq!((p.rounds[0].round_time, p.rounds[0].ai_adjustment, p.rounds[0].cumulative), (90.0, 0.75, true));
    }

    #[test]
    fn a_demo_objective_completes_once_per_round_at_its_target() {
        let mut done = false;
        assert!(!demo_objective(&mut done, true, 4999.0, Some(5000)));
        assert!(demo_objective(&mut done, true, 5000.0, Some(5000)));
        assert!(!demo_objective(&mut done, true, 9000.0, Some(5000)), "already complete");
        assert!(!demo_objective(&mut done, false, 9000.0, Some(5000)));
        assert!(demo_objective(&mut done, true, 5000.0, Some(5000)), "the next round starts over");
        assert!(!demo_objective(&mut false, true, 9000.0, None), "a street contest has no target");
    }

    /// contest_shared setup_round@380-389: a demo round with UseDemoSponsorCompetitors makes the row's pros ride;
    /// the run still scores only the player (standings skipped for a demo @844).
    #[test]
    fn a_demo_with_sponsor_riders_rides_its_pros() {
        let round = |sponsors| ContestRound { presentation: Default::default(), run_type: 0, variant: 0, round_time: 90, ai_adjustment: 1.0, cumulative: true, cumulative_min: 0,
            solo_runs: 1, solo_ai_min: 0, solo_ai_max: 0, demo_target: Some(5000), demo_sponsors: sponsors, start: None, start_matrix: None, start_slots: Vec::new(), result_columns: Vec::new(), speech: Default::default(), hulls: Vec::new(), ai_paths: Default::default(), boundary_volume: None, more_boundaries: Vec::new(), spot_volume_shapes: Vec::new(), path_end_volume: None, restart_volumes: Vec::new(), restart_on_wipeout: false };
        let pro = |n: &str| crate::race_host::CompetitorRow { character: n.into(), kind: 0, pool: Vec::new() };
        let mut c = Contest { id: "demo_indu_01".into(), map: None, sign_up_events: Default::default(), sign_up_seen: None, demo: true, competitors: vec![pro("puig_contests"), pro("carroll_contests")],
            music_playlist: None, title: None, title_id: None, sign_up: Default::default(), rounds: vec![round(true)], outro_nis: None, intro_nis: None, intro: Default::default(),
            teams: Default::default(), announcer: Some(35), announcer_line: None, lead_messages: Default::default(), return_to_area: None, team_indication: None, team_intro_delay: None };
        let rows = rider_rows(&c, &[], true);
        assert_eq!(rows, ["puig_contests", "carroll_contests"]);
        assert_eq!(crate::challenge_graph_contests::port_only(&c), None, "the graph's competitor count (Competitors.Count + 1) matches the host's");
        let p = params(&c, 7, rows.len());
        assert_eq!((p.ai, p.demo, p.teams), (2, true, false), "slots for the pros; the demo still judges only the player");
        c.rounds = vec![round(false)];
        assert!(rider_rows(&c, &[], true).is_empty());
        assert!(crate::challenge_graph_contests::port_only(&c).is_some());
    }
}
