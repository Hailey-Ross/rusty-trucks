# 42. Challenges (own the spot first)

Status: in `hails-additions`, still being worked on. Every challenge kind runs from the disc's data: own the spot, own the lot,
races, contests, follow the leader, films, photo shoots, 1-Ups, Hall of Meat and the Skate 101 tutorials, with sign-up, timers,
objectives, HUD and saved results that count for the career ([doc 43](43-career.md)). The Career and Challenges switch is on by
default. The sections below were written as the work went on, own the spot first; each says what was checked and what is open.

## Problem

Retail Skate 3 has about 490 challenges (races, own the spots, films, hall of meat and more). The engine had none: the
Challenge Map could not list them, the minimap challenge icon groups had no source, and the only challenge data the
setup exported was the teleport family (doc 24, `teleporters.py`).

## How retail stores and runs a challenge

- **Bank:** `db.big` `data/db/challengebanks/main` holds the challenge rows (class challenge_global_data). Each row
  inherits its family's defaults through its parent chain (`ots_dwtn_01` < `own_the_spots`). The row key string is the
  stable id; the same key names the local data vault (`challenge_local_data/<key>`), the hull
  (`missions.big data/content/missions/<key>/`) and the boundary polygon (`miscload.big data/boundary/<key>.xml`).
- **Logic:** compiled Lua 5.1 state graphs (`db.big data/db/challenge_stategraph/<graph>.bin`, 41 graphs, one chunk
  per message handler). States change through `ChangeState("name")`, deferred to the next queue flush; the old state
  gets stateexit, the new one stateenter. Messages are delivered at once to every registered challenge, current
  state's handlers first, then the global state's. Timers count whole 1/60 s ticks and post timerexpired.
- **Result:** the challenge's own script decides the tier and calls `CompleteChallenge(challenge, result)` with
  Abandoned 0, Owned 1, Killed 2. A saved tier only ever moves up.
- **Own the spot:** when every objective of the owned group is complete, accumulated points >= the killed it group's
  PointRequirement give killed it, else owned it. The owned it / killed it banners are the `challenge/ownthespot` and
  `challenge/killedit` movies (they take no text or score).

Port decision (2026-11-06): each family is re-implemented in Rust with the retail graph as the specification
and the retail values as data; no retail Lua interpreter. Mods add challenges through the Lua SDK API 2.

## Change: the setup export (`tools/asset_pipeline/challenges.py`)

Writes `assets/private/challenges.json` (format `skate3rust.challenges`, version 1) for the families in `FAMILIES`
(today `own_the_spots`), from the disc and the DLC packs:

| Field | Source |
|---|---|
| `id`, `family`, `map`, `district` | bank row key, parent chain, the boundary's district |
| `title_id`, `title`, `description_id` | bank row text ids (resolved title when the text tables are available) |
| `boundary` | OTSTriggerBoundary (bank) -> the volume in the hull |
| `scoring` | OTSScoringBoundary (local data) -> the volume in the hull |
| `spot` | the spot objective's completion condition (Lua text in the bank, `ObjectiveTrigger.EnteredVolume("<id>", "DISTRICT\|name")`, research b840) -> the volume in the hull: a line must pass through it to count |
| `start` | StartLocation (local data) -> the 0x00EB0009 locator in the hull, else the district's global locators |
| `location`, `sign_up_radius`, `discovery_radius` | Location (the challenge locator, global locators) and the family's GlobalActivateRadius (10 m sign-up sphere) / DiscoveryActivateRadius (100 m: leaving it abandons a run, research b843) |
| `owned_points`, `killed_points` | PointRequirement of the ObjectivesOwned / ObjectivesKilledIt groups |
| `manuals_connect`, `connector_volumes` | SetManualAndWalkAsConnector (bank) and, when it is off, the volume list 0A67561520C85C04 (local data) -> the volumes in the hull; see "Manuals as connectors". Also on the film, photo, follow the leader, activity, 1-Up and Hall of Meat rows |

Details:
- Objective group rows whose key string is not in `names.txt` keep their hash as the key (`Hash_<16 hex>`); the
  killed it groups are such rows, so the lookup accepts both.
- `map_volumes.arena_volumes` / `district_volumes` gained `strict` (default on, so the map `.triggers` export is
  unchanged). The challenge export reads hulls with it off: `ots_indu_02`'s boundary box is about 20 m larger than its
  stored bounds on two axes (center matching), so it is kept and flagged `bounds_mismatch`. Which of the two retail
  tests (box, bounds or both) is open; the engine port decides from retail code.
- Kept DLC maps keep their challenge rows across a refresh without the DLC folder (`retained.py`).
- Result on the disc: 16 own the spots on 3 maps; `ots_ind_01` is left out (no StartLocation, a leftover beside
  `ots_indu_01..05`). Export time 0.9 s; two runs give identical output.

Challenge parameters (research b847): the local data row (class `Hash_46A56ADDF284C381`) inherits from the
framework vault `data/db/challenge_local_data_framework` (family row, e.g. own_the_spots `BF65AB4C87F0A118`, then
`316A03931530B5E6`, then `default`). Exported per challenge: `challenge_type` (the bank's eChallengeTypes, own the spot 9; picks the sign-up overlay state), `out_of_bounds_time` (Int32 seconds),
`owned_display_time` / `killed_display_time` (the banner times), `return_to_area_message` (a text id). All 16 own
the spots: 5, 3.1, 3.3, `ID_CHALLENGE_MODIFIEDCENTRALMESSAGE_OTS_LEFTAREA`.

### Hull names (2026-12-16)
A challenge's hull is named by its bank row's `RequiredChallengeHull` list (field `876BF0819AA58858`): the reader
82DD52F0 takes entry n of that list and only when the list is empty the row's own name (8272D670 counts it) [code,
Ghidra]. 303 bank rows have the field; 234 name the row itself. `required_hulls` reads it; `follow` (films, follow
the leader, Hall of Meat, activities) and `one_up` try it first and keep their old name rules as the fallback.
Newly exported (re-export 2026-12-16, no other challenge's hull-derived fields changed): film_univ_09 (hull
`tut_univ_01`), 1up_bbpk_01 (`_1up_bbx_01`), otl_dwtn_02_simu_01 (`otl_dwtn_02_simul_01`), otl_univ_01_simul_01
(`otl_univ_01_gap_02`), hom_univ_08_sp (`hom_univ_09`). film_skpk_univ_01 finds its hull `tut_skpk_univ_01` but its
start locator is not in it. The tutorials use it too (see "Park tutorials"), which gives tut_sksc_11 both its hulls.
Not applied yet: the race, contest and own the spot paths (their rows that differ: street_dwtn_01
-> `street_dtwn_01`, street_indu_01 -> `street_ind_01`, vert_indu_01 -> `vert_ind_01`). Outside the tutorials only the
first listed hull that exists is read; retail loads every entry. Test `test_required_hulls_name_the_hull_folders`.

## Change: the challenge HUD movies (`tools/prepare_hud.py`)

`MOVIES` gained the own the spot HUD components and banners, written beside the existing HUD movies as
`private/hud/runtime/<file>`: `hud2/hudtimer`, `hud2/hudcountdown`, `hud2/hudobjective2`, `hud2/dpo`,
`challenge/ownthespot`, `challenge/killedit` (FE templates per research b834; the banners per b836 / b837).
The three earlier movies (trickdisplay, hudcentral, hudminimap) come out byte-identical to an installed copy.

## Change: the own the spot state machine (`crates/skate-core/src/challenges/`)

Engine independent (no ECS), deterministic, plain data: `ots::Ots` takes engine events (HUD loaded, trigger enter /
exit, all objectives complete / not enough points with the points, wipeout / over, discovery exit, highlight reel
complete, abandon / terminate / restart) and returns commands (HUD show / update, timer HUD, messages, teleport, reset
trigger volumes, reset objectives, evaluation on / off, point requirement, high score, play reel, complete with a
`Completion`). It follows the retail graph (research b838) and runner rules (b832):
- a state change is queued and applied after the message; the new state's enter runs then; current state handlers
  run before the global ones;
- timers (`challenges::timers`) hold trunc(seconds * 60) ticks; each 60 Hz tick first expires a timer at zero or
  below, else takes one tick off, so an N-tick timer expires on tick N + 1 (82D57960, research b956 / b958);
- the target is the owned score until the personal best reaches it, then the killed it score, then the personal
  best; a win completes the challenge only when that tier moves up, otherwise the challenge loops back to the start;
- not enough points resets the objectives and freezes scoring 0.5 s (no fail); a bail pauses scoring and resets on
  wipeout over; leaving the boundary starts the out-of-bounds countdown (expiry abandons), coming back cancels it;
- the killed it / owned it banner timers read the two display times crossed, as retail does;
- `Record` keeps the best completion, which only moves up (retail 82C1D878).
Not ported yet: SimulPlay, online scores, the intro presentation, highlight groups. The two display times and the
out-of-bounds time are challenge parameters, not bank fields (see the export section; research b847).

## Change: own the spot in play (`crates/skate-game/src/challenges.rs`)

- Loads `private/challenges.json` once; on each map, a run started from the sign-up (below) or with
  `SKATE_CHALLENGE=<id>` (dev start) arms the challenge's three volumes, starts `ots::Ots` with the session's best score,
  and each frame feeds it the player's trigger enter / exit events, the banked sequences and 60 Hz timer ticks.
- Bails (2026-12-26, research b1169: the graph's challenge_running handles WipeOut / WipeoutOver): the host feeds
  `Wipeout` when the skater's physical state turns 300 (evaluation off) and `WipeoutOver` when the career host closes
  the bail (`Challenges::bails_closed`; the objectives reset, evaluation on), as Hall of Meat does. Before, own the
  spot runs never got either. Verification: the ots tests cover the state machine side; the feed itself not run in game
  yet.
- Points (retail rule, research b841): retail posts `cMsgSequenceComplete` (SequenceScore, Wipedout,
  UsedSessionMarker) when a sequence ends. Our scoring runtime now queues every banked sequence
  (`scoring_runtime::BankedSequence`, at the bank point beside `SCORING_BANK`); a sequence counts only when scoring
  is on, it did not end in a bail, and the player entered the spot volume during it; the spot clears after every
  sequence (activation mode 5). The group total against the current target gives all objectives complete or not
  enough points.
- Commands: teleport to the start locator (`travel_ex`, on board), objectives reset / evaluation / requirement, the
  completion recorded per challenge for the session (the tier only moves up), the HUD (below). The HUD counts as
  loaded at once; the highlight reel plays the completed line (2026-11-21, "Own the spot and Hall of Meat" under
  Highlight reel).
- Leaving the discovery sphere (distance from the challenge locator > `discovery_radius`, checked every frame as
  retail 8255BEB8 does) sends exit discovery, which abandons the run.
- The out-of-bounds time and the banner times come from the export's challenge parameters (own the spot: 5 s,
  3.1 s owned it, 3.3 s killed it); an export from before them uses the framework `default` row's values, which
  are the same.

### Own the spot: retail graph vs our port (2026-12-26, research b1169 / b1170)

`crates/skate-game/src/challenge_graph_ots_diff.rs` (test only, ignored, needs `SKATE3_ASSET_ROOT`) runs retail's
`ownthespot_shared_mlui` graph from the disc export on our graph VM with 77 natives registered by name as recorders,
translates the calls to `ots::Command`, and runs the 11 scenarios of `ots/tests.rs` on both sides. 256 port commands
compared; all match (commands, order, state names) but one, and the VM reached no missing opcode or native [data].
Settled on the way: SetDiscoveryStatus is guarded (the port's once-only MarkIntroSeen matches), the UpdateHud order,
the crossed display times, the 0.5 s point freeze, out of bounds, the loop back on a same-tier win and the bail path.

The mismatch: RestartChallenge after Abandon. The port drops events once finished (`ots.rs:184`); the graph's
global restartchallenge handler still runs in `complete` and restarts (restart, wait_for_trigger, setup_hud) [data].
NOT RETAIL YET / open: whether retail ever routes a message to a challenge after CompleteChallenge; if it never does,
the outcome is the same. The test pins this one mismatch, so any new difference fails it.

Graph-only calls with no port twin (recorded, not compared; list in b1170): ActivateChallenge, SetActiveGroup,
CloseLoadingScreen, NotifyChallengeRunning, the session marker, cMsgEnterRealTime and UnpauseSimulation in
end_options, the cleanup deletes, HOM.EnableHOMVisuals, SetLeaderboardScore and LockForPresentation on a win. No
results screen call was reached with offline answers. Not exercised: terminatechallenge, exitdiscoveryvolume, out
of bounds during setup_hud, SimulPlay.

### Own the spot on the retail graph in play (2026-12-26)

The opt-in Graph Challenges (PC overlay "Opt-In Features", `SKATE_GRAPH_CHALLENGES=1`; a test feature, off by default;
named Graph Own The Spot until the tutorials joined it, and `SKATE_GRAPH_OTS=1` and a saved `graph_ots` choice still
turn it on; session log key `graph_challenges`) runs each own the spot whose challenge row's `StateGraph` is
`ownthespot_shared_mlui` on retail's own graph instead of `ots::Ots` (`crates/skate-game/src/challenge_graph_ots.rs`).
The natives and the call -> `ots::Command` translation are the ones the diff test above checked (moved out of the test,
which now uses them). r0 is the challenge's provider
row from the challenge table, as for Graph Teleporters. Queries answer from the run: the saved high score (updated by
SetHighScore), intro seen from the saved discovery status, the accumulated points of the event the host posts, the one
local player, offline answers for Online and SimulPlay. challenges.rs carries out the commands the same way for both
(`Run::ots` is an `OtsDriver`); the HUD timer reads the countdown the graph started with HUD2.StartTimer.

Fallback: the hand port runs alongside on the same events. While the graph drives, its commands are used; the first
step where they differ from the port's is logged once (`SKATE_GRAPH_OTS ... differs from the hand port`). A VM error
is logged once with the state and the graph's print lines, and the run goes on on the hand port from there. The hand
port also runs the challenge when the graph data does not load, the row's StateGraph is another graph, or a mod
overrides the challenge's values (`sdk.challenges`; those reach only the port, r0 is the disc row).

Not ported: the graph-only calls listed above stay recorded and unused (session marker, leaderboard, results screen,
presentation groups, indicators). Mods: see "Mod challenge graphs" below. Tests (ignored, need the install):
the driver in graph mode against the port on four scenarios, on every disc row that runs this graph (an owned win and
an out-of-bounds abandon), and the fallback after a missing native. In game: not checked yet.

### Tutorials on the retail graph (2026-12-26)

With Graph Challenges on, the Skate 101 tutorials run on retail's own graph `tutorials` (research b858, b1175 section
1) the same way own the spot runs on `ownthespot_shared_mlui`: `crates/skate-game/src/challenge_graph_tutorials.rs`
registers own the spot's natives table (shared from `challenge_graph_ots.rs`, now `register_table`) plus the 16 natives
the tutorials add (AI.SkaterDistanceFromLocation answers the player's distance from StartLocation; the rest are
recorded requests, Objectives.MakeObjectives returns the group handle), and translates the recorded calls to the hand
port's `tutorial::Command`s. r0 is the row's provider from the challenge table; the twelve `tut_sksc_*` rows all name
`tutorials`. `TutorialRun` (`tutorial_run.rs`) drives a `TutorialDriver`: the hand port runs alongside on the same
events, the graph's commands are carried out, the first difference is logged once (`SKATE_GRAPH_TUTORIAL ... differs
from the hand port`), and a VM error hands the run back to the port. The port also runs the tutorial when the graph
data does not load, the row's StateGraph is another graph, or a mod overrides the row's values.

How the messages reach the graph: hudloaded with the HUD group hash; presentationeventgroupfinished with the group
handle (intro_pres makes the groups in the order outro, intro, restart, which the scenarios confirm); asset_load opens
the load screen (the host answers IsChallengeAssetLoadComplete false, so ActivateChallengeAssetLoadScreen is the port's
LoadAssets) and challengeassetloadcomplete moves on; objectivefailed carries ObjectiveIndex and FailedIndex. The
objectivefailed handler reads FailedIndex (its print line formats it; without it the VM stops with a nil format
argument), so the port's `Event::ObjectiveFailed` now carries the failure row (`{ objective, row }`, retail's payload
per b940); the port's reset still uses the objective index only, as the graph does.

Mismatches, pinned by name in the tests:
- A row with no VisualIndicators: the port emits AddIndicators, the graph's per-indicator loop makes no call. Nine of
  the twelve disc rows have none (all but tut_sksc_02, 04 and 07). No effect in play: tutorial_run.rs only logs
  AddIndicators.
- tut_sksc_09: the export has no intro events for it, while r0's IntroPresentationEvents has one (tut_sksc_08's NIS,
  b858). The graph plays an intro the port skips; tutorial_run.rs answers an intro with no events at once, and both
  meet again at the asset load. b858 calls this row probably cut content.

Tests (`challenge_graph_tutorials_diff.rs`, ignored, need the install): eleven scenarios against the port step by step
(far start with teleport, failure, results and continue; near start in place with retry; retry with restart events;
the explicit false and true reposition flags; a failure before the arrival; the outro; the pause-menu restart; quit
mid-run and in the results; a row without indicators), the driver on all twelve disc rows from start to continue, and
the fallback after a missing native. A unit test covers the translation (group order, indicator fold, reset index,
completion). In game: not checked yet.

### Own the lot activities on the retail graph (2026-12-26)

With Graph Challenges on, the gap and tag activities of own the lots (FreeskateActivityType 1 and 2) run on retail's
own leaf graph `freeskate_ol_gap_tag` (parent `freeskate_ol`; research b1088, b1175 section 2), the same way as the
tutorials: `crates/skate-game/src/challenge_graph_activities.rs` registers own the spot's natives table plus the
activity natives and translates the recorded calls to the hand port's `activity_run::Command`s. `activity_host.rs` now
drives an `ActivityDriver` (port alongside, the graph's commands carried out, the first difference logged once as
`SKATE_GRAPH_ACTIVITY ... differs from the hand port`, a VM error hands the run back to the port). The port runs the
activity when the opt-in is off, the leaf is not on the graph yet, the graph data does not load, a mod overrides the
row's values, or the row has no parent lot.

What the graph needs from the host, read from the exported handlers:
- Single player: setup_common compares Challenge.GetGameMode with Challenge.GameMode.SinglePlayer (1 in `enums.json`);
  that answer takes every offline branch (one skater, no teams, no simul play).
- The player id is 0, not the challenge runtime's 1: setup_common builds SkaterData[i].ID = i - 1 and
  LocalPlayerIndex = LocalPlayerID + 1, so any other id leaves SkaterData[LocalPlayerIndex] nil.
- OTL.GetOTLChallengeParent answers the parent lot's provider row: show_nis reads its Name, cleanup_challenge and
  end_options its OnlineFreeSkateActivities list, and ChallengeStatus.IsChallengePassed answers per row name from the
  save (the lot and its passed children). ChallengePresentation.ActivityHasSignupPresentationEvents answers the
  port's `lot_intro` (the lot has sign-up events and was not seen).
- ChallengeTimer.AddHUDCountdownTimer is a real countdown whose id comes back in timerexpired; GetCountdownTime
  answers its remaining seconds (the finish time is TimeLimit minus it, as in the port).
- The teleport message is `skaterteleportcomplete`; objectivecomplete reads Objectives.GetNumCompletedObjectivesForScoring
  (the port's `completed`); HighlightReel.GetNumberOfHighlights counts the highlights added since the last remove.

Online and team natives the offline owned run reaches (test `the_offline_run_reaches_these_online_natives`, each
removed in turn): Challenge.GetGameMode, Online.GetSkaterName, Online.GetTeam, Online.IsOnline,
Online.IsPlayerDisconnected (setup_common's skater loop and show_nis), Online.OnlineChallengeComplete (results; it is
the port's Results, its score and time folded from Results_SetPlayerData / Results_SetPlayerTime, its result from
V.ChallengeCompleteResult), Online.SetLeaderboardTime (cleanup_challenge) and SimulPlay.IsInSimulPlay. Not reached:
ChallengeManager.GetSkaterCount, Online.IsTeamChallenge, Online.LeaveGame, Teams.GetName and the team / DPO natives
(HUD2.ShowTeamCentralMessage, DPOSetTeamColour, DPOSetHighlight, DPOSetIcon, DPOSetStatus).

Port change, proven by the graph: the pause-menu restart (global restartchallenge: RemoveAllHighlights, RepositionAI,
ChangeState setup_challenge, Show TimerHUD false) leaves V.ClosedLoadingScreen set; only end_options.hudretry clears it.
The port cleared it on both, so a restart mid-run closed the loading screen a second time. Now only Retry clears it
(`activity_run.rs`, test `the_pause_menu_restart_keeps_the_loading_screen_closed`).

Mismatches pinned by name: none in the scenarios or on the disc rows. Nine gap / tag rows are in no lot's children list
in the export (otl_indu_01_gap_02, otl_indu_02_gap_02, otl_indu_02_tag_02, otl_indu_02_tag_03, otl_univ_01_gap_02,
otl_univ_01_gap_03, otl_univ_01_gap_04, otl_univ_02_tag_01, otl_univ_03_tag_02): no parent row to answer, and
cleanup_challenge reads the parent's list unconditionally, so they stay on the hand port. The lot list never offers
them; what retail's GetOTLChallengeParent answers for them is not checked.

Tests (`challenge_graph_activities_diff.rs`, ignored, need the install): nine gap tag scenarios on otl_bbx_01_gap_01
against the port step by step (owned with the lot progress, owning the last activity owns the lot, a passed lot, the
clock running out then retry and quit, leaving the area and coming back with the out-of-bounds reposition, retry after
owning, the pause-menu restart, quit mid-run and in the countdown), the driver on the 57 listed disc rows from start to
continue, the fallback after a missing native, and the online natives test above. In game: not checked yet.

#### Accumulation, trick list and simultaneous trick (2026-12-26)

The other three listed leaves now run on their own graphs too (`graph_for`: `freeskate_ol_accumulation`,
`freeskate_ol_trick_list`, `freeskate_ol_simultaneous_trick`), on the same driver and fallbacks. The survival leaf
stays out (never listed by the host). What they need beyond gap tag, read from the exported handlers and run on the VM:
- Accumulation setup_challenge: ChallengeManager.DisableAllTrickTypes, then EnableTrickType Air, FingerFlip, Flip, Grab
  (Air_Only) or Grind (Grind_Only), folded into the port's TrickFilter. Accumulation and trick list set the DPO with
  DPOSetFormatType + DPOSetIcon (Accumulation 4 / List 6), folded into DpoSetup; DPOSetParams is DpoParams and
  DPOSetStatus 1 is DpoClose (DPOSetStatus 0 and DPOSetTitle have no twin). The DPO calls translate only after an
  accumulation / list icon, so gap tag's are untouched.
- Accumulation objectivecomplete asks Trick.GetCompletedSequenceScore / SequenceGrindDistance / AirTime /
  AirHorizontalDistance / AirHeight / GetHOMScore per FreeskateAccumulationType; they answer from the posted
  `SequenceValues`. Accumulation and trick list keep one highlight: RemoveHighlight with V.HighlightIndex, then
  AddHighlightUsingDefinition, whose return value is now an index (a running count from 0; what retail hands back is
  not checked). Inside objectivecomplete that pair is the port's ReplaceHighlight, elsewhere AddHighlightUsingDefinition
  stays HighlightFromDefinition.
- Trick list objectivecomplete reaches Objectives.ForceObjectiveComplete offline (the VM run, test below): its skater
  loop forces the entry on every skater's group, the local one included. It is a request with no port twin (the entry
  is already complete), not team only as read earlier.
- Simultaneous trick: setup_challenge remakes the group with Objectives.MakeObjectives(ID, 'ObjectivesSolo') (single
  player: SimultaneousRequired is false), the port's RemakeObjectivesSolo; the `sequencebegin` message now goes to the
  graph and its HighlightStart read (ChallengeReplay.GetLastFrameNumberWritten) is MarkHighlightStart;
  allobjectivecomplete answers Trick.GetCompletedSequenceScore from the event. Its results state sets no
  Results_SetPlayerData / _SetPlayerTime, so the port's Results score and time now come from V.FinalResults[1] (score,
  time) for every leaf; gap tag's Results_SetPlayer* calls carry the same values.

Port changes, each proven by the graph and each with a port test in `activity_run_tests.rs`:
- Accumulation's run_challenge.stateenter calls HUD2.StartTimer, then Objectives.ResetObjectives; the port reset first.
  Now it resets after StartTimerHud (`accumulation_resets_the_objectives_after_the_timer_starts`).
- Only setup_common sets V.FinishTime = -1 in accumulation, trick list and simultaneous trick; their setup_challenge
  leaves it, so after a retry of an owned run a time-up reports the earlier finish time in Results. The port reset it
  on every setup; now only gap tag does (its setup_challenge resets SkaterData.Time)
  (`accumulation_keeps_the_finish_time_across_a_retry`).
- Trick list's setup_challenge does not reset V.ChallengeCompleteResult either (accumulation's and simultaneous trick's
  set Abandoned), so that time-up ends Owned: the complete title and the lot progress, as on the graph. The port failed
  it (`a_trick_list_retried_after_owning_stays_owned_when_the_clock_runs_out`).
- Simultaneous trick's results.stateenter sets SkaterData.Score = -1 unless FinishReason is NORMAL_COMPLETION, so a
  time-up reports score -1; the port reported 0
  (`a_simultaneous_trick_time_up_reports_score_minus_one_and_keeps_the_finish_time`).
These were found by a new scenario (own, retry, then let the clock run out) and the plain time-up; none shows on the
owned disc-row runs. Where the host shows the Results score or time of a failed run is not checked.

Mismatches pinned by name: none.

Rows in no lot's children list stay on the hand port, as for gap tag: accumulation otl_ind_01_accu_01,
otl_indu_01_accu_01, otl_univ_01_accu_01; trick list otl_dwtn_01_trick_01; simultaneous trick none. No disc row uses an
air or Hall of Meat accumulation type (all are Points or Grind_Distance).

Tests (`challenge_graph_activities_diff.rs`, ignored, need the install): the ten scenarios per leaf against the port
step by step (each goal type completing: accumulation half the target, a smaller close one, a finishing one; every trick
list entry plus a repeat; a simultaneous trick's sequence begins then its sequence), the driver on every listed disc row
(accumulation 15, trick list 14, simultaneous trick 16, gap tag 57), the fallback and the online natives test on all
four leaves. In game: not checked yet.

### Films on the retail graph (2026-12-26)

With Graph Challenges on, films and anywhere films run on retail's own graph `objectives_shared`, the pattern of the
activities above: `crates/skate-game/src/challenge_graph_films.rs` registers own the spot's natives table plus the film
natives and translates the recorded calls to the hand port's `film_run::Command`s. `ftl_host.rs` drives a `FilmDriver`
(port alongside, the graph's commands carried out, the first difference logged once as `SKATE_GRAPH_FILM ... differs
from the hand port`, a VM error hands the run back to the port). The port runs the film when the opt-in is off, the row
is not a film, the graph data does not load, or a mod overrides the row's values. Follow the leader and the films with
competitors run on the same graph since 2026-12-27 (section "Follow the leader on the retail graph (2026-12-27)");
photos: their own section.

The split: there is no fork state. pin_player.stateenter sets V.ChallengeType = Challenge.GetChallengeType(C), and
later states test it (make_objectives, prefilm_display, countdown, challenge_running's timerexpired / wipeout /
linetimerexpired / triggerentercollision / objectivecomplete / usemarker, challenge_cleanup, setup, end_options,
hudcontinue, global restartchallenge). GetChallengeType answers the row's own ChallengeType field read through the
challenge table (Challenge.eChallengeTypes: Film 7, SpotFilm 40, AnywhereFilm 39).

What the graph needs from the host, read from the exported handlers:
- Speech: every ChallengeSpeech call passes a tSpeechInfo field of r0 (a Light userdata); the challenge table reader
  names the field it came from (`TableReader::light_field`), which names the port's `Speech` hook, the binding
  (Override or the plain one in end_options) telling LoseTimerExpired from EndLoseTimerExpired. A field the row leaves
  unset reads nil: the graph's call plays nothing, as the port's host plays nothing for it (`play_row_speech`), so the
  comparison drops port speech on unset fields (`RowTexts::audible`).
- Central messages: the C.CentralMessageHALID* / ModifiedCentralMessageHALID* strings name the port's message. The
  objective's failure message (objectivefailed@94-106) shows only when GetObjectiveFailureHALText answers a non-empty
  text; the host now tells the driver the failing objective's own text (`FilmDriver::set_failure_text`), so a film
  objective without one shows no message on the graph (the port shows the follow the leader default,
  ID_CHALLENGE_FTL_FAILURE). There is no fallback to ObjectiveFailure for other strings any more.
- State names: the port's states match the graph's in snake case except wait_for_assetload.
- killed_it.stateenter@63 (C.TimeToWaitBeforeReplay) is the else branch for a result that is none of Lose, Win, Kill;
  an owned run waits OwnedItHUDDisplayTime (@45), a killed run KilledItHUDDisplayTime (@57), as the port does.
- restarted.stateenter calls HUD2.DPOSetParams only when V.UseDPOHUD and HUD2.ABDHUDClearList only when
  V.IsTrackingUniqueTrick, so the port emitting neither for a non-tracking film is the graph's behavior.
- AI.EnterAiBasedChallenge (spawn_player, first run only) and HOM.EnableHOMVisuals(false) are reached by films and have
  no port twin; they are recorded as graph-only calls.

Port changes, proven by the graph (each with a test in `film_run_tests.rs`):
- `ftl_host::params` never set `intro_events`, so the port always skipped nis_overview; nis_overview starts the intro
  presentation whenever C.IntroPresentationEvents.Count > 0. Now set from the row's intro list
  (`a_film_with_intro_events_waits_for_its_presentation`).
- make_objectives pins the local player a second time (@9) (`make_objectives_pins_the_player_again`).
- countdown.teleporttransitionfinished turns evaluation on for both groups (@95-118)
  (`the_teleport_turns_evaluation_on_and_scoring_low_locks_a_film_out`).
- Scoring low (challenge_running.timerexpired NotEnoughPointsTimerID, @136-209): only the photo branch resets with
  evaluation on and clears V.LockedOut; a film resets with evaluation off and stays locked out (same test).
- killed_it's exits hide only the result's banner: OwnedItHUD for a win, the killed it effect and KilledItHUD for a
  kill (effect first after the replay wait and the NIS, banner first after the central message delay)
  (`the_reel_hides_only_the_results_banner`).
- highlight_reel plays AudioBeginReplay before PlayHighlightReel; the port's PrepareReel now sits right before the play
  (same test).

Also from the graph, kept on the port side with a reason:
- restarted.stateenter pins the AI only in a loop over V.NumCompetitors and hides the ABD only while tracking unique
  tricks; the port did both always. Now the same (port change, covered by the scenarios).
- Films with competitors (film_dwtn_05, film_dwtn_06, film_indu_02, film_indu_03, film_indu_05, film_univ_03) call
  AI.LoadPaths in setup; since 2026-12-27 they run on the graph with follow the leader's AI natives.

Mismatches pinned by name:
- A restart (end_options.hudretry, global restartchallenge) passes wait_for_assetload at once, as
  IsChallengeAssetLoadComplete stays true, and the countdown's enter commands come in the same step; the port waits
  for the host's AssetsLoaded, which the host answers in the same frame (pinned per scenario step on film_dwtn_01 and
  film_anyw_01).
- Anywhere film objectivefailed: the graph shows the objective's failure text whatever C.AllowObjectiveFailure, the
  port shows nothing (film_anyw_01).
- film_indu_01, film_indu_04, film_indu_06: setup@125-129 enables setting the session marker only when
  C.AllowSessionMarkersToBeSet; the graph run makes no such call for these rows, while the port uses the family default
  because the export does not carry the field.

Speech note: the challenge table holds AudioPlayerCompleteAnObjective, AudioPlayerWonChallenge and AudioBeginReplay
lines for rows whose exported `speech` map lacks them, so the graph asks for lines the host's `play_row_speech` cannot
find (logged `not set on the row`). Which line retail plays there is not checked; the export would need the fields.

Tests (`challenge_graph_films_diff.rs`, ignored, need the install): eleven scenarios on film_dwtn_01 and film_anyw_01
against the port step by step (the killed it scenario only on rows with a killed it list), the live driver on every
film disc row (27 of 33 until 2026-12-27; all 33 since the films with competitors run on the graph), the fallback (a missing AI.PinAI hands the run to the port at the first
step), and the online natives the offline owned run reaches (Online.GetLocalPlayerID, SimulPlay.IsInSimulPlay,
FrontEnd.Results_SetNumPlayers). In game: not checked yet.

### One up on the retail graph (2026-12-26)

Runs live behind the Graph Challenges opt-in: `one_up_host.rs` starts a one up with `OneUpDriver::with_graph` when the
opt-in is on and no mod overrides the row (`one_up_graph_run`; the graph data is loaded once into
`FollowTheLeader::one_up_graph`; every fallback reason is logged with `SKATE_GRAPH_ONEUP`), else with the hand port alone.
The host's queries (state, letters, standings, the run clock and score, the score bias) read the port, which hears every
event the graph does. `challenge_graph_one_up.rs` runs a one up row on retail's `1up` graph (parent
turn_based_leader): the shared natives tables, the one up natives answered as offline single player
(Challenge.GetGameMode = SinglePlayer, Online.IsTeamChallenge / IsPlayerDisconnected false, Online.GetLocalPlayerID 0 so
the competitor ids are the port's indexes: the player 0, the pros 1..), and the recorded calls translated to
`one_up_run::Command`. The pro's riding stays the hand port's contest AI (AI.StartPath, the path skill and score bias are
only translated to `AiDifficulty`). `OneUpDriver` is the FilmDriver pattern (port alongside, graph commands carried out,
port takes over on a VM error, a first difference from the port is logged once).

Translation notes: banners are told apart by their text id (ISLEADING, OTHERSTURN / SETYOURSCORE / YOURTURN, ONEUPPED,
BAIL, ELIMINATED, SCORENOTSET, SCORESET, OUTFORROUND / SCOREDLOW, ROUNDOVER, WINS), the competitor by the name
Online.GetSkaterName answers (`P<id>`). The turn banner is put before LeaderboardSetTurn (the graph shows it after, in
the same step). The highlight_reel fallback clip (AddHighlightUsingDefinition only with no highlight) is the port's
`HighlightIfNone`, emitted with PlayHighlightReel. cleanup_challenge's UnpinAI of the player has no twin.
`RunStop` is a host step (it hides the run's timer HUD and logs the run's score), not an objectives change: on a bail
it comes from perform_run.wipeout@138's SetEvaluationStatus(false); on a timed out run perform_run.timerexpired@2-6
only changes state (the HUD countdown ran out), so the translation emits RunStop when ChallengeTimerID expires.

Port changes, proven by the graph (tests in `one_up_run_tests.rs`):
- check_players.stateenter@17-18 waits 0.5 s (WaitOnPresEntitiesTimerID) before dynamic_character_nis and nis_overview:
  `Command::Intro` now comes from a 0.5 s timer (`Params::pres_wait`), not from `start` (test
  `the_intro_waits_check_players_half_second`).
- The turn lines (countdown.stateenter@153-160 1226 / 1227) and end_run's 1215 / 1216 pass SpeechDifficultyParam, which
  only the last SetAIDifficulty sets (setup_code closure6); the port took a level from the new run's score (0 at the
  countdown). perform_run.timerexpired@89 plays 1208 without a parameter (test
  `the_turn_line_takes_the_last_set_difficulty_param`).
- end_run.stateenter@266-295 tests RoundHasLeader after this run's result: the round's first score plays 1215 / 1216
  too; the port checked the leader before the run.
- end_run.timerexpired ShowLettersTimerID@154-158: CalculateScores and UpdateLeaderboardHUD run when the letters banner
  ends, so `Letters` moved from end_run's entry to that timer (test
  `the_round_first_score_talks_and_the_letters_board_updates_when_the_banner_ends`).
- end_run.timerexpired: once the letters banner's ShowLettersTimerID (3 s) fires, EndRunTimerID is
  AddHUDCountdownTimer(r5) (pc 146-150; the walker printed 3.0 there): r5 = LOADK 1.0 at pc 4, LOADK 3.0 at pc 109
  after the Eliminated banner and at pc 136 after the OutForRound one. So the round-over case (no banner) waits 1 s.
  A timer probe on the VM showed the 1 s one (61 ticks). The port waited 3 s always; now `Params::after_letters` 1.0
  and `after_letters_banner` 3.0 (test `end_run_waits_one_second_after_the_letters_or_three_after_their_banner`).
- end_round.stateenter: EndRoundTimerID is AddHUDCountdownTimer(r5) (pc 96-100): r5 = LOADK 1.0 at pc 4, LOADK 3.0 at
  pc 11 when the RoundOver banner shows (not ChallengeOver, RoundHasLeader). The port waited 3 s always; now
  `Params::end_round` 3.0 after the banner and `end_round_quiet` 1.0 otherwise (the challenge over). ShowWinnerTimerID
  (end_round.timerexpired@79) stays 3.0.
- end_round.stateenter@174-211: only the player's 1223 passes the one-letter param; 1224 (the pro's) and the other
  round lines have none. The port passed it on every line (test
  `only_the_players_round_over_line_carries_the_one_letter_param`).
- Host fix (one_up_host.rs `banner_text`): countdown.stateenter passes the runner's name to every turn message (pc
  53-56 load `Competitor[CurrentCompetitorIndex].Name`, pc 97 passes it to ShowModifiedCentralMessage with the message
  id in r5), the player's own SetYourScore / YourTurn included. The host passed no name for the player, so the game
  run on 1up_dwtn_01 showed "{0:s}, Set Your Score!"; now the player's name fills it (test in `one_up_host.rs`).

Mismatches left: none (`challenge_graph_one_up_diff.rs` pins by scenario and state, the list is empty). 1up has no
scoring boundary and no out of bounds handler, so there is no out of bounds scenario.

Tests (`challenge_graph_one_up_diff.rs`, ignored, need the install): seven scenarios driven by the port's commands
(beating, matching and missing the leader, a bail, quitting mid run and in the countdown, a restart, a retry), every
disc row (the 5 rows with a pro run on the graph with no VM error and no mismatch; all 15 rows name 1up in the
challenge table), the live driver on those 5 rows in all seven scenarios (stays on the graph, hands the host exactly
the port's commands, completes), the
fallback (a missing HUD2.StartTimer hands the run to the port), and the online natives the offline run reaches
(Online.GetLocalPlayerID, GetSkaterName, IsPlayerDisconnected, GetTeam, SwitchCamera, Challenge.GetGameMode,
FrontEnd.Results_SetNumPlayers).

### Photos on the retail graph (2026-12-26)

Which graph: every photo row (22 photos, 10 anywhere photos) names `photo_skate2` as its graph in
`private/challenges.json`; none names objectives_shared. photo_skate2's parent is objectives_shared: it brings its own
challenge_cleanup and display_photo and takes every other state from the parent, including the photo branches of
challenge_running (timerexpired's NotEnoughPointsTimerID re-arm, objectivefailed's ObjectiveFailedTimerID). The
branches test V.ChallengeType (Challenge.eChallengeTypes SpotPhoto / AnywherePhoto) from the row's ChallengeType field.

With Graph Challenges on, photos run on photo_skate2 through the film runner (`challenge_graph_films.rs`: `graph_of`
picks the graph, `FilmDriver` and `GraphFilm` are shared). `ftl_host.rs` keeps the graph data in its own cache
(`photo_graph`), and gives the driver the held photo NIS's shot count before the pick point
(`FilmDriver::set_photo_shots`, what NIS.GetPhotoNISCount answers). New natives: FrontEnd.OpenPhotoSelection (a request,
translated to `Command::OpenPhotoSelection`), NIS.GetPhotoNISCount, Objectives.GetObjectiveNISPlaybackDefinition (answers
the owned group). nischallengenotify is now posted to the graph. Rows with competitors (none on the disc) or mod
overrides stay on the hand port.

Port changes, proven by the graph (tests `photo_cleanup_and_display_photo_follow_photo_skate2` and
`a_photo_shows_its_shot_lets_the_player_pick_and_then_offers_continue` in `film_run_tests.rs`):
- photo_skate2 challenge_cleanup.stateenter has no SetEvaluationStatus: a photo's cleanup no longer turns evaluation
  off.
- display_photo.stateenter@13-17: AI.PinAI(player) and AudioPlayerSucceedChallenge; it leaves the pause menu as it is
  (the port disabled it). The port plays the line for a win or a kill; what a lose plays there is unverified (no
  scenario reaches a photo loss).
- display_photo.timerexpired ReplayWaitTimerID@11-100: only the result's banner goes (OwnedItHUD for a win, the killed
  it effect then KilledItHUD for a kill) and the objective HUD; the timer HUD only in SimulPlay.
- display_photo.nischallengenotify@44-56: OpenPhotoSelection, then (outside SimulPlay) end_options at once.
  end_options.stateenter@132-139 skips the speech and OpenContinueRetryDialog for SpotPhoto / AnywherePhoto, so a photo's
  end options belong to the shot picker. The picker's close (cMsgNISComplete) then finds nothing in end_options.

Host side (`ftl_host.rs`, `FtlState::photo_finished`): as the run is already in end_options when the picker closes, the
host unpauses the world and, for a normal finish (FinishMode::Normal, the end options FE 4, research b1067), opens the
continue / retry dialog itself; Continue and Retry answer hudcontinue / hudretry as before. Without a held NIS the shot
is taken as it is through the same path. Which retail call unpauses the world after the picker is unverified.

Mismatches pinned by name (`challenge_graph_photos_diff.rs`):
- challenge_running.leftobjectivescoringboundary@11-18 returns for SpotPhoto / AnywherePhoto; the port fails the shot
  (FailAllObjectives, Lose) on leaving the PhotoChallengeBoundary (photo_dwtn_01, photo_anyw_01). Not changed: the host
  sends that event for the photo boundary (b875 section 1), and what retail does instead there is unverified.
- Anywhere photo objectivefailed: the graph shows the objective's failure text and re-arms after ObjectiveFailedTimerID
  whatever C.AllowObjectiveFailure; the port does neither (photo_anyw_01, as for anywhere films).
- The restart passes wait_for_assetload at once, as for films (photo_dwtn_01, photo_anyw_01).

Graph only, no port twin: AudioPhotoPickAShot (display_photo.nischallengenotify@45-50, played when the NIS has more
than one shot) has no `Speech` hook yet, so it is not carried out on either side.

Tests (`challenge_graph_photos_diff.rs`, ignored, need the install): twelve scenarios on photo_dwtn_01 and photo_anyw_01
(start, a shot that meets the goal, a killed it shot, a missed shot that re-arms, scoring too low, leaving the photo
boundary, the time limit, a wipeout, the session marker, retry, a pause menu restart, quitting mid run and in the
countdown, out of bounds on spot photos) step by step against the port, the live driver on all 32 disc photo rows, the
fallback (a missing FrontEnd.OpenPhotoSelection hands the run to the port), and the online natives the offline run
reaches (Online.GetLocalPlayerID, SimulPlay.IsInSimulPlay, FrontEnd.Results_SetNumPlayers). In game: not checked yet.

### Follow the leader on the retail graph (2026-12-27)

With Graph Challenges on, the six follow the leader rows (ftl_dwtn_01, ftl_indu_01, ftl_indu_02, ftl_univ_01,
ftl_univ_02, ftl_univ_03) and the six films with competitors run on `objectives_shared` through the same `FilmDriver`
as the films (`challenge_graph_films::on_graph` covers Kind::Follow; `ftl_host::film_graph_run` no longer sends rows with
competitors to the port). A mod that overrides the row's values still keeps it on the hand port. The leader's riding
stays the host's (`contest_ai_host`, as one up keeps the contest rider code): the graph's flow decides when the
riders spawn, pin, start and stop, the host carries that out.

The follow the leader parts of the graph, split by V.ChallengeType (Follow 23): prefilm_display@25-33 adds the
DistanceMeter to the HUD group; countdown.stateenter@140-169 FollowTheLeader.SetActorIDs(FilmAIID[1]), shows the meter,
HUD2.SetupDistanceHUDData(name, C.FTLMaxFollowDistance, FollowTheLeader.GetDistance()) and StartDistanceUpdates;
challenge_running.triggerentercollision@27-79 (any player, not gated by LockedOut) pins the competitor with index 1
that entered C.FTLEndVolume, hides the meter and starts the 10 s FollowTheLeaderRemainingTimer with the timer HUD;
its expiry (timerexpired@373-388) sets the result Abandoned and cleans up; challenge_cleanup@54-74 and global
restartchallenge@5-17 stop the distance updates and hide the meter; complete@1-30 unspawns the competitors and unloads
the paths. The films with competitors reach the same AI natives (setup AI.LoadPaths, spawn_player SpawnAIAtLocation,
check_ai PinAI, countdown UnpinAI / StartPath, restarted PinAI, usemarker SpawnAIAtLocation).

What the host answers (`challenge_graph_films.rs`):
- Entity.DoesSkaterExist (check_ai): whether the host loaded the row's riders (`FilmDriver::set_ai_exist`). The graph
  checks in the same step as the spawn; the port waits for the host's AiExist, which the host sends in the same frame,
  so the scenarios compare AssetsLoaded and AiExist(true) as one step.
- FollowTheLeader.GetDistance: the player's distance to the first leader (`FilmDriver::set_distance`, every update).
- AI.LoadPaths answers 1 (setup@35-38 only adds it to NumAiPathLoaded for a print).
- The AI calls fold to the port's one command for all competitors: the first competitor (FilmAIID[1] = LocalPlayerID + 1,
  setup@26-31) stands for them, the others are recorded as graph-only. SpawnAIAtLocation after AI.EnterAiBasedChallenge
  (spawn_player) is SpawnAi, every other one (usemarker, a film's wipeout) RespawnAiAtStart; PinAI of the first
  competitor in a triggerentercollision step is PinLeader, elsewhere PinAi(true); UnpinAI / StartPath / RepositionAI
  are PinAi(false) / StartAiPaths / RespawnAiAtStart.
- Graph only (the host does the work itself): FollowTheLeader.SetActorIDs, HUD2.SetupDistanceHUDData (the host sets
  the meter up on ShowHud(DistanceMeter)), AI.UnspawnAI, AI.UnloadPaths, AI.FilterReset, and the other competitors' calls.

Port changes, proven by the graph (tests in `film_run_tests.rs`):
- killed_it.stateenter@15: a loss disables the pause menu a second time (after @2)
  (`a_loss_disables_the_pause_menu_twice_and_a_failed_objective_picks_the_end_speech`).
- end_options.stateenter@161-206 picks the loss line ObjectiveFail first (FailedAttemptOneObj when one objective had
  completed, else FailedChallenge), then WipeOut, FilmTimerExpired, CompletedOneObjective; the port played
  FailedAttemptOneObj for any failed objective (same test).
- usemarker@24-48: the 1 s RestartAIPathTimer is for the types that are not films (follow the leader); the port had it
  backwards (`a_session_marker_restarts_follow_the_leaders_paths_after_a_second_but_not_a_films`).
- usemarker@50 reads the row's C.ResetObjectivesOnPlayerUseSessionMarker; the export carries it
  (`reset_objectives_on_marker`, true on every follow the leader row) and `ftl_host::params` now uses it over the
  family default.
- prefilm_display's HUD group: the translation now gives the DistanceMeter to follow the leader's CreateHud.

Mismatches pinned by name: the restart (end_options.hudretry, global restartchallenge) passes wait_for_assetload at
once, as for films; the restart step and the asset step of three scenarios per row
(`challenge_graph_ftl_diff::pinned_rows`). The films with competitors film_indu_02, film_indu_03 and film_indu_05 join
the films' session marker pin (setup@125-129, C.AllowSessionMarkersToBeSet not in the export).

Not reachable in play, so not a scenario: complete@6-15 indexes V.FilmAIID, set only in setup, so abandoning during
nis_overview (before setup) stops the graph with a VM error and the driver hands the run to the port; the pause menu
is off there (pin_player@19 DisablePauseMenuAndBackpack until countdown@5 enables it).

Tests (`challenge_graph_ftl_diff.rs`, ignored ones need the install): twelve scenarios (owned while following, the
leader reaching the end then owned, the 10 s window running out, losing the leader (objective failed) then retry and
quit, a bail, the player or a second leader in the end volume, leaving an area without a boundary, the session marker,
retry after owning, a pause menu restart, quitting mid run and in the countdown) on all six rows step by step against
the port; the live driver on all six rows (an owned run and a window run to Complete); the fallback (a missing
FollowTheLeader.StartDistanceUpdates hands the run to the port in the countdown); the online natives the offline runs
reach (Online.GetLocalPlayerID, SimulPlay.IsInSimulPlay, FrontEnd.Results_SetNumPlayers); and a unit test of the AI
call folding. The films' live test now covers all 33 film rows. No film timer runs offline, so there is no time out
besides the window.

In game (2026-12-27, ftl_dwtn_01, Graph Challenges on, no input): `graph=true`, the countdown, the distance HUD and
"Stay within 40", then the leader got away and the end screen "Didn't cut it." with Quit / Retry; 259 fps. One logged
difference: on AssetsLoaded the graph goes check_ai -> countdown in one step (DoesSkaterExist is answered at once),
while the port waits in CheckAi for the host's AiExist event, which the host sends in the same update (log lines
within 1 ms). The scenarios fold the two into one step (`Step::Assets`), the live host does not, so the driver logs
it; nothing differs on screen.
Host guard: a row whose riders fail to load (`ContestAi::load` returns none) stays on the port, which abandons with
the "no leader could spawn" warning; on the graph, check_ai would get false from DoesSkaterExist and poll its wait
state forever.

### Contests on the retail graph (2026-12-27)

In progress: with Graph Challenges on, 21 real contest rows (eight of them team rows) run on the graph through
`ContestDriver` (see "Live driver", "Third pass", "Fourth pass" and "Fifth pass" below); every other row runs on the hand port (`contest_run.rs`). In game: vert_indu_01 runs on the graph (below).

`challenge_graph_contests.rs` runs retail's `contest_shared` (< contest) on the graph VM. Its NATIVES table answers
all 132 natives missing from the shared tables (b1175) as offline single player; the AI riders' riding stays the hand
port's contest AI (`contest_ai_host`), so AI.StartPath, AI.FilterPaths, AI.SetAIRespawnBehaviour, AI.RepositionAI and
the other pure AI path calls are recorded, graph only. What the host answers:
- Challenge.GetGameMode SinglePlayer, Online.GetNumOnlineSkaters 1, Online.IsTeamChallenge / IsPlayerDisconnected
  false, Online.GetTeam 0, Online.GetSkaterName a `P<id>` tag, Online.GetLocalPlayerID 0 (competitor ids: the player
  0, the riders 1.., setup_code@178-226).
- AI.GetIfSkaterIsRegularStance: the player's stance; Progression.GetTeamName / Teams.GetName: the host's team name.
- Random.GetRandomNumber(n) (setup_code@402-431, indexes TeamNames from 1): the host's pick, `pick % n + 1`, the same
  entry as `contest_host::team_display_names`. Retail's own range is unverified.
- Random.GetRandomNumberRange (setup_round@865, the SoloRun AI roll): the low end, recorded; the roll is the host's.
- Trick.GetCompletedAir* / GetNumTrickType / IsInSequence and Entity.GetSpeed: from `ContestAnswers`, filled by the
  host before it posts the event. ChallengeTimer.AddHUDCountdownTimer / GetCountdownTime: real countdowns.
- GameMode.Contest* cheats false, ChallengePresentation.ActivityHasSignupPresentationEvents false.

Translation so far (`Fold::translate`): ChallengeMusic.PlayMusic -> MusicTrigger (Win 8 / Lose 9 also set the
end options' won), HUD2.StartCountdown -> StartCountdownHud, HUD2.StartTimer -> RoundStart (round CurRoundNum, run
CurSoloRun), the player's AI.PinAI while a round runs -> RoundStop, the player's AI.RepositionAI -> TeleportToStart,
any leaderboard value call -> one Scores from the graph's own Competitor[i].roundScore / totalScore,
FrontEnd.OpenContinueRetryDialog -> RoundResults in results_screen (@835) else EndOptions (end_options @749-757),
Challenge.CompleteChallenge -> Complete.

A full one round contest (vert_ind_01, the first disc row with only normal Sequence rounds, no teams, no spot volumes;
a win and a loss) runs to `complete` on the graph with no VM error. Its command stream against the port's on the same
policy differs only in these points, not pinned yet (the step diff is the handoff):
- setup_round: TeleportToStart (@508) before Scores (leaderboard @789-835); the port sends Scores first.
- countdown.stateenter: StartCountdownHud (@102) before MusicTrigger(0) (@187); the port sends the music first.
- end_round gives the place points (@378-438) without a leaderboard call, so no Scores with the new totals; the port
  sends one before RoundResults.
- No Banner: the port's Banner(won) has no twin found yet (end_challenge's central message calls not mapped).
- A single player win with an OutroNIS (end_options.stateenter@660-733) plays the NIS and opens no Continue / Retry
  dialog; its nischallengenotify (@1-22, which prints that a single player outro should show the Retry dialog) goes to
  cleanup_challenge and complete with Owned. The port sends EndOptions { won: true }. How the host's own outro
  (`play_outro`) lines up with this: not checked.
- With spot volumes (street_dwtn_04) every line posted without entering one scores 0 (sequencecomplete@38-54), as the
  port's `gate_line` does before its Score event; the scenario then has to post the spot volume trigger first.

The graph's flow before the countdown (nis_overview, wait_for_assetload,
nis_with_characters, setup_challenge, setup_round with its 0.5 s LoadDelay, the round intro presentation and the 1.5 s
PostNIS timer) has no step in the port, which goes from start() straight to the countdown; the diff needs a decision
there (the host's intro / course hold already waits in front of the port). The host keeps wait_for_assetload's 0.5 s
(WaitOnPresEntitiesTimerID) between the intro presentation and the team intro (2026-12-30, `ContestState::asset_wait`).

Tests (`challenge_graph_contests_diff.rs`, need the install): every disc contest row from the start to its first
round's run_round with the host answering each wait (intro and round intro presentations, the asset load, every
competitor created and teleported, the round's courses); and which online natives that offline start reaches, on a
single player row (street_dwtn_01: Online.GetLocalPlayerID, Online.GetSkaterName, Challenge.GetGameMode,
SimulPlay.IsInSimulPlay) and a row that takes the team name path (street_dwtn_02: the same plus Online.SetTeam); and the
full contest above (graph completes, both streams in the report). street_dtwn_01 is not in the challenge table, so 25
rows run.

Second pass (2026-12-27), decided by the graph:
- Port changes (test `setup_teleports_before_the_scores_the_countdown_hud_leads_the_music_and_the_end_has_no_banner` in
  `contest_run.rs`): setup_round sends TeleportToStart before Scores (setup_round.stateenter RepositionAI @508, then
  LeaderboardHUDReset / Init @789-807 and the values @819-876; the host's TeleportToStart runs `leaderboard_setup`, so
  the scores now land after it); the countdown sends StartCountdownHud before MusicTrigger(0) (countdown.stateenter
  HUD2.StartCountdown @102, PlayMusic(Countdown) @187); end_challenge sends no Banner (end_challenge.stateenter has no
  central message call, only PlayChallengeSFX(ContestEnd) @6, the Win / Lose music @83 / @94 and, for a single player
  win, the outro presentation @156; the command is gone, contest_host only logged it).
- end_options with an OutroNIS (@660-733): the translation turns the graph's NIS.EnterNISUsingDefinition there into
  EndOptions { won: true }, on which contest_host plays its outro (`play_outro`) and posts Continue at the NIS's end;
  the driver posts that Continue as nischallengenotify, which goes to cleanup_challenge and complete (Owned), the same
  completion the port gives.
- Pinned: end_round gives the place points (@378-438) with no leaderboard call, so the graph sends no Scores before
  RoundResults; the port keeps it (the host's Scores sets the leader its results lines read).
- The flow before the countdown (nis_overview, wait_for_assetload, nis_with_characters, setup_challenge, setup_round's
  0.5 s LoadDelay, the round intro, the 1.5 s PostNIS timer) folds into the port's step that leads there
  (`GraphContest::settle`): every wait is answered and the timers of the states between run at once, so the graph
  reaches countdown in the same step as the port (start, Retry, the next round). Highlight and photo screens are
  answered at once too (no host step). The states kept as steps: countdown, run_round, results_screen, cleanup_round,
  end_options, complete.
- Not modeled by the port, found on the way: ContestElimination (end_challenge@26-38 wins on the local competitor
  still active; the port has no elimination) and the team row's first countdown (@1-30: the team banner and a
  TeamIntroductionDelay timer, the HUD countdown skipped at @30 goto 103).

Live driver (`ContestDriver`, contest_host.rs behind Graph Challenges): the port runs alongside on the same events
(Deref to the port answers the host's queries), only the graph's commands reach the game, a VM error hands the run to
the port, `SKATE_GRAPH_CONTEST` logs the first difference and why a row stays on the port; the start line has
`graph=`. Rows on the port: mod-overridden rows, rows whose riders did not load, a graph competitor count other than
the host's, and `port_only`: team rows, SoloRunCycle / TimedRun rounds, rounds not scored by banked lines (air, grind
length, speed), demos (third pass). Before a line the driver fills ContestAnswers so the graph's trick type and flip
gates pass (the host gated the line).

Tests (`challenge_graph_contests_diff.rs`): `retail_contest_graph_against_the_port_step_by_step` (every hosted row,
win, loss, quit mid run, quit in the countdown, loss then retry), `live_contest_driver_runs_every_hosted_row_on_the_graph`,
`live_contest_driver_falls_back_to_the_port_on_a_graph_error` (HUD2.StartTimer removed).

Results (second pass; the third pass below replaced the hosted rows): the hosted rows were vert_ind_01 only (every
other row was `port_only`). Step diff on it, five policies: the
only differences are the two pins, end_round's Scores ("tick [results_screen]") and the abandon's RoundStop
("Abandon [complete]": abandonchallenge has no AI.PinAI of the player; the host's Complete hides the HUD and removes
the riders as RoundStop does). The win, the loss, the retry and the end options (vert_ind_01's single player win)
match step by step. Whether vert_ind_01 has an OutroNIS (so whether the NIS path of end_options ran) is not checked.

Handoff of the second pass (spot volumes and the SoloRun roll done in the third pass): translate the messages the
`port_only` rows need (spot volume triggers, aircompleted, grindcompleted, the SoloRun roll from the host, the path
end volume, the team intro timer) and add those rows to the
step diff; demo rows (no AI) are line-scored but `port_only` through their SoloRun / TimedRunSingle rounds, check each;
ContestElimination in the port; an in-game check of vert_ind_01 with Graph Challenges on (`graph=true` on the start
line). The contest `Event` set has no wipeout or pause menu restart, so those are not scenarios yet.

In game (2026-12-27, vert_ind_01 on Industrial, Graph Challenges on): `graph=false`. The row's riders have no lines
(`ch_vert_ind_01` is not in `living_world/challenge_paths`; the exported set is `ch_vert_indu_01..03`), so the driver
kept it on the port as designed ("its riders did not load"). vert_ind_01 and vert_indu_01 are both contest rows on the
disc; vert_ind_01 has no title in the export (vert_indu_01 is "Harsher Barge") and its hull name is the one
vert_indu_01 asks for (line 74), so it is likely a leftover row of the same contest (unverified whether retail lists it).
So no contest runs on the graph in game yet: the next pass must host the real rows (vert_indu_*, street_*), which means
translating what makes them `port_only`. Seen in the same run, on the port (not graph related, not checked further):
the results title shows the raw id `ID_CHALLENGE_C_2A_01_JAM_BRANDED_TITLE` and the rider's row id `alex_chalmers` in
place of a display name.

Third pass (2026-12-27): the real rows on the graph.
- Rows (non-team, with exported rider lines) and what kept them off: spot volumes alone held demo_indu_01,
  street_dwtn_03, street_mmcp_01, street_univ_03, vert_univ_03; SoloRun alone vert_indu_01 ("Harsher Barge"); both
  street_univ_01, vert_mmcp_01, vert_skp5_01, vert_univ_01. Still on the port: street_dwtn_01 (run type 5 and spots),
  vert_univ_04 (TimedRunSingle, path end volume), vert_dwtn_03 and vert_indu_03 (Air_Height / Grind_Length rounds), the
  team rows, demo_indu_01 (below), vert_ind_01 and street_dwtn_04 (no exported lines; vert_ind_01 has no title).
- Spot volumes: two new contest events, `SpotVolume { competitor, index, inside }` and `SequenceBegin { competitor }`,
  sent by contest_host where it moves its own gates (`Gates::enter_spot` / `exit_spot` / `sequence_begin`). The port
  ignores them (test `spot_volume_and_sequence_begin_events_leave_the_run_alone`); the driver posts them as
  run_round.triggerentercollision (@90-133: inNumSpotVol + 1, hitSpotVol), triggerexitcollision (@73-112) and
  sequencebegin (@13-29) with VolumeID = the graph's own CurRound.SpotVolumes[index + 1], so sequencecomplete's spot
  gate (@38-54) decides on the graph. The index is the export's `spot_volume_shapes` order, which drops a volume whose
  shape is missing, so a dropped one would shift the index (whether any disc row drops one: unverified; the start test
  checks that each spot row's first round has CurRound.SpotVolumes[1]). The graph's
  ChallengeManager.SetManualsAreConnectors on the first / last spot volume (@132, @111) has no port twin (extras only;
  not modeled).
- SoloRun roll: Random.GetRandomNumberRange (setup_round@865, riders in competitor order) answers the port's rolls
  (`GraphContest::host_rolls` before each step; the port ran first on the same event). Retail's integer or float roll:
  unverified.
- Port changes, each from the graph (tests in `contest_run.rs`):
  - cleanup_round to the next setup_round is 0.5 s: the FadeOut effect (0.3 s, cleanup_round.stateenter@164), then
    FadeOutTimerID (0.2 s, effectfinished@9) (`the_next_round_sets_up_half_a_second_after_the_results`). The driver
    now lets an effect with a length finish after it (it answered every effect at once before).
  - SoloRun: every run ends with the 2 s SoloRunPauseTimerID, the last one too (run_round timerexpired@116-127); past
    the last run the best run is the round score (@360-373); the next run moves the player (AI.RepositionAI @427) and
    teleporttransitionfinished (@1-10) goes back to the countdown, so each run gets the 3 s countdown and its music;
    end_round sends no second RoundStop (`solo_runs_pause_after_every_run_and_count_down_again`). The driver answers
    teleporttransitionfinished at once after the player's TeleportToStart in run_round.
  - A line that does not change the round score sends no Scores: UpdateScore sets the leaderboard only when the score
    rose (setup_code closure 1 @50-100) or a cumulative line reached the minimum (@160-210)
    (`a_line_below_the_best_sends_no_scores`).
  - Translation: RoundStart's run is CurSoloRun only while SoloRun is set (setup_round@371-372 is its only reset).
- demo_indu_01 is `port_only`: its graph sets up 3 competitors, the host runs a demo with the player alone, so the live
  probe kept it on the port anyway. Who the other two are and whether they ride in retail: not checked (a gap of the
  port).
- Pins unchanged: end_round's Scores ("tick [results_screen]") and the abandon's RoundStop ("Abandon [complete]").
- vert_ind_01 stays the full-contest scenario row (`a_full_contest_runs_on_the_graph_and_streams_against_the_port`):
  no real row has its shape (one normal round, no spot volumes); vert_indu_01 has a SoloRun round. The step diff and the
  live driver test run the hosted rows above, five policies each, and the step diff pins that list.
- Left: street_dwtn_01's run type 5 and vert_univ_04's TimedRunSingle / PathEndVolume (triggerentercollision@195-378);
  aircompleted / grindcompleted for the Air_* / Grind_Length rounds; the team rows (team intro countdown@1-30);
  ContestElimination; the demo pros.
- In game (2026-12-27, vert_indu_01 "Harsher Barge" on Industrial, Graph Challenges on, no input): `graph=true` on
  the start line, three riders (Haslam, Drehobl, Busenitz) on 27 lines, round 1 "Jam" with a 90 s run, the riders'
  lines scored, the leaderboard in Skate 3's HUD (Drehobl 2,268, Haslam 1,297, Busenitz 1,051, the player 0 at 48 s),
  242 fps, no SKATE_GRAPH_CONTEST difference lines, settings restored identical. One frame logged three render
  `InvalidViewQuery` errors right after the 600 m teleport into the contest; the film, photo, one up and follow the
  leader runs logged none. Whether the hand port logs it too (opt-in off) is not checked.

Fourth pass (2026-12-27): air and grind rounds, run type 5, TimedRunSingle.
- Air / Grind rounds: two new contest events, `Air { competitor, points, air }` and `Grind { competitor, points, length }`,
  sent by contest_host where it scored airs and grinds as Score (the port scores them the same way, test
  `airs_and_grinds_score_their_gated_points`). The driver posts them as run_round.aircompleted (@24-141: the variant's
  Trick.GetCompletedAir* measure from `ContestAnswers.air`, then the boundary and spot volume gates, then UpdateScore) and
  grindcompleted (@21-49: GrindLength, the boundary gate, UpdateScore). Both handlers compare the message's Wipedout with
  0.0 (aircompleted@13-15, grindcompleted@10-12: EQ with a number, so a boolean false would end the handler), so the
  driver posts Wipedout 0.0. The host gates the move first; a gated air reaches the graph as a zero air and a gated grind
  as length 0.
- Run type 5 (street_dwtn_01 round 3): eRunType names 1 SoloRun, 2 SoloRunCycle, 3 TimedRunSingle, 4 TimedRunMulti
  (enums.json); 5 has no name. Every RunType test in contest_shared is an EQ with a named value (setup_code closure
  @528-535 / @675-682, setup_round@362-369, run_round.timerexpired@9 / @50, triggerentercollision@210 / @217 / @317 /
  @358, wipeoutover@66 / @73), so a type 5 round runs as a normal round on the graph, as the port's `params` already
  does. No port change.
- TimedRunSingle (vert_univ_04): the driver posts the host's PathEnd as triggerentercollision with VolumeID =
  CurRound.PathEndVolume; @358-366 sends the local player's round to end_round (the port's PathEnd). The round timer
  running out zeroes the player's score (timerexpired@45-55), as the port does.
- Port change, found on vert_indu_03 (its round 2 spot volume is its RoundBoundary,
  `vert_indu_03_round02_challengeboundary_01`, so leaving the spot volume is leaving the boundary): a competitor out of
  the round boundary for AudioOutOfBoundsWarningTime + 3 s (run_round.triggerexitcollision@11-26 arms
  Competitor.outOfBoundsTimerID) goes back to the round's start (timerexpired@481-500, RepositionAI(id, StartLocation,
  id, false, 0.0)); coming back in first removes the timer (triggerentercollision@13-29). The graph sent
  TeleportToStart in run_round where the port sent nothing. Now: `Round::out_of_bounds_reposition` (from the row's
  AudioOutOfBoundsWarningTime + 3, a mod's row value wins), the event `Boundary { competitor, inside }` (contest_host
  sends it where it moves its own boundary gate), the command `Reposition { competitor }` (test
  `a_competitor_out_of_bounds_too_long_goes_back_to_the_start`). The translation maps the five-argument RepositionAI in
  run_round to Reposition (the SoloRun next run @419-427 passes three and stays TeleportToStart). The driver posts
  Boundary as triggerexit / entercollision with CurRound.RoundBoundary, except when that volume is one of the round's
  spot volumes (its SpotVolume event already carries it). contest_host carries out the player's Reposition (slot 0 of the
  round start, as setup_round), and a rider's (`ContestAi::reposition`: back on its own slot of the round start, on the
  line chosen from there as at setup_round, still riding if it was; logged SKATE_CONTEST ... back to its start slot).
  The call's last two arguments are RepositionAI's camera-slot flag and fade time (8284A950 -> 82D54C90, b987 [code]):
  false posts no camera slot event, and a 0.0 fade is under the queue threshold 82063A48 = 0.001 (dumped, avoid
  research 1112), so the move is immediate, as ours. The other skaters count as
  crowding for the line choice where they ride at that moment (8246C230; since 2026-12-30).
- Step diff scenarios: the air and grind rounds score airs / grinds (a lower one, then a higher one for the player, so
  UpdateScore runs twice); on a loss in a round with its own boundary, rider 1 leaves it for good and the player leaves
  and comes back 2 s later; on a win the player reaches a TimedRunSingle path end.
- `port_only` now keeps: team rows, SoloRunCycle (2) and TimedRunMulti (4) rounds (the start locator cycle and the
  restart volumes, not translated), Speed rounds (its handler is not ported in the host) and demos.
- Results: the step diff and the live driver test run 13 rows (street_dwtn_01, street_dwtn_03, street_mmcp_01,
  street_univ_01, street_univ_03, vert_dwtn_03, vert_indu_01, vert_indu_03, vert_mmcp_01, vert_skp5_01, vert_univ_01,
  vert_univ_03, vert_univ_04), five policies each, no VM error. The only differences are the pins: end_round's Scores
  ("tick [results_screen]", and "PathEnd [results_screen]" for vert_univ_04's path end, the same missing leaderboard
  call) and the abandon's RoundStop.
- The player's out of bounds return happens once: the graph's Reposition (3 s into the static) waits until the static
  is full, as in retail play (see "Out-of-bounds static").
- Still on the port: the team rows, demo_indu_01 (demo), vert_ind_01 and street_dwtn_04 (no exported rider lines),
  street_dtwn_01 (no StateGraph). No disc row is held back by Speed, SoloRunCycle or TimedRunMulti alone (street_dwtn_02,
  the only TimedRunMulti row, is a team row).
- Settled (2026-12-27): ContestElimination is set on no disc row, not even the framework (a scan of every challenge
  vault on the disc for its field hash 12DE530DF32DB035 finds none; Include321 shows up on the 12 race rows, so the
  scan works), so end_challenge@26-38 never runs in retail and the port needs no elimination.
- Demo pros (2026-12-27): demo_indu_01's one round sets UseDemoSponsorCompetitors (exported as the round's
  `demo_sponsors`, true only there). With it setup_round@380-389 turns the AI on, so the row's pros (puig_contests,
  carroll_contests) ride the round's 14 lines from the start locator; wait_for_assetload@4-39 spawns them for any demo.
  The standings are skipped for a demo (setup_round@844), so the host's run still scores the player alone
  (`params`: no AI scores) and `rider_rows` gives the pros only when a round sets the flag. The row now runs on the
  graph (`port_only` keeps only a demo without sponsor riders). Test
  `a_demo_with_sponsor_riders_rides_its_pros_and_scores_only_the_player`.
- Bail restarts (2026-12-27) [code, contest_shared]: setup_round@192-218 sets each competitor's restartAtStart: a
  rider's from RestartOnWipeout or a RestartLastChanceVolume on the round, the player's from the volume alone. A bail
  with it set puts the competitor back at the start when the bail ends (wipeoutover@48-122: slot startLocator on
  SoloRunCycle / TimedRunMulti rounds, else the locator). Only entering one's own last chance volume
  (triggerentercollision@384-394, `RestartLastChanceVolume[startLocator]`) and then landing a line
  (sequencecomplete@404-426) clears it. Retail's array read is `(int)key - 1` (82D9EF00, `value::array_key`), so the
  player's slot 0 reads nil and never hits a volume: in a round with any last chance volume every player bail goes
  back to the start, the whole round, and the last chance speech (AudioRestartLastChanceBail / Complete) never plays
  for the player. On the disc no round has one: the 26 challenge vaults that carry the field hold it only on the
  round template row (key 093FCE81F52B2FB1, parent 316A03931530B5E6) as an empty array (header 0000 0000, capacity 0;
  a filled SpotVolumes array reads 0001 0001), so in retail a contest bail never puts the player back, and the
  refreshed export has no round with `restart_volumes`. The path stays for mods (a round with restart volumes). Export: per round `restart_volumes` (in slot order,
  null where a shape does not resolve), `restart_on_wipeout`, speech `restart_last_chance_complete` /
  `restart_last_chance_bail`. Ours: contest_host feeds `Wipeout` on the fall (physical state 300) and `WipeoutOver`
  when the career host closes the bail (`bails_closed`); the run answers `Reposition { competitor: 0 }` in a
  restart round (`Round::restart_on_bail`), the graph driver maps the player's RepositionAI from wipeoutover to the
  same command. Tests `a_bail_puts_the_player_back_at_the_start_only_in_restart_rounds` and the step diff (a bail on
  the Lose policy). Riders' restarts (setup_round @228-252 [data, the decoded graph]): only a round with
  RestartOnWipeout and a nonempty RestartLastChanceVolume calls AI.SetAIRespawnBehaviour(true, StartLocation)
  ("Respawning AI at start locator"); every other round calls SetAIRespawnBehaviour(false) ("Respawning AI on path").
  No disc round has restart volumes, so retail always takes the path branch. Ours: a bailed rider is placed again on
  its own line's node after the respawn delay (`living_world/npc_sim.rs` NPC_SKATER_RESPAWN), the path branch
  [inferred: that false keeps the default respawner; the native is not read]. The start-locator branch (a mod round
  with RestartOnWipeout and restart volumes): when a rider's respawn is done (NpcSkaterEvent::Respawned), the contest
  host puts it back on its own start slot (`ContestAi::reposition`, logged SKATE_CONTEST ... respawned at its start
  slot) [inferred: where SetAIRespawnBehaviour(true)'s respawner places a rider, slot or locator, is not read]. NOT
  RETAIL YET: Best_Line's EndLine on wipeoutover. run_round.wipeoutover @33-43 [data, decoded 2026-12-29]: in a Best_Line round, any competitor's
  bail end calls EndLine, which banks the line (PointsEarned = curLineScore, UpdateScore; for the local player
  HUD2.DPOSetParams with the round score and SetVolumeHighlight(1)), then resets it (curLineVol 1, curLineScore 0):
  a bail ends the line but keeps its points. No disc round uses Best_Line (the export's variants are 0, 1, 2, 7, 9,
  11, 15), so this only matters for mod rounds.
- TimedRunMulti (2026-12-27): only street_dwtn_02 round 2 uses it, and only street_indu_02 and vert_univ_04 have a
  PathEndVolume on the disc (scan), so that round never cycles start slots (triggerentercollision@195-239) and its bail
  put back lands on slot 0: it is a normal round for the port, and `port_only` no longer holds a TimedRunMulti round
  without a path end.
- Left: a rider's out of bounds
  reposition in contest_ai_host; the graph's other boundary messages (AIOutOfBoundsVolumes @398-430, wipeoutover) have
  no host event; whether AudioOutOfBoundsWarningTime can be missing on a row (the graph adds 3 to it unguarded, @23-24):
  not checked.

Fifth pass (2026-12-27): team rows.
- Single player teams on the graph: setup_code@38-53 sets TeamsEnabled from the row's Teams flag (offline it never asks
  Online.IsTeamChallenge), @102-108 sets NumCompetitors = Competitors.Count * 2 (the host's joined teammates and
  fill-ins plus the listed riders, `contest_host::rider_rows`), @432-478 puts competitors 1 .. N/2 on team 1 and the
  rest on team 2 with Online.SetTeam (Online.GetTeam is read only on the online path @530-535). The port's `team_of`
  is the same split. Team names (@341-431) as before.
- Port change (test `a_team_rows_first_countdown_waits_for_the_team_banner` in `contest_run.rs`): on a team row's
  round 1, countdown.stateenter shows HUD2.ShowTeamCentralMessage (@6-24) and starts TeamIntroductionTimerID with the
  row's TeamIntroductionDelay (@25-29), skipping the HUD countdown (@30 goto 103); the Countdown music still plays
  (@187); countdown.timerexpired@0-13 starts the HUD countdown when that timer ends. The port sent the HUD countdown at
  once. Now: `Command::TeamBanner { ticks }`, then StartCountdownHud after `Params::team_intro_delay` (default 3 s, the
  only TeamIntroductionDelay value in the challenge table, framework row D7EDBD362D7D2152 of class 46A56ADDF284C381).
  contest_host shows the team banner and plays the round start speech on TeamBanner (the speech @110-180 runs in
  countdown.stateenter, so on round 1 of a team row it comes with the banner, not 3 s later with the HUD countdown).
  The translation maps the countdown's ShowTeamCentralMessage to TeamBanner, its ticks from what is left of the graph's
  TeamIntroductionTimerID.
- `port_only` no longer holds team rows. Eight team rows move to the graph: street_indu_01, street_indu_02,
  street_indu_03 (Goofy vs Regular), street_univ_02, vert_dwtn_01, vert_dwtn_02, vert_indu_02, vert_univ_02. The step
  diff and the live driver test now run 21 rows, five policies each; the only differences are the existing pins
  (end_round's Scores, the abandon's RoundStop), the same on the team rows (the graph's end_round gives the team point
  @142-218 with no leaderboard call). The win policy's player score is now above the other team's sum (it tied on
  three-rider team rows, so the team win path was not reached before).
- Still on the port: street_dwtn_02 (team row with a TimedRunMulti round), demo_indu_01, vert_ind_01, street_dwtn_04,
  street_dtwn_01 (reasons above).
- TeamIntroductionDelay is exported as `team_intro_delay` (the port's 3 s default is the disc's only value).
  Left: the end options' and results' team calls (Results.SetWinningTeam, the team leaderboard values) are graph
  extras, the host keeps building the team screens from the port's state (it runs alongside); no in-game check of a team row on the graph yet.

### Races on the retail graph (2026-12-27)

With Graph Challenges on, single player races run on retail's `race_shared` (its parent `race_based` has no states)
through `RaceDriver` (`challenge_graph_races.rs`), the contests' pattern: the port (`race_run.rs`) runs alongside on
the same events and answers the host's queries, only the graph's commands reach the game, a VM error hands the run to
the port, `SKATE_GRAPH_RACE` logs the first difference and why a row stays on the port, the start line logs `graph=`.
The racers' riding stays the host's race AI (`race_ai_host`).

What the host answers: the shared tables plus the contest table, Challenge.GetGameMode SinglePlayer, competitor ids
the player 0 and the racers 1.. (setup_code@359-371), Race.GetEstimatedTimeToFinish from the tracker's ETA (race.rs,
set every update), real count-up heat timers (ChallengeTimer.AddCountupTimer / GetCountupTime / PauseTimer /
RemoveCountupTimer: run_heat.stateenter@71 and the finish @324 read the race time from them),
ChallengeStatus.GetHighScore the stored best. FollowTheLeader.* answer 0 (FollowMe races only; no disc race row has
that type). The flow before the countdown (nis_overview, wait_for_assetload, dynamic_character_nis, setup_challenge,
setup_heat's 0.5 s fade timer, the teleports, the 0.01 s TeleportDone timer) folds into the port's start step.

Translation: AI.RepositionAI of the player -> TeleportToStart, Race.ResetRaceStats / StartRaceStats / StopRaceStats ->
RaceReset / RaceStart / RaceStop, the player's Race.SetPlayerProgress / FinishPlayer -> RaceSetProgress /
RaceFinishPlayer, ShowCentralMessage ID_RACE_FINISHED / ID_MISSION_CHALLENGE_FAILED -> RaceFinishedMessage /
TimeUpMessage, HUD2.StartCountdown / StartTimer, PlayMusic -> MusicTrigger, DPOSetParams -> the two DPOs, HUD2.Show of
the leaderboard, DPO, Owned it and Killed it components, Map.AddRaceCheckPoint / AddRaceFinish -> ShowGates (one per
leg), RemoveByType in cleanup_heat -> RemoveGates, the killed it effect, ShowChallengeFailedMessage -> Banner(Failed),
SetHighScore -> SetBestTime, Pause.Disable / Enable -> PauseMenu(true / false), OpenContinueRetryDialog (or the outro
NIS in outro_nis) -> Results, CompleteChallenge -> Complete. The player's split volume goes in as the graph's own
CurrentHeatData.Legs[leg].SplitTimeTriggers[i]; an opponent's finish as its remaining splits in order.

Port changes, each from the graph (test `commands_follow_the_retail_race_graph_order` in `race_run.rs`):
- setup_heat: Leaderboard and the DPOs first (setup_heat.stateenter@386-440), then TeleportToStart (timerexpired@24)
  and RaceReset (@50).
- countdown: the gates (countdown.stateenter@326) before the Countdown music, which plays only with Include321
  (@396-424; without it the state goes to run_heat at @433 with no music).
- run_heat: RaceStart (@33) and the heat timer before the Start music (@171).
- the finish: no RaceFinishedMessage in single player (triggerentercollision@222-224 jumps past the
  ID_RACE_FINISHED block @225-284 when V.SinglePlayer), then RaceFinishPlayer (@357); a leg end sends
  RaceSetProgress(next leg, 0) (@792) before the next leg's gates.
- the time limit with AI racers: every AI racer gets a plain TimeLimit timer (run_heat.stateenter@133), the player the
  warning timer then the HUD timer (@108, timerexpired@22), so the AI timer runs out one tick first; in single player
  its expiry ends the heat with no ID_MISSION_CHALLENGE_FAILED (timerexpired@44-55 "ignored", @227-244). The port's
  `ai_limit` does the same; TimeUpMessage stays for a race without AI racers (@83-92).
- Include321: the heat's Bool (field 2A51CAADDA1E26F7, stored false on all 14 disc heats) decides the 3-2-1
  (countdown.stateenter@396; false goes to run_heat @433 with no CountdownDelay, Countdown music or countdown speech).
  `challenges.py` exports it as `heats[].include_321`, `race_host::params` reads it (absent: true, so older installs
  and mods keep the countdown). Checked the table's Bool decode against a known value: the Teams Bool
  (68341E15DD55A179) reads 01 on exactly the team rows (race_dwtn_03, race_indu_01, race_univ_02, race_univ_03,
  race_dwtn_03_ol) and 00 on race_indu_02 / race_indu_03. Until the next Refresh Game Files the installed
  challenges.json has no field, so the port runs the countdown and the graph does not (the driver logs the difference
  once and plays the graph's commands).
- end_heat: the Win / Lose music (@305 / @313; race_host no longer adds it at the results), RaceStop (@369) and the
  pause menu off (@563), then the killed_it banners.
- cleanup_heat.timerexpired@8-32 hides the Owned it / Killed it banner before build_results.
- outro_nis: the pause menu back on (@2) before the dialog (@56); Continue and Abandon only complete.

Stays on the port (`port_only`): race types other than 0 (FollowMe / TrickForTime paths), rows with more than one heat,
and mod-overridden rows.

Team rows (2026-12-27): race_dwtn_03, race_indu_01, race_univ_02 and race_univ_03 run on the graph. setup_code@91-102
sets NumCompetitors = Competitors.Count * 2 on a team row (the host's joined teammates plus the listed racers; the
step diff now takes the graph's count), the single player team split follows (@224-257). Port changes, each from the
graph (tests in `race_run.rs`):
- countdown.stateenter@373-405: the team banner (HUD2.ShowTeamCentralMessage, @379-393) shows only online: @376-378
  jumps past it when SinglePlayer is true, so offline team races show no banner. With TeamsEnabled and Include321 the
  TeamIntroductionDelay timer (@398-405) runs before the CountdownDelay (timerexpired@7-16), then the HUD countdown
  (`Params::team_intro_delay`, 3 s, the table's only value) (`a_team_race_waits_for_the_team_intro_without_a_banner`).
  All 14 disc heats have Include321 false, so on the disc a team heat goes straight to run_heat. The translation maps
  ShowTeamCentralMessage (its only call in race_shared) to TeamBanner, for online play; race_host only logs it. The race
  rows' CentralMessageHALIDTeamIndication is not exported.
- end_heat: the Win / Lose music (@293-313) follows ChallengeResult as the player's own place sets it (PlaceHigherToWin,
  @214-244), before the team points (@370-542); the team rank only decides killed_it later (@577-603 is the online
  path). The port played Win when the player's team led; now a player behind a teammate gets the Lose music while the
  team still owns or kills it (`a_team_heat_is_won_by_the_team_with_more_points`).
- `retail_race_graph_against_the_port_step_by_step` pins the ten hosted rows.

Tests: `challenge_graph_races_diff.rs` `retail_race_graph_against_the_port_step_by_step` runs the hosted rows
race_dwtn_01, race_dwtn_02, race_indu_02, race_indu_03, race_univ_01 and race_univ_04 (since the team pass also the four
team rows) through five policies each (a
win, a loss behind an AI racer, a time up, a loss then a retry and a win, an abandon mid run), every step compared to
the end (both sides reach complete), with no differences left; the port takes Include321 from the graph's
CurrentHeatData. `live_race_driver_falls_back_to_the_port_on_a_graph_error` removes Race.StartRaceStats from the run's
own native table (the contests' way; removing it from the loaded data did nothing, as the race table registers it
again). Run 2026-12-27: skate-core `challenges::` 223 passed, skate-game filter (challenge_graph, challenges::,
activity, tutorial, film, ftl, photo, one_up, contest, race, hud_challenge, living_world::opt_ins, modding::, ignored
included) 248 passed, `test_challenges` 21 passed.

Open: gates (GateVolume triggers, Time_Bonus, ID_RACE_GATES_COMPLETED), RaceTerminateVolumes, MusicPace triggers and
KnockoutPerLeg are graph paths the port has no event for (the driver posts only split volumes); the AI racers' time
limit timer gets their leg end and gate time bonuses in the graph (triggerentercollision@694-749 / @1411-1434), the
port's `ai_limit` does not; no in-game check yet, and the in-game Include321 needs the next Refresh Game Files. Team
rows (2026-12-27): 8256D4F0 runs for every row whose Teams flag (0x68341E15DD55A179) is set, and a scan of the disc's
challenge bank finds it true on race_dwtn_03, race_dwtn_03_ol, race_indu_01, race_univ_02, race_univ_03 and the nine
team contests (false on race_indu_02 / 03, street_dtwn_01), so team races fill the player's slots like contests: a
joined career teammate, else ambient_skater_01 / _02 (`race_host::rider_rows` with `contest_host::FILL_INS`, test
`a_team_race_fills_empty_team_slots_with_the_ambient_skaters`). The host's count now matches the graph's without
career teammates. TeamIntroductionDelay is exported per race and contest (`team_intro_delay`, from the framework
default when the row has none), mod-overridable, else the runs' 3 s. The team race's banner text is not exported.

## Change: the sign-up (`challenges.rs` `sign_up`)

Retail (research b842 / b843, corrected by b848 / b849): the challenge system shows a challenge's sign-up inside the
`GlobalActivateRadius` sphere (10 m for own the spot) around its `Location` locator. The "signup" HUD element's mode
picks the action overlay (`hud2/actionoverlay2`) state (82665E88): mode 0 (challenge sign-up) with one challenge of
`eChallengeTypes` 9 (own the spot; the family row's `ChallengeType` is 9) gives the OTS state 5 (its `ots_intro`,
"Activate Spot"), any other challenge list the Challenge state 1 ("Sign up", the title, the `DPad_Up_hud` glyph);
mode 1 is not a challenge: it is the grabbed object's actions (HUD `UpdateObjectGrabbing`, 82773788; its press
826660F0 plays `sp_upright_object` and posts 0x905C8249 = `cMsgUprightDMO`), shown as state 4; mode 2 the teleporter
(state 2, then a confirm popup). The challenge element is the SignUpManager's (82D52758, HUD
`cChallengeSignUpManager-DPadUp`): its list is the challenges whose 10 m sphere holds the player (82D53B38); the
D-pad Up press (826660F0 mode 0 -> 82D52D68) signs up with no popup and no sound, and an own the spot then starts
(82D52B60). Research b850.
- Not ported: several challenges in range (retail lists up to 4 in a pick popup; ours takes the nearest, own the
  spot spheres do not overlap on the disc maps), the Disabled state (mode 3, a listener refusing), the 15-frame
  re-press delay, the sign-up lock message 0x7949DAC1 (name unresolved).
- Ours: with no run going and gameplay up, the nearest challenge whose sphere holds the skater's feet shows the
  prompt: `PopupMods.signup_state` (`sign_up_state`: 5 for own the spot, else 1) and its title (text id) for the
  stage, which sends the overlay `SetScreenState`; teleporters now send their state 2 the same way and keep the overlay when both apply. D-pad Up
  (not with the session marker modifier) writes `ChallengeSignUp { body, challenge }` (a serializable message; the
  authority starts the run), which starts it as `SKATE_CHALLENGE` does. Without the stage, a text line shows.
- Order: the sign-up runs after the teleporter prompt and before the menu stage (`MenuStageSet`), so the stage reads
  one frame's final prompt.
- `--verify` runs: `SKATE_VERIFY_CHALLENGE=<id>` places the skater at the challenge's locator and presses for them
  once the prompt has shown 30 frames.
- Several challenges in range (research b851, checked in 826660F0): retail lists every challenge whose sphere
  holds the player, create-a-spot (eChallengeTypes 35) last in query order and the others before them in reverse
  order (82D29C38). The overlay then shows the Challenge state 1 with `ID_SIGNUP_MULTIPLIESIGNUP_SIGNUPHUD`
  ("Multiple Challenges", 82665DA0), and D-pad Up opens a popup (82D0A8D0): that title, an empty body (`#`), up to 4
  entries labeled by each challenge's Title id (create-a-spot: `#CreateASpot Needs A Name!`), cancelable; a pick
  signs up for that challenge (82D52D68, no second confirm), B starts nothing; no sound on the press path.
- The prompt's show and the re-press delay (research b854, checked in Ghidra): the prompt component's show
  (82665CD0) plays the fe sound `object_r1_options` (hash 0xFD2DC6E9E25D123D) every time the prompt appears, any
  prompt kind (the component is shared, so the teleporter prompt too), and sets a 15-tick delay (+0x7C) during which a
  press is ignored; hide (82665D48) clears it. Ours: the menu stage plays the sound when a sign-up state appears
  (`SIGNUP_SHOW_SOUND`), and `REPRESS_DELAY_SECONDS` (15 at 30 a second) holds the challenge press. Not ported:
  retail's early press also blocks further presses until an input bit 0x10000 arrives (probably the release; not
  traced), the teleporter prompt's delay, and the Disabled state (mode 3, overlay state 6, `ID_MESSAGE_PLEASE_WAIT`,
  D-pad Up does nothing): the gate 82D53058 asks registered listeners (research b856, not yet checked):
  16 challenge-system managers, 10 of which always say yes (the teleport manager too); the vetoes are the
  presentation director (a challenge presentation playing or queued), the Hall of Meat manager (two skater flags),
  BEManager (a screen layer, a central HUD flag and two globals), the living world manager (an unidentified world
  system), a game mode sub-object and probably the progression manager (a queued progression event). None checks a
  running challenge, air / off board, online or the replay. A port: a veto list where systems (and mods, through
  `sdk.challenges`) register "not now" answers by stable id, plus the separate show / hide owner hook.
  Ours: `in_sign_up` returns that list (query order = the exported list order, since retail's sphere slot order is not
  traced), `pick_popup` builds the request as an engine popup (`engine:challenge.pick`), and the pick is resolved by
  the challenge id offered at that entry (retail reads its live list by index, which could change while the popup is
  open). Without the menu stage the first entry starts. None of the 16 exported own the spots overlap (nearest pair
  over 40 m apart), so this matters for other families and mod challenges.

## Change: the challenge HUD in play (`hud_challenge.rs`, `scoring_hud.rs`)

Retail (research b844 / b845): the HUD component movies only read. Their `HUDComponents.*` natives return fields of
named HUD elements (`timer`, `dpo`, `objective`) that the graph's HUD2 bindings write; each element sends its movie
SetState 1 when it shows and 2 when it hides (vtable +0x34 / +0x38), and its update state on refresh.
- `ChallengeHudState` (a serializable resource: shown components, timer text and color flag, two DPO slots,
  objective rows) is what the elements hold. challenges.rs writes it from the run's commands: `ShowHud`,
  `StartTimerHud` (shows the timer), `UpdateHud` (DPO 0 = score / target titled `ID_COMMON_TARGET`, DPO 1 = score /
  personal best titled `ID_DPO_PERSONALBEST`, objective row 0 = `ID_CHALLENGE_OBJECTIVE_BEAT_OWNSPOT` /
  `_BEAT_KILLSPOT` / `_BEAT_PERSONALSCORE`), and the new personal best central message
  (`ID_LEADERBOARD_NEW_PERSONAL_BEST`, green). The end of a run or a map change clears it.
- The timer element (82663940): the out-of-bounds countdown's remaining time rounded up, at least 0, `MM:SS` from a
  minute up and two-digit seconds below (`DurationFormat::text`); the color flag drops to 0 (red) under 10 s (0x821963E4); under 10 s each new
  second sends SetState 4 (flash) and plays the `timer_end` front-end sound (event 0xAABBE111A2855FF0 =
  hash64("timer_end"), research b848), rising back sends 5.
- `hud_challenge::Runtime` runs each movie on its own APT VM (like the central HUD) and answers its natives from the
  state: `Timer_GetData`, `DPO_GetParams` (5 items per DPO) / `DPO_IsUsingTwoDPOs`, the `Objective_*` set (own the
  spot has no activity line), `FELanguage`, `Mission.IsInSkateParkTutorial`, `Audio.PlaySound` (front-end sounds,
  e.g. the banners' `challenge_ots` / `killedit_intro`), `Render.SetEffect`, `Mission.SetKilledItShakeActivation`
  (recorded; the shake is not ported). `sync` turns a state change into the movie's SetState: show -> 1 then its
  refresh state (objective: 100 first), hide -> 2, a change of what it reads while shown -> its refresh state
  (timer / dpo / objective 3).
- The scoring HUD loads every installed one (optional, like the minimap), resets them per map, syncs and updates
  them each frame and draws a shown movie, and a hidden one for 2 s of outro, between the minimap and the central
  messages.
- The personal best message is green: `HUD2.eMessageColour` is White 0, Red 1, Green 2 (registered by 8284DC78,
  research b847), and the color goes through 82850618 as the style, so style 2 (the movie's celebratory style).
- Leaving the boundary shows the challenge's `CentralMessageHALIDReturnToChallengeArea` (own the spot:
  `ID_CHALLENGE_MODIFIEDCENTRALMESSAGE_OTS_LEFTAREA`, "Deactivating Spot in", with the 5 s timer beside it). Retail
  hashes the id at run time with the language label hash (x33 from 0xFFFFFFFF, 826640F0) and shows it in the
  modified message slot (`ShowModifiedCentralMessage` 82850770: a second slot beside the normal message, screen
  event 10, hidden after 6 s by event 11).
- The modified slot (research b852, `hud_central.rs`): `CentralMessage::modified` shows it with screen event 10, its
  own 6 s timer hides it with 11, and `Central_GetModifiedMessageData` answers text, style, 0, 0. The movie's
  `mcModifiedMessage` clip places it (lower and smaller than the normal one, no sound, gone at once on hide) and, like
  every style 0 / 1 message, plays the green banner's outro. Own the spot never clears it early: returning to the
  area leaves it up its 6 s. Not ported: ClearModifiedCentralMessage (event 88; nothing in own the spot calls it).
- The refresh cadence (2026-11-21) [code 82663B60, b845]: the element's tick counter (+0x34) runs the update every
  5th tick, so the text, the flash and the `timer_end` sound move on that beat. Ours (`hud_challenge::TimerTicks`):
  the shown timer keeps the text it read last and re-reads every 5/30 s of game time (the HUD tick at the
  console's 30 Hz [inferred]); a show reads at once. Test `the_timer_rereads_every_fifth_tick_at_any_frame_rate`.

## Change: the records kept across sessions (`challenge_records.rs`)

Retail (research b846): the career save's `Observatory::ChallengeStatusData` (v3; writer 82C1CF98, reader 82C1D260)
keeps per challenge the Owned and Killed key lists (exclusive, upgrade only, 82C1D878; Abandoned never stored) and a
key -> f32 high score map (`GetHighScore` 827D0F98 gives 0 with no entry; `SetHighScore` 827D1108 writes as told,
the graph compares first); `cChallengeDiscoveryManager` (v1) keeps key -> status (NotDiscovered 0, Discovered 1, set
by the engine when the player comes near, 8255BD38; SeenIntro 2, set by the graph). Keys are a 64-bit hash of the
challenge name.
- Ours: `settings/challenges.json` beside the install (`skate3rust.challenge-records` v1), keyed by our challenge
  id string: `completion` ("owned" / "killed"), `high_score`, `discovery`. Loaded with the challenges; the run starts
  with the saved high score and skips the intro when SeenIntro; `SetHighScore`, `MarkIntroSeen`, the completion and a
  first discovery (entering the challenge's boundary volume, as retail's 8255BD38 does on cMsgTriggerEnterCollision;
  research b850: every challenge boundary on the map is armed for it)
  change it, and each change saves at once on a short-lived thread (atomic `.part` then rename, like
  `career-stats.json`). A missing or bad file loads as no records.
- Mods: string ids, so a mod's challenges keep their own records; records of challenges not loaded (a disabled mod)
  stay in the file. Multiplayer: records are per player; the authority applies completions, each client saves its
  own player's.
- Not ported: the active / ever activated / flagged lists (+0x04 / +0x60 / +0x34; their readers are not traced), the
  progression unlock counts (82C1C698 / 82C1CA48).

## Change: the Challenges opt-in (`living_world/opt_ins.rs`)

The challenges are on by default on hails-additions (2026-11-20; off before): a **Career and Challenges** row in the
Graphics overlay's Opt-Ins turns them off (saved with the other opt-ins; a choice saved earlier stays), and for one
run `SKATE_CHALLENGES=0` turns them off and `SKATE_CHALLENGES=1` on (`SKATE_CHALLENGE=<id>` and
`SKATE_VERIFY_CHALLENGE=<id>` turn it on too). While it is off nothing arms, no prompt shows and nothing is
discovered or saved; switching it on arms the map again. Switched off during a contest, race, film, one up, activity, Hall of Meat run or tutorial, it takes effect when
that challenge ends or is quit (`challenges::opted_in`); an own the spot run is dropped at once. The session log shows
`OPT_IN_CHANGED challenges ...` like the other opt-ins. Not retail: an opt-in of ours.

<a id="mod-entry"></a>

## Change: the mod entry (`modding/challenges.rs`, `sdk.challenges`)

Lua SDK API 2, capability `challenges` 1 (reference: `sdk/ENGINE_API.md` "Challenges"): the map's challenges with
their saved records, the run going, `start` (the same sign-up message the D-pad press sends), `abort` (retail's
Abandon event), `set_enabled` (hides a challenge's sign-up and discovery) and `configure` (per-mod overrides of the
setup values: owned / killed points, out of bounds time, the owned / killed banner times; applied at the next start in
mod id order). Events: discovered, started, personal best, ended. Every hide and override belongs to one mod and goes
when it stops. Multiplayer: the commands act on the local player's challenge; records stay per player.

**A mod's own challenges (2026-11-20, ours).** `sdk.challenges.add(id, definition)` (capability `challenge_add`) builds an own the spot row as setup writes them (family `own_the_spots`, type 9): the boundary, spot and scoring boxes (center, full size, a turn about the up axis) as challenge trigger volumes, the start and sign-up places, the radii (10 / 100 m) and the points (1000 / 1500) and out of bounds time (5 s) by default, the title as the poster and HUD text; its id is `mod:<mod>/<id>`. It joins the list of its map (the loaded one by default) with its boundary armed at once, so it is discovered, signed up for, run, scored and saved like a disc challenge; `sdk.challenges.remove(id)` or the mod stopping takes it out with its volumes (a run of it is aborted), and it survives the first map's load (`arm` keeps the mods' rows). Test `a_mods_own_challenge_joins_the_map_and_goes_with_the_mod`; the VM checks the definition. Desktop run 2026-11-20 22:49 (hails-local 6cde4d6d, DownTown, dev mod `mods/challenge-test`, settings backed up and hash-checked after): the challenge was added at the start, joined the map's list and its sign-up prompt showed at once; `sdk.challenges.start` was refused (the VM's id check), fixed in 14926bbc (`valid_challenge_id`). Rerun 2026-11-20 23:09 (hails-local f9e2d0d9): listed (family own_the_spots, 200 / 400), started from the mod (HUD target 200, BeatOwnSpot), teleported to its start, its boundary volume entered; settings hash-checked after. Not there yet: the other families (races, contests, films) as mod rows, and a mod's own objective rows.

**Peds and cars in a mod's challenge (2026-12-30, ours).** `living_world` in the definition (capability `challenge_add` 2, at
most 32 entries) holds the disc rows' operations in order: `{operation = "clear_all"}` (0), `{operation = "clear", area = box}` (1)
and `{operation = "close", area = box}` (2). They run like a disc row's: see
[A challenge start clears peds and cars](26g-living-world-ped-interactions.md#a-challenge-start-clears-peds-and-cars).

## Decision: objectives as data, not Lua

Retail keeps each objective's completion condition as a small Lua predicate (`ObjectiveDefinition`, 1,606 rows, 681
distinct scripts; research b860) calling a native objective API (research b864, b863, b865). The port does not run
retail Lua: setup translates each predicate into a data expression the Rust objective runtime evaluates against the
same API, as the challenge state graphs are rewritten in Rust (decided 2026-11-06). Mods write objectives in the same
data form.

The group runtime (`crates/skate-core/src/challenges/objectives.rs`): objective states (inactive 1, armed 2, active 4,
complete 8, failed 0x10), activation modes 0 / volume (2, 3) / wipeout (4) / sequence (5), the records conditions
read (entered volumes since activation, refilled with the volumes the player is in; entered this sequence; tricks done
while active; session marker used / set, cleared by the next group tick after its evaluation pass, research
b894; 32 entries each, oldest dropped), the
`ObjectiveTriggers` mask byte per message (b864) with the second pass (byte 4) after a completion, the per-sequence
and per-wipeout resets, Flow (activate / deactivate / reset / status) and Reset (reset all / fail all). The condition
is a callback; play passes the translated predicate form (research b867). The translated form
(`crates/skate-core/src/challenges/predicate.rs`, research b867): values (nil, boolean, number, string, list),
expressions and statements for the subset the 3,795 parseable retail scripts use (if chains, locals, `vars`, globals,
and / or returning operands with short-circuit, comparisons and + / -, numeric for, API calls by resolved index),
evaluated with Lua 5.1 semantics on 32-bit float numbers (retail's Lua build, research b869); an error, a non-boolean
or no result gives the condition's default (completion conditions true, PointsValid / failure / hint false, set by
kind in 82C726E8), and writes made before an error stay. So a completion script with a retail syntax error or the
`DidSpecificTrickgroup` typo completes on its first evaluation, as in retail. `InitVar` is retail's `InitVars` prelude (one line of Lua in the XEX: set the field only when it is nil;
research b871). An objective's `vars` survive Flow.ResetObjective and are cleared only on the group's restart paths
(82C6F430 / 82C6D460) and teardown.

The translator (`tools/asset_pipeline/objective_lua.py`, tests `test_objective_lua.py` on synthetic scripts only):
a tokenizer and recursive-descent parser for the subset, emitting a versioned JSON tree (`skate3rust.objective-program`
v1) with names kept as strings for the game to resolve; `InitVars(vars, "name", value)` becomes `init_var`; known enum
paths become numbers (b869 values), others stay named; a syntax error becomes a program that errors when run (retail
never compiles it and returns the default). Checked locally against the user's bank (counts only, nothing kept): 1,712
of the 1,714 completion texts translate, 1 is empty, and the one failure is `hom_indu_05_0`, a real retail syntax error.
The export writes each challenge's `objectives` ({owned, killed}: per objective row its key and translated
`condition`; `objective_programs`, test in `test_challenges.py`), plus each objective's `points_valid` program (field
hash64("PointsValid"), inherited from the family rows and read from the bank the defining row came from; absent =
retail's default false). The loader `crates/skate-data/src/objective_program.rs` turns a program into the evaluator's
form, interning API, `vars` and global names (tests). The export also writes each row's `triggers` (tObjectiveTriggers
bytes 0..13) and `activation` (eTriggerActivationMode), inherited.

In play (`crates/skate-game/src/challenge_objectives.rs`): a running own the spot builds its objective group from the
owned rows (activation, trigger bytes, completion and PointsValid programs) and evaluates them through the objective
API (`crates/skate-core/src/challenges/api.rs`: EnteredVolume, IsSequenceNewlyCompletePoints,
GetGroupAccumulatedPoints, GetGroupPointsRequirement, GetAccumulatedPoints; matched by the last name segment; any
other call errors, so its condition gives the default). The group follows b841's order on each banked line: the
first pass, PointsValid adding the line's score to an objective that just completed, the second pass when something
completed, then the per-sequence reset; a bail or a session-marker line is not evaluated. Its result becomes the state
machine's AllObjectivesComplete / NotEnoughPoints. An export without objectives, or a row whose program does not load,
keeps the native check. The owned rows run for the killed it target
too, as in retail [data: `ownthespot_shared_mlui` make_objective builds only `ObjectivesOwned`]. Failure and hint rows: see the tutorials section; local-table fields (the shared
world-script variables of three Hall of Meat rows and one park tutorial) translate as indexes the engine cannot answer
yet, so those conditions give their default. Side effects a condition
has on its group (Flow, Reset, fraction counters) still need a command path from the API into `objectives.rs`.

### Challenge state graphs as data (2026-12-24)

Decision: the retail challenge state graphs stay as data the engine runs. This replaces the 2026-11-06 plan above
(state graphs rewritten in Rust) for the state graphs only. The objective predicates stay translated
(`objective_lua.py`). Plan: research b1114; format: b830 section 1.

The export (`tools/asset_pipeline/challenge_graphs.py`, tests `test_challenge_graphs.py`) reads every vault in
`db.big data/db/challenge_stategraph/` (then the packs' BIGs; the first copy of a graph wins) and writes
`assets/private/challenge_graphs/`:
- `index.json`: format `skate3rust.challenge-graphs` v1; per graph its parent, its json and chunks file names and the
  sha256 of the chunks file.
- `<graph>.json`: name, parent, states in disc order, each with its handlers in disc order: message name, message id
  (u32), handler name, offset and size in the chunks file.
- `<graph>.chunks`: the graph's handler chunks back to back, each byte-identical to the disc.

Rows: graph `challenge_stategraph` (field 3CB7BA2AFC9BDE42 = states), state `challenge_states` (810394ECEFE7E48B =
handlers), handler `challenge_messagehandlers` (6931057318D2132E = message id, C3CD4B4183274819 = blob size and
offset in the graph's `.bin`). Some rows carry the name in the hashed field 942AB8AEE4B414ED instead of `Name`.
Each vault also holds copies of its ancestor graph rows. On the disc they match the ancestors' own rows, apart from
which name field they use. The export takes each graph from its own vault.

Checks that fail the export: every chunk starts with the Lua 5.1 header (`\x1bLuaQ`, format 0, little-endian, int,
size_t, instruction and number 4 bytes, integral 0); a chunk outside the `.bin`; a state or handler reference that is
not in the vault or is of the wrong class; a handler without a chunk; a known message id whose handler has another
name; a parent that is not a graph. Message names come from the 75 ids on the disc, named from
`tools/ghidra/skate3-tu3` (`cMsg<Name>`, lowercased). Each matches the handler's own `Name` on the disc. An unknown id
gets `message: null`.

Counts on the user's disc (scratch run, 2026-12-24): 41 graphs, 31 with handlers, 10 empty (`contest`, `default`,
`flow`, `no_skate_zones`, `objectives`, `race_based`, `services`, `turn_based`, `turn_based_leader`, `unlock`), 398
states, 955 handler chunks (1,344,554 bytes). Every chunk was found verbatim in its disc `.bin`. b1114's "30 with
handlers" left out `freeskate` (1 handler). b830's 1221 handlers: this count is 955 handler rows, every one with a
chunk, and the 41 summary reports list 1,467 lines; where 1221 came from: not found.

`challenges.json` gains `graph` on every exported row (all sections with challenge ids): the `StateGraph` field
(7867A00C3A6F893C, a tVaultedRefSpec: class, key) of the row's `challenges` class row (8876E0B556740E36), inherited
through its parents. Rows without one, or whose reference is not a known graph, get `null` and are listed in the
setup report (one bad row does not drop the file). Disc only (no packs, scratch run 2026-12-24): 311 of 312 rows have a graph
(14 graphs used). `street_dtwn_01` has no `challenges` class row, so it gets `null`. Apart from `graph`, the output
matches the HEAD exporter's output on the same disc.

Install: `post_maps` runs the export after progression; on failure the folder is removed and a
`challenge-graphs-availability.json` note is written. `challenge_graphs.py` is in the `maps` fingerprint group.

r0, the handlers' first argument (research b1115), is a read-only view over three provider rows per challenge: the
`challenges` row (key = the challenge id), the row its `GlobalData` RefSpec (24491BF00316AA45) points at
(`challenge_global_data`), and the row its LocalData tVaultedRefSpec (D7BB2B160CAF8ED6) points at
(`challenge_local_data`). A key is hashed with hash64; the first provider whose class defines the field answers (its
row, then the parent chain, then the row's layout), else nil; writes are ignored. `challenge_table.py` (tests
`test_challenge_table.py`) writes the rows the engine needs for that into the same folder, after the graphs:
- `data.json` (format `skate3rust.challenge-table` v1): `classes` (every field each used class defines: type name,
  array, size, flags, layout offset; the layout size and static bytes), `rows` (shared rows by class and key hash:
  parent, vault, fields with type and raw hex, arrays as element hex, Text also as its string), `challenges` (per
  challenge key hash: name, the three providers in retail order, and the rows from its own local vault), `missing`
  (references to rows found in no vault) and `vaults` (name, offset, size, sha256 in `vaults.bin`).
- `vaults.bin`: the fixed-up `.bin` of every vault a row comes from. Pointers inside field bytes (text, names in
  structs) are offsets into the row's vault `.bin`.
Rows come from the challenge banks, the framework vault, `skatercollections` and each challenge's local vault. The
export follows parents and every reference type r0 pushes as a RefSpec (Attrib::RefSpec, tVaultedRefSpec, the
race / contest / 1-Up definition structs, ClassRefSpec_world and ClassRefSpec_challenges); state graph references are
left to the graph files. A reference resolves in the challenge's own local vault, then the referring row's vault, then
the shared vaults, then the local vault named by the key (a lot's params row its gaps inherit from). This order is the
export's choice; which copy retail's Attrib returns when several vaults hold a row was not checked. A challenge whose
GlobalData or LocalData row is missing is skipped and reported.

Counts on the user's disc (scratch run, 2026-12-24, no packs): 493 challenges with all three providers, 3,602 shared
rows plus 1,123 local rows, 26 classes, 9 references to rows in no vault, `data.json` 3.6 MB and `vaults.bin` 3.1 MB
(462 vaults). Of b1115's 198 keys, 194 are defined by one of the three provider classes; `ServiceType`,
`ServiceDynamicHullUnlockValue` and `kActivityID` are defined by no exported class and `UseDemoSponsorCompetitors`
only by class 1E04F6C0A209B06A (not a provider), so r0 gives nil for those four.

The interpreter (`crates/skate-core/src/challenges/graph_vm/`, a port of the Lua 5.1 VM parts the chunks use; Lua
5.1 is MIT licensed):
- `chunk.rs` loads the retail chunks as they are: only the retail header, only the 26 opcodes the chunks use, no
  upvalues, no varargs outside the main function, operands and jumps in range. A handler chunk's main function must
  only set `h_<hex>` to a closure.
- Numbers are f32 as in retail (b869); text from numbers is `%.14g` of the f32 widened to f64. Tables keep Lua 5.1's
  array / hash split so `table.getn` follows the same border rule. `table.sort` is Lua 5.1's `auxsort` step for step
  (not stable, so ties come out as in retail; checked one tie case with an independent port). `string.format`
  covers the conversions the chunks use: `%d` 419, `%s` 91, `%f` 27, `%i` 21, none with flags, width or precision.
- `runner.rs`: the current state's handlers run first, then `global`'s (the order the hand-ported machines use, b832);
  `ChangeState` applies after the handler returns (stateexit on the old state, stateenter on the new). Game functions
  come from a `Host` trait by name, so a mod can register its own later. A failing handler is logged and the others
  still run. An instruction budget per call stops a runaway handler.
- `snapshot.rs`: the whole runner state saves and loads byte for byte (multiplayer snapshots); skate-core stays free
  of dependencies.
- Tests: 21 unit tests on hand-built chunks (no disc data in the repo), plus an ignored test that loads every chunk of
  an export (`SKATE3_CHALLENGE_GRAPHS=<folder>`): 41 graphs, 955 chunks, 0 errors (2026-12-24).
- Not checked against retail: ChangeState details (two calls in one handler, a call before an error, re-entering the
  current state, how a graph starts), string compare (retail uses strcoll, ours byte order), float to int for `%d`,
  rounding of exact decimal ties in `%f`. No game functions are bound yet (about 465), and no graph has run end to end.

The game side (`crates/skate-game/src/challenge_graphs.rs`) reads `index.json` and each graph's json and chunks from
a list of folders (the install's `private/challenge_graphs` first; a later folder, a mod's, replaces a graph of the
same name) and builds a graph over its parent chain. Tests: 2 unit tests and an ignored test that loads all 41 retail
graphs from the install (`SKATE3_ASSET_ROOT`): passed 2026-12-24 on install 8dd0d274.

<a id="mod-challenge-graphs"></a>
**Mod challenge graphs (2026-12-30).** A running mod's `challenge_graphs/` folder is laid over the install's: `index.json` with
its graphs, `data.json` with its vault file, `enums.json`, each optional, in the export's own format. A graph of the same name
replaces the disc's for every challenge that uses it. Folders apply in mod id order; one that does not load is skipped with a
warning and the rest still runs. Starting, stopping or editing a mod loads the graphs again for the next challenge started; a
challenge already running keeps the graph it started with (`challenge_graph_runtime.rs` `GraphCache`, `set_mod_folders`). A file
name in an index must stay inside its folder. Only with Graph Challenges / Graph Teleporters on; a graph under a new name is
loaded but no host starts it yet. World scripts have no mod folder yet. Tests `a_mods_index_names_files_in_its_own_folder_only`,
`a_mod_folder_lays_its_graphs_over_the_installed_ones` (ignored, needs the install).

The engine side of r0 (`crates/skate-game/src/challenge_table.rs`) loads data.json and vaults.bin from the same
folder list (a later folder, a mod's, replaces classes, rows and challenges) and answers the VM's userdata reads: per
key the first provider whose class defines the field, then the row, its parent chain and the row's own layout; values
by the b1115 push table (f32 numbers, booleans, strings through the vault's .bin, RefSpec / array / uint64 / light
userdata). A type with no pusher reads as nil, as in retail. Tests: synthetic cases plus an ignored retail test over
all 198 graph keys on all 493 challenges; race_dwtn_01 / ots_dwtn_02_ol / ots_indu_02 resolve 194 keys with 47 / 40 /
43 values, the same as the exporter's own resolver (passed 2026-12-24). Not checked: IsDynamic (reads false), parent
rows' layouts, and RefSpec / array / light handles across a VM snapshot (they live as long as the reader).

The enum tables the graphs read as Lua globals (`Contest.eContestType.Air_Spin`; research b1116) go into the same
folder as `enums.json` (format `skate3rust.challenge-graph-enums` v1: `libraries` = library, enum, entry, number;
`constants` = kind 1 number rows, none in TU3). `crates/skate-data/src/graph_enums.rs` reads them from the player's
default.xex (`skate3rust --extract-graph-enums <default.xex> <enums.json>`, called by `graph_enums.py` in `post_maps`
after the table; on failure only `enums.json` is removed and a `challenge-enums-availability.json` note is written).
Everything is found by content: the library row tables (16-byte rows, kind 3 = an enum pusher), the registrar as the
call most table loads lead to, each library name from r4 at that call, and each pusher decoded linearly (name from
`pushlstring(r4, r5)`, value from the stored `lfs` constant, or a second `pushlstring` for the few string tables such
as `Broadcasters.Ports`; any branch, a value without a name or a name without a value fails the step).
No value list is hard-coded. Three reads retail answers with nil stay absent: `AI.eSkillLevel.Invalid`,
`Contest.eContestType.Trick_List` and the whole `Service` library (`Service.eServiceType` is not in TU3, so `Service`
is nil there and reading it raises). Loader layering: the install's file
first, then each mod folder's `enums.json` adds or replaces single entries (library, enum, entry), so a mod can add
an enum for its own graph without copying the retail tables.

The natives the graphs call (`crates/skate-game/src/challenge_graph_host.rs`): a registry by qualified name
(`HUD2.ShowTeleportHUD`) that a mod can add to, replace or remove from, and the enum tables loaded from enums.json in
folder order (a later folder, a mod's, adds or replaces single entries; text values such as `Broadcasters.Ports` stay
strings). Natives that ask the engine for something queue a serializable command (name, arguments, handle) for the
game side; query natives read a state struct the game fills. The bring-up graphs `dummy`, `testing_dmo_reset` and
`teleport` run end to end in tests on the exported graphs (the teleport flow from b421: prompt in the right volume,
yes / no popup, exit list, teleport, re-arm). In play only for the teleporters, behind an opt-in (next paragraph);
not checked: the DMO natives' -2 argument, retail return types of the handle natives, who sets `vars.kActivityID`.
The b421 teleport table paired the global and setup_teleporter handlers the other way; the export follows the vault's
own handler offsets.

In play (`crates/skate-game/src/challenge_graph_runtime.rs`, 2026-12-24): the opt-in Graph Teleporters (PC overlay
"Opt-In Features", `SKATE_GRAPH_TELEPORT=1`; a test feature, off by default) runs the retail `teleport` graph for every
retail teleporter on the map whose challenge row's `StateGraph` (read through r0's provider rule) is `teleport`: one
runner each, r0 = the challenge's provider row, `vars.kActivityID` = the challenge id (the key teleporters.rs uses;
what retail stores there: not checked). Messages: trigger enter / exit of the teleporter's volume (PlayerID = the one
local skater, VolumeID = the volume id as UInt64), `teleportersignup` on D-pad Up while the graph's prompt shows,
`challengeassetloadcomplete` once at arming (the teleporters load with the map), `hudyes` / `hudno` /
`hudpopupoption` from the popup (read like teleporters.rs: cancel = no), and `timerexpired` per fixed step (the teleport
graph sets no timer). Commands: `ShowTeleportHUD` drives the prompt teleporters.rs draws; the two popups show the
confirm popup teleporters.rs builds for the row (same texts and options), or, with no menu stage, answer Yes / the
first exit as teleporters.rs does; `ToWorldFileLocation` names the exit by its TeleportExitLocation index (its
locator is checked against teleporters.json) and goes through teleporters.rs's placement (same near / far rule);
`ResetTriggerVolumeState` posts a fresh enter while the skater is inside, so the prompt comes back after No or a
teleport as before. `CreateGroup`, `AddLocationIndicator` and `SetupTeleportHUD` are logged no-ops (visual_indicators.rs
and teleporters.rs already show the icon and prompt). A VM error is logged once with the graph, state and handler,
that runner stops and its teleporter goes back to teleporters.rs. Mod teleporters, and retail ones a mod replaces,
stay on teleporters.rs; mods have no graph folder yet, so only the install's `private/challenge_graphs` is read.
The second graph opt-in, Graph Challenges (`SKATE_GRAPH_CHALLENGES=1`), is described under "Own the spot on the
retail graph in play" and "Tutorials on the retail graph".
Test: an ignored test runs every teleporter in the install's teleporters.json through enter, sign-up, no, yes and the
no-stage path. Not covered: the graph's own popup texts (`Title`, `TeleportExitTitles`; the popup keeps teleporters.rs's
texts), multiplayer (the runner is local-player only), snapshots of the runners.

Mods (design; mod `challenge_graphs` folders load, the rest was not checked again): a mod graph is named `mod:<mod id>/<graph>`; a mod handler for (graph,
state, message) wins over a mod graph of that name, which wins over the retail graph; a challenge row can point its
`graph` at a mod graph; disabling the mod removes its graphs.

The challenge rows the handlers read (`table`, 198 fields per b1114) are exported as raw provider rows: `challenge_graphs/data.json` +
`vaults.bin` (`tools/asset_pipeline/challenge_table.py`); their struct semantics are not decoded yet. Whether the DLC packs carry their own state graphs: not checked (the export reads them if present).
The enum tables (b1114): exported to `challenge_graphs/enums.json` (`tools/asset_pipeline/graph_enums.py`).

## Change: empty arrays at the end of a vault (`tools/asset_pipeline/vlt.py`)

Seven retail challenge local vaults (hom_dwtn_05_sp, hom_indu_03 / 04 / 05, street_indu_02, vert_indu_02 / 03) failed
to convert with "Truncated AttribSys record": each ends with an empty array field (an 8-byte header, capacity 0) as the
last value in the .bin, and the converter's legacy `data` read took the element size after it. `field_bytes` reads
only the bytes that exist for an array field; every vault that converted before gives the same output (only reads
that raised change), and the seven now convert (1 to 13 rows each). Test: `test_vlt.py`. Setup-bench proof of
identical output for the full setup is still to run (not while the user plays).

## Change: background test windows (`startup_loading.rs`, `app.rs`, `splash.rs`)

`SKATE_BACKGROUND_WINDOW=1` opens the game window without taking focus: created hidden-to-inactive at the bottom of the
window order (`WindowLevel::AlwaysOnBottom`), never focused, no splash. Automated `--verify` runs use it (with `--mute`
and `SKATE_REPORT_CHILD=1`) so a test run never covers what the user has open. Not a player setting.

## Change: tutorials (research b858)

- State machine `crates/skate-core/src/challenges/tutorial.rs` from the retail `tutorials` graph (b858 §1): make the
  HUD, objectives, intro presentation, setup, asset load, running (reposition beyond 10 m unless the row says
  `IgnoreInitialTutorialReposition` false, which always repositions; no row sets it), results (3.5 s), outro, end
  options (continue / retry), restart, cleanup. Results are Owned or Abandoned only; a failed objective re-arms.
- Export: `challenges.json` gets a `tutorials` list (`challenges.py` `tutorial`): start and sign-up locators, map
  from the row's world (`dist_skateschool` = hash64 of the district), SpawnOffboard, IgnoreInitialTutorialReposition,
  intro / outro / restart presentation counts, and the objective rows the challenge row lists directly.
- In play (`crates/skate-game/src/tutorial_run.rs`, stepped from `challenges.rs`): started by a sign-up with the
  tutorial's id (or `SKATE_VERIFY_TUTORIAL=<id>` in verify runs); the objectives use the map's trigger volumes by
  name; Flow.ActivateObjective / DeactivateObjective / ResetObjective / GetObjectiveStatus and
  GetTotalNumCompletedObjectives are ported (changes applied after the message [inferred timing]), and the skater
  reads of b864 §2.2 / §2.3 in our state ids: IsInSequence (scoring), SequenceCompleted (a clean banked line this
  frame), IsWipingOut (state 300), IsOffBoard / WentOffBoard / WentOnBoard (states 500..502 and their frame edges),
  JustUsedSessionMarker / JustSetSessionMarker (Go To Marker / Place Marker as the group's marker messages), and
  SetFractionValue (kept for the HUD), and the trick reads of b863 (DidSpecificTrick / Group / ThisFrame variants,
  GetNumTricksDoneInTrickGroup): the scoring runtime records each announced trick's key (hash of its scoring_trick
  row; retail's trick-done message), the objectives keep them while active, and the trick groups are read from the
  stock collections (`challenge_trick_group`, a group's own list joined with its descendants'; checked: 87 groups,
  `fliptricks` reaches `kickflip`, `smithgrind` matches nothing as in retail); retail's
  `DidSpecificTrickgroup` typo stays unported. Also, from Ghidra reads of the binding tables (2026-11-06):
  IsInAir, IsOnBoard, IsOnGround, AirCompleted (states, the air-end edge and its group message), Input.GetRawRightStickYValue
  and IsLeft/RightTriggerHeld (threshold <= trigger, 82C63310 / 82C63430), Manual.Tail/Nose/ManualTime (the open
  manual carrier's seconds held), GetNumPushes (push contacts as the skater-pushed message, objective +0x4C0),
  GetPumpingAcceleration / IsLastPumpUserControlled (the ground pump controller) and Grind.IsGrindingGUID (the
  current rail's [spline id, type signature], kept by the grind provider; the argument is a decimal id). The start
  activates the first objective [inferred]. The result goes to the career. The presentation (intro, restart,
  outro, failure and hint groups) runs on the presentation manager ("Tutorial presentation" and "The lessons' hold
  on the player" below), the end options on the
  retail end dialog. The HUD counts as loaded at once, as in retail: `HUD2.CreateGroup` (8284FD78) builds the group
  and posts `hudloaded` (0x03561D20, the group's name hash) itself, with no movie loaded test (Ghidra read
  2026-12-11; the post sits behind a TheSimulation vt+0 check, true in single player [inferred]). A tutorial whose rows call an API function that is not
  ported does not run (logged with the missing names): an unported call errors and an erroring completion
  condition counts as complete in retail, so it would finish at once.
- Failure and hint rows (research b938, b940, b942): the export adds per objective `failures` (FailureObjectivesWithEvents)
  and `hints` (HintObjectives), each row its key, its condition program (none when it does not translate: never fires,
  retail's default false) and its presentation count, plus `failure_first` (EvaluateFailureBeforeCompletionObjectives).
  Per evaluation of an active objective (82C752A8): completion first; only when it did not complete, the hint rows
  (first true row plays its presentation, nothing else changes; on only when the group's hint flag is set, which
  MakeObjectives always sets) and then the failure rows (first true row: objectivefailed with the row, the objective
  stays active). With `failure_first`: hints, failures, then completion only when no failure fired. Both kinds share
  the objective's `vars` with its completion. A group whose failure or hint rows need an unported API drops that kind
  only (logged NOT RETAIL YET). Code: `objectives.rs` (`Conditions::failure` / `hint`, `Group::hints`,
  `Event::FailureCondition` / `Hint`), `challenge_objectives.rs` (`side_rows`). The rows' tip presentations play
  (`tutorial_run.rs`) and are logged (`SKATE_TUTORIAL <id> objective <i> failure row <r>` / `hint row <r>`).

## Park tutorials

The five skate.Park tutorials (tut_skpk_01 to 05: Fun-in-a-box, Connect the Pipes, Hubba Builder, Cat-walking, Make
your Mark) run on the same machine as Skate 101. Their goals are judged by what the player does in the Object Dropper.
Status: export, natives, goals, event playback and the dropper side are written. None has been played to its end yet, and
tut_skpk_02 needs a setup refresh (its world script is in no older install).

### Export

- The local vault row's name is an unresolved hash (`Hash_A5BEF6811D328211` for tut_skpk_01), so `tutorial` matches it by
  key hash. The same fix gives tut_sksc_09 its own row: its intro (`NIS tut_sksc_08`) and its reposition flag.
- The row's World is a world row (`dist_startpark_tutorialsignup`), not a stream district. `world_place` follows it to
  the district (`dist_startpark`) and the park layout (`startpark_tutorialsignup`).
- `park` holds the world, the layout and every volume and locator of hull `tut_park_0N` that the scripts name.
  `object_dropper` is the bank row's EnableObjectDropper.
- `objective_events` (one entry per objective) holds its ActivationEvents and CompletionEvents. Retail plays them each
  time the objective becomes active or complete (SetState 82C73FC8). The opening scene, the callouts and the dropper's
  input filters are there. The Skate 101 lessons play theirs too (since 2026-12-30): the coach's lines, callouts, meters and
  input limits between the steps. 82C73FC8 has no test for the kind of challenge.

### Natives (`crates/skate-core/src/challenges/park.rs`)

`ParkScene` answers the ObjectDropper, Terrain and DMOs natives the scripts call from a `ParkView`, a copy of the dropper's
state taken once a frame. Side effects are queued as `ParkCommand`s. The host implements `ParkHost` (`view`, `run`) and is
asked for items by model and terrain id only. `WithPark` puts these natives in front of `ObjectiveApi` by full name, so
`Terrain.IsInVolume` does not reach the trigger volume native of the same last name.

| Rule | Retail |
| --- | --- |
| Item in a target volume: the item's oriented box touches the volume | 8255D768 |
| Same turn: the first two axes each agree by a cosine above 0.999 (about 2.6 degrees) | 825CD248 |
| Same height: less than 0.15 m apart | 825CD470 |
| No selected or highlighted item: terrain id -1 | 82C62B28, 82C62C30 |
| Cull removes every piece whose box touches the volume; lock sets a flag on them | 8255CEB8, 8255CF78 |
| Spawn returns the new piece's id, -1 when it failed | 8255CE50 |

`DropperRules` keeps what the presentation events allow. AddAllObjectDropperInputFilters blocks every input except
General_Pan and General_Elevate (82579454); RemoveObjectDropperInputFilter opens one and reads only its first argument, so
the three disc events that carry the name in the second argument do nothing.

The entity types of `ObjectiveContextual.EEntityType` are in the order of the builder 82C6A9E0 (Dumpster 25, Rail 35).

### The dropper side (`crates/skate-game/src/park_tutorial.rs`)

`park_tutorial::update` runs once a frame after the challenge update and before the dropper. While a tutorial with a park scene
runs, it hands the scripts' commands to the dropper, takes the new view and copies the rules. It also keeps the park's data in
memory, and the goals wait until that data is read (`ParkHost::ready`): the scripts clear, fill and lock the park once at
their first evaluation, before the player opens the dropper.

- **Ids.** Scripts hold numbers as 32-bit floats, a layout piece's id takes all 32 bits. The host counts its own script ids
  from 1. A script id ends with its piece, because the park gives a deleted piece's id out again.
- **Selected and highlighted.** Selected: the items in hand (825CCD20). Highlighted: the group in the group select, else
  the item under the view (825CCDB8, 825CCE50). Both stay while the quick menu is up.
- **Opening.** The dropper opens in a tutorial when the bank row's EnableObjectDropper is set and no event disabled it.
  DisableObjectDropper only refuses the opening. Leaving the dropper in a challenge does not move the session marker
  (825CB440).
- **HUD.** HideObjectDropperUI posts mode 21 (DisableUI) and ShowObjectDropperUI mode 20; `IsUIEnabled` (screen +0x228) and
  `IsCursorVisible` (+0x2CE) answer from the rules.
- **Catalog filter** (825CD8D0, 828803D8): only the listed models stay, in any size, and the list cursors go to 0.
- **Locked pieces** (8255CF78) are not picked. How the pick ray's filter words exclude them in retail is not read.
- **World script props.** `dmoHandle1` to `dmoHandle3` of tut_skpk_02 are the results of three `Dmo.Spawn` calls in
  `tutorials/oncommand_spawndmos`: `pylon_dmo` at `Pylon_DMO_1003` and `Pylon_DMO_1004`, `construction_barrier_dmo` at
  `Construction_Barrier_DMO_1002`. They live in `WorldScriptRuntime.dmos`; `share_script_props` shows them to the dropper
  and takes the deleted ones out of that list. In a park tutorial they can be aimed at and deleted, not taken, grouped,
  copied or brought back by undo (NOT RETAIL YET).
- **The end.** When the tutorial ends or is left, the filters, locks, ids, catalog filter and cached turn are dropped, an open
  dropper closes, and on the same map the pieces and dropped objects go back to what they were before. A map change drops
  the state only.

Input filters (names and order at 0x8302C520, mask at screen +0x218):

| Where | Tests |
| --- | --- |
| Free cam 825CBB18 | B General_Back, Back General_QuickMenu, Y General_Delete, X General_NewObject; A down needs one of FreeCam_PickUp, FreeCam_GroupSelect, FreeCam_Clone; A up copies with LB and FreeCam_Clone, else takes with FreeCam_PickUp; the hold needs FreeCam_GroupSelect (825C84A8) |
| Catalog 825CAC18 | Back, B; A Catalog_Select; the lists, tabs and the size need Catalog_Browse |
| Group select 825C9818 | Back, B; A GroupSelect_Add, Y GroupSelect_Remove (again while held, 825C84A8); X copies with LB and GroupSelect_Clone, else takes with GroupSelect_Confirm |
| Manipulate 825CA178 | Back, B, Y; A Manipulate_Place, with LB Manipulate_PlaceAndClone; RT Manipulate_Rotate; RB one of the two LockAxes; left stick press Manipulate_Reset |
| Movement 825C9580 | General_Pan, General_Elevate, Manipulate_Rotate, General_AdvancedModifier; the camera is never filtered |
| Quick menu 825CF360, 825D02C0 | B QuickMenu_Back; each row has its own |
| Color page 825CEAF8 | directions ColorMenu_Select, A ColorMenu_Apply, X ColorMenu_ApplyAll, B ColorMenu_Back |

Releases are never filtered. The option page 825CE7E0 and the lists 825CFEE8 test nothing.

### NOT RETAIL YET

- X with an item in hand (retail deletes it and opens the catalog, 825CA178) does nothing.
- IsOnDMO (82C64DD8) reads group 3 of the scoring context set. Ours answers from the same group
  (`context_sets::world_objects`), built anew when a script asks. Not seen in game yet.
- Start leaves the dropper like B and is filtered like it: not checked.
- Which quick menu pages count for IsInVisualCustomization (82C62660, a virtual call) is not checked: ours takes color,
  branding and style.
- Only the rail of tut_skpk_05 is in the dropper's catalog. The other models are terrain pieces.
- The world script of tut_skpk_02 (`tutorials/oncommand_spawndmos`, instance 2C701706002402ED) is in hull `tut_park_02`.
  The export scans it now; an install made before needs Refresh Game Files.
- A movable object's tester stays ready after the object is deleted: not verified. IsTemporaryDMOInVolume does not check
  that the object is temporary. Which objects ClearDMOsWithinVolume removes is not verified.
- What retail undoes in the park when a tutorial ends is not verified; ours puts everything back.
- Not played.

### Moddability

Volumes, locators, models, conditions and events come from `challenges.json`. The tolerances are fields of
`ParkScene::tolerance` with the retail values as defaults. Mods set them with
`sdk.world.set_tuning("challenges", {park_axis_cosine = 0.99, park_height = 0.3})` (-1..1, retail 0.999; 0..100 m, retail
0.15); a running tutorial takes a change on the next frame, and the values go back when the mod stops.

The turn's step and speed are tuning keys of the dropper (doc 31 "Turning the object in hand").

Tests: `challenges::park`, `park_tutorial` (one finishes a goal through the real host), `tutorial_run`
(`a_park_tutorial_reads_the_dropper_and_plays_its_objectives_events`),
`test_challenges.py`, `test_objective_lua.py`.

## Change: install and refresh fixes (laptop runs 2026-11-06)

- `tools/install_prepared_hud.py` copied only the trick display, central message and minimap movies into the
  install, so the six challenge movies never arrived ("Challenge HUD ... not installed"). It now installs every
  optional movie `prepare_hud.MOVIES` exports (`OPTIONAL_MOVIES`, kept in step by a test).
- Refresh Game Files never rewrote `challenges.json` or `progression.json` on an existing install: they are written
  by the maps group's `post_maps` step, whose fingerprint did not include their exporters. `versions.py` now lists
  `challenges.py`, `objective_lua.py`, `progression.py` and `progression_lua.py` under `maps`.
- Trigger checks skip the ticks while the player's teleport is in flight (`trigger_volumes.rs`). Retail moves the
  entity within the frame; ours moves a tick or two later, so a challenge start entered and left the spot volumes from
  the sign-up point, about 45 m from the start locator (laptop point tests: the start locator is outside both).

## Change: own the lot export (`tools/asset_pipeline/challenges.py` `own_the_lots`; research b905, b916, b922)

`challenges.json` gains `own_the_lots`: every challenge_global_data row whose inherited ChallengeType is 0x34 and
whose child list (RefSpec array 0xABE749C80E8ADBCE; retail reads the key at bytes 8..15 and looks it up in
challenge_global_data, getter 8255B100) is not empty; DebugOnly lots (0xFD40E4A31027C984) are left out. Per lot: id,
source, map, district, title / description ids, the sign-up locator (Location, from the district's global locators)
and the children in disc order, each with its FreeskateActivityType (0x85D6B2C6AE61DD8B, inherited: 0 accumulation,
1 gap, 2 tag, 3 simultaneous trick, 4 survival, 5 group trick list) and title id. The engine sorts children by type
for the lot list (screen 0x1B); the key name does not tell the type (otl_indu_03_simul_01 is a gap). Disc export:
12 lots (10 career lots, otl_bbx_01, otl_mmcp_01), all with a sign-up location. Engine rules in skate-core
`challenges/lots.rs`: `owned` (every listed activity has a status) and `list` (stable sort by type, a header text id
before each type from `default_headers`, our list of table 8302CAB8's offline column, mod-replaceable; unknown types
show `#Invalid OTL Header`); tests `list_groups_by_type_keeping_disc_order`, `owned_needs_every_listed_activity`. The lot
list screen and MoreActivities are in "The activities" below.

### The activities (2026-12-16, in progress)
`challenges.json` gains `freeskate_activities`: the rows under family `freeskate_activities` (ChallengeType 0x2A, the
five sub-families; graphs `freeskate_ol_<type>`, research b859), exported by the shared objectives_shared reader
(`follow`) like the films and the Hall of Meat. Two differences: an activity has no StartLocation (the graph's
setup_common `hudloaded` handler repositions the player to the activity's `Location`, its sign-up spot, and nothing in
the graph reads StartLocation [data, graph bytecode]; that this `Location` is the row's Location attribute is by name,
not traced), and it lists its objectives on its own row (`Objectives`, as a tutorial does), read by
`activity_objectives` when ObjectivesOwned is empty. Disc export: 124 rows, 100 of the 102 a lot lists, each with its
objectives (accumulation 1, gap 1..7, tag 5..16, simultaneous trick 1, trick list 8..10), boundary and time limit.
Left out: otl_dwtn_02_simu_01, otl_univ_01_simul_01 (no hull). Objective functions the activities needed, ported
2026-12-16 (research b894 §3 / §6, b864) [code]: ObjectiveAir.GetNumBodyFlips (the last clean air's flips, unsigned,
obj+0x474, written with the spin on the air's landing; in conditions of 4 activities), Stance.IsSwitch (riding
switch, live), Stance.IsRegular / IsGoofy (the profile's stance setting, not the riding stance), ObjectiveGameInfo.IsOnlineGame
(false in single player; the stance calls sit in the hint rows of 3 activities and a failure row of 1),
Reset.FailAllObjectives (every objective not inactive fails, as a flow command after the evaluation; otl_dwtn_03_tag_03).
Test `api::tests::flips_stance_online_and_fail_all_answer_from_the_facts`. ObjectiveContextual.DidAchievement
(otl_indu_02_gap_04, an air over a dumpster): see "DidAchievement" below. Test
`test_an_activity_lists_its_objectives_on_its_own_row`. Each row
also carries `activity`: FreeskateActivityType, FreeskateAccumulationType, FreeskateRequiredPoints / RequiredTime,
FreeskateGoalAdjustment and the ObjectivesSolo list (exported as programs). Needs Refresh Game Files.

#### DidAchievement
ObjectiveContextual (research b1100, `.local/research/b1100-did-achievement.md`), ported 2026-12-24. The one user is
otl_indu_02_gap_04; online guides call it "Flat Blaster" (a gap to the flatbed plus an air over the dumpster, 3 minutes:
search snippets, research b1107), which matches the export's TimeLimit 180.0 [data].
- The objective side [code]: each objective keeps up to 16 unique records {achievement, group, object id, EEntityType}
  (obj+0x350, writer 82C74CA8), kept until a full reset; DidAchievement / GetNumAchievements (entity, type) and the
  OfGroup pair answer from them (skate-core `objectives.rs` `Group::record_contextual`, `api.rs`).
- The skater's context set, group 3 world objects (82DA6F58) [code + trace]: every physics tick (`physics/context_sets.rs`,
  right before the scoring step) each awake dynamic prop whose type names a `scoring_entities` row with an EEntityType
  (DMO type field E356ED00ABF1D7F0, the same RefSpec the peds and cars use) goes through the over test 82DA6DB8: a
  segment from A down 10 m clipped against the prop's box (slab clip 82DA6CB0, hit = where it leaves the box), passing
  when B is more than 0.001 above that point. Two point pairs are tested; a prop passing either counts; at most 8 per
  group (skate-core `challenges/context_set.rs`).
- The air collector (82DA8078 / 82DA8A70 / 8550) [code]: the set at takeoff, the union over the air, and at the air's
  end AirOff = takeoff - landing, AirOnto = landing - takeoff, AirOver = union - takeoff - landing, recorded in
  82C74738's order (AirOff, AirOnto, AirOver) into every active objective on a clean air end, before AirCompleted
  (`challenge_objectives.rs`). Takeoff and landing use the same air states (200..202) as AirCompleted.
- The air's points (82DA8550, research b1258) [code]: an air that lands and passed over something multiplies its five
  metrics (time, height, drop, spin, flips) by one factor per kind of thing, however many: vehicles x1.5, peds x1.15, skaters x1.5
  (offline only, like the search for peds and cars: 82761460), props x1.15 (`scoring` fields 0x644, 0x654, 0x64C, 0x65C) [data]. Ours: `over_factor` in
  `scoring_runtime.rs` on `AirCollector::over`; the fields come from the disc, so a mod's scoring data changes them.
- Peds, cars and other skaters (groups 0 to 2; 82DA7550, 82DA69B0, 82DA76F8, research b1258 / b1260) [code]: a body is
  two points; within 0.55 m of one of them on the ground plane (0.8 m for a skater), the skater is over it when the
  test point is higher than both. Test point: the board while riding or grinding, in the air the hips and then the
  board, else the hips. A ped's points are 0.5 m down from the hips and the middle of head and hips; a skater's are the
  middles of head and hips and of hips and feet. A car: the hips inside its outline and above 0.51 m in its own frame.
  Ours: `Passing::passed` in `context_set.rs`, filled by `push_ped_proxies`, `push_vehicle_proxies` and `push_proxies`;
  the distances are `Tuning` fields. NOT RETAIL YET: replay-tier NPC skaters are not in the set.
- Exporter: `objective_lua.py` ENUMS gain eContextualAchievementType and EEntityType.Dumpster (25.0 in the image)
  [data]; needs Refresh Game Files so otl_indu_02_gap_04 loads.
- Moddable: the segment, margin and probe length are `context_set::Tuning` on the skater runtime (retail defaults); a
  mod prop type with a `scoring_entities` row goes through the same path. No Lua entry point for the tuning yet.
- The two test points are the hips (X+0xC0: part 23's position, cached at +1632 by 82DB63C0, copied by 82DB6EC0) and
  the deck (X+0x90) [code].
- By state (82DA6F58, 82DA6DB8) [code]: on the ground and in a grind only the deck point counts, in the air the hips and
  then the deck, else only the hips. B is the hit of the point's own downward sweep over the ground, props and cars: 100 m,
  a ball of 0.03 m for the hips (82DB63C0) and 0.15 m for the deck (82C07788); a sweep without a hit switches its point
  off. Ours: `context_set::over_points`, B from a ray.
- A prop under a boardslide (state 400 only) counts even when the test fails: 82761100 flags the first object whose linked
  id is the skater's slide id (entry flag +0x3D), rebuilt every tick, and 82DA6F58 lists flagged entries [code]. Ours takes
  the prop from the rail's owner. Test `context_sets::tests::only_a_boardslide_counts_its_prop`.
- NOT RETAIL YET: group 4, the Grind record (82C74528) and the collector -> PhysOut +0x1CE0 copy are not ported or not
  checked; takeoff is the first air tick's set [inferred]. No recomp trace of a real jump over a dumpster yet.
- Tests: `context_set::tests` (over test: B on the lid 1, B on the box bottom 2, no box 2, box too far 2; a rotated box;
  the set algebra; unique and capped sets), `context_sets::tests::a_turned_prop_pose_tests_in_its_own_frame`,
  `challenge_objectives::tests::an_air_over_a_dumpster_feeds_did_achievement`.

**The run** (skate-core `challenges/activity_run.rs`, research b1088 [data, graph bytecode]): one machine for the four
leaf graphs (`Variant` from FreeskateActivityType: 0 accumulation, 1 / 2 gap and tag, 3 simultaneous trick, 5 trick
list). Flow: show_nis (the lot's sign-up presentation, once) -> setup_common (HUD, reposition to the Location, 1.0 s
after the teleport) -> setup_challenge (per leaf: objectives reset and on; accumulation DPO and trick filter; the
simultaneous trick remakes its group from ObjectivesSolo; trick list DPO n of Count) -> countdown (pin, CountdownDelay,
then the 3.0 s HUD countdown) -> run_challenge (TimeLimit always) -> finish: EndDelay 2.0 s, highlight, results; time
up: results at once, no highlight, a fail. Results -> cleanup_challenge (personal best by time; the lot: the last
activity shows Owned It for 3.0 s, else after 1.0 s the green ID_CHALLENGE_OTL_ACTIVITY_PROGRESS n of m for 2.0 s) ->
end_options (MoreActivities only when the lot is not passed and this run did not complete it; ChangeDifficulty on a
fail). Abandon goes straight to complete. Only Owned or Abandoned. Checked in the bytecode: run_challenge
timerexpired (the three timers) and cleanup_challenge stateenter (3.0 / 1.0 s). Ours, not retail: retry and restart
clear the run's timers (the graph removes none there; whether the native timer manager does is not checked, b1088
open item 3), so an old clock cannot end the new run. Tests `activity_run::tests` (12).

**In play** (skate-game `activity_host.rs`): the rows load beside the lots (`own_the_lots`); the run sits in
`FollowTheLeader` (busy checks, player pin) and shares the films' objective feed, highlight reel and end dialog. The
lot state comes from the records (a child is passed when it has a completion); the personal best is the record's
`best_time`; the run that completes the lot also records the lot owned (827CDB10's rule, b905). Accumulation
`Points` uses the last banked, not wiped out, sequence score. FreeskateAccumulationType values [code: LuaBind_eFreeskateAccumulationType
82845E18 registers the names at 821917D8.. with the floats 0.0 .. 7.0]: Points 0, Grind_Only 1, Grind_Distance 2,
Air_Only 3, Air_Time 4, Air_Horizontal_Distance 5, Air_Vertical_Distance 6, HallOfMeat_Points 7. On the disc: no field
or 0 (14 rows) and 2 (otl_indu_03_tag_01 "Can you Cope?", 70: meters of grind on the marked coping). Grind_Distance
uses the line's summed completed grind lengths. The DPO box (hud2/dpo) shows the target: accumulation with the type's format (Points, Distance, Time) and the
title ID_FSA_ACCUMULATION_TARGET, trick lists Ints with ID_DPO_OBJECTIVESCOMPLETED, status 0 [data: each leaf's
setup_challenge.stateenter, single player branch]. The lot list (research b1089; 825ED160, 825C19A8, 825C1928 and
825ED410 re-read 2026-12-16): a lot's Sign Up opens screen 0x1B in state 10 on its list, a header row per activity type
(status 2) and the type's activities; A on an activity shows its own poster (page 2, state 20), B there goes back to the
list (state 10), A on Start starts the activity, B on the list closes the screen [code: 825ED410 S+0x50 pages 1 / 2].
skate-core `challenges::poster` (`Page`, `LotList`, `Outcome::State`), `poster_host.rs` (GetOTLActivitiesChunk,
Set / GetSortedOTLActivityIndex), `activity_host.rs` `lot_list`. `SKATE_ACTIVITY=<id>` still starts one directly for
tests. A row's status 1 is owned or killed [code: 825C19A8 asks the career object vt+0xC = 827CEF50, which is
ChallengeStatus_GetState 82C1D988 != 2 (none) while career gating (vt+0x8, byte +0x3A) is on; b915: the career ctor
sets it]. B on the lot list closes the screen and
leaves nothing running, the same outcome as retail's quit (825ED410 page 1 -> 82D52C98 -> runner state 10, 0xB, then
idle state 1; b916 [code]: the runner keeps no lot after it; poster.rs `press` (3, LotList) -> Cancel). NOT RETAIL
YET: the DPO close status (DPOSetStatus is not modeled in our HUD), the trick
type filter, the session marker, the presentation lock, the quit speech and the AI challenge mode are logged, not
hosted; the air and Hall of Meat accumulation values are not fed (no disc row uses them; such a row is not started); 41 of the 124 rows have no TimeLimit
(gap 12, tag 7, simul 7, trick 7, survival 5, accumulation 2, list 1) and run with our 120 s default
(`Params::retail`); retail has no value for them: no row, framework parent, bank parent or class default holds the
field [data, research b1090], and the params lookup pushes Lua nil for a missing field [code: 82D9D420 / 82D9D508,
re-read 2026-12-16]; b1090 reads setup_common multiplying it with no fallback (not re-checked),
so what retail does with these rows (script error, no clock, or another provider first) is open (the recomp run of
otl_dwtn_01_trick_02 on 2026-12-16 does not answer it: the lot list and the poster match ours, then the run shows no
clock and no objective HUD, a recomp gap, not retail behavior; the user's retail play is the source); the grind / air / Hall of Meat
sequence values are not measured yet. Tests `activity_host::tests` (5), `poster::tests::the_lot_list_pages_follow_the_retail_answers`,
`poster_host::tests::the_lot_list_natives_move_the_cursor_and_answer_the_chunk`. Game run 2026-12-16 (DownTown,
`SKATE_ACTIVITY=otl_dwtn_01`, no input): screen 623 opens on the list, title Park'n'Play, 5 type headers and 9
activities in type order (Parking Points; 4 gaps; Lamp Hoppin'; 2 solo shots; Rooftop Riot), B Decline / A Accept help;
settings restored, hashes match. Game.OnMenuGetItemEnabled answers true (screen vt+0x48 825ED218: every row outside
page 3) [code]; with it the movie highlights Parking Points and sets the cursor to row 1 on open (log
`RETAIL_MENUS lot list cursor 1`), so A without a move picks the first activity. The end dialog (end_options, b1088): Continue_Retry,
Retry_Quit, then MoreActivities and ChangeDifficulty when the graph offers them; MoreActivities (skate-core
`end_dialog::Action::MoreActivities`) ends the run like Continue and opens the lot's list again once the run is gone
(b930: 82D52E58 -> runner state 0xD -> 825EE270), rebuilt so the done marks are fresh. Game runs 2026-12-16, one per kind (DownTown, no input, settings restored):
otl_dwtn_01_gap_01 (GapTag, 3 goal rows, 180 s), otl_dwtn_01_tag_01 (GapTag, counter row 0/5, 90 s), otl_dwtn_01_simul_01
(SimultaneousTrick, RemakeObjectivesSolo, 1 row, our 120 s default), otl_dwtn_01_trick_02 (TrickList, Objectives Completed
DPO 0/10 and the goal rows); each starts, places the player at its Location and runs its clock.

Verification (2026-12-16): skate-game tests 1243 passed, 0 failed. Game run `SKATE_ACTIVITY=otl_dwtn_01_accu_01`
(DownTown, muted, background, no input, challenges opted in) [run log]: the row loads (124 rows, 17 lots), the player
goes to the Location, the objective and the 10000-point target are set, the countdown ends 4.5 s after the loading
screen closes and starts the 90 s limit; time up came 90.0 s later, went straight to results (Abandoned, no
highlight), end options with MoreActivities and ChangeDifficulty, and the retail end dialog (movie 636) opened. `SKATE_ACTIVITY=otl_indu_03_tag_01` (Industrial): Grind_Distance, the Distance DPO with target 70, its 180 s limit. Not run
in game yet: a finish, the lot progress / Owned It, retry, out of bounds, the other leaf graphs.

## Change: the race export (`tools/asset_pipeline/challenges.py` `race`; research b978, b979)

`challenges.json` gains `races`: every bank row under the `races` family (ChallengeType 0x13), its race data read from
its local vault [data]. The chain (b979 §1): the params row (class 0x46A56ADDF284C381, key = hash64 of the challenge
key) `RaceHeats` -> `challenge_race_heats` rows (0xE933655B7553D1DE; the course build `sub_8255FDF0` looks the heat up
in that class [code]) -> `Legs` -> `challenge_race_legs` rows: `SplitTimeTriggers` (16-byte trigger instance items,
read like the teleporter triggers; the last one is the finish) and `Gates` -> `challenge_race_gates` (GateVolume,
IndicatorType; presentation only). Each row merges its parent chain inside its own vault. Per race: map, title /
description ids, radii, ChallengeType, `competitors` and `online_competitors` from the bank row (tCompetitorInfo: a
text offset into the bank .bin naming an `ai_characters` row, e.g. `reynolds_race`, and a kind: 0 that character, 1
a random pick from a pool, unused by races; research b987, all ten races resolve; `skater_profiles.json` now also
carries `ai_characters`: each racer key with its own AI profile (RefSpec 0x1540C7101EAEF5A6, e.g. `reynolds_race`)
and its look (RefSpec 0x4B60FF565334CCD6, e.g. `andrew_reynolds`), b993; a racer must use that profile, not its
look's `aiprofile`, which is `default` for most pros),
and per heat: the start locator (hull, else the district's global locators) with its `slots`: the locator record's
child matrices (+0x60 count, +0x64 table, stride 0x70; `teleports.py` `locator_slots`), 6 hand-placed starts on
every disc race. Retail places competitor n on child n (`82910EB0`; RepositionAI(id, StartLocation, id) in
setup_heat), the player is competitor 0 and AI racer k takes the k-th entry of the shuffled character list
(SpawnAIAtLocation 8284A248; research b989, b992). Slot 0 is not always the locator itself (9 to 22 m away on the
indu races), so the race start uses the slots, not the locator matrix. Then TimeLimit, TimeLimitWarning,
KilledItTime, AIPathIndexOverride and the AI path filter (tRoundPaths: path names, the all-paths flag at +0x320, the
value at +0x324), with each leg's EndTimeBonus, splits and gates as volumes from the hull.

Disc export (2026-11-07): 10 races (race_dwtn_01..03, race_indu_01..03, race_univ_01..04), each 1 heat and 1 leg;
split / gate counts, times, competitor counts and AI path lists match b979 §2, and every split and gate volume
resolves in its hull. Left out: the `_ol` online rows (as for the other families) and race_ind_01 (no hull, a
leftover). The engine does not read `races` yet; the tracker, AI racers and race machine follow (b978 port order).
Moddability: a mod can add a race from its own volumes and locators in the same shape; times, competitors and path
filters are data.

## Change: the race tracker (`crates/skate-core/src/challenges/race.rs`)

The retail race tracker (research b973, b975) [code]: per heat a course of legs, each a polyline from the leg start
(the race start, then the previous leg's last point) through the centers of its split trigger volumes (`sub_82560BC8`;
the volume point is the box center in world space, `sub_82DD8510`, which is our exported `shape.center`). Every tick
(`sub_82560170`) each racer's estimated time to finish = remaining distance / 9 m/s (the image constant 1/9 at
0x822F9118; no speed input, no smoothing; 0 once finished). The remaining distance (`sub_82560790`): from the racer's
split count g, the first point t > g whose projection along its incoming segment (`sub_82560A88`) is not behind the
racer, plus the polyline length from t to the leg end (`sub_825608B8`), plus the whole length of every later leg;
points past the leg end count 0 and a segment no longer than 1e-6 has no direction. Rank (`sub_8255FB38`): finished
racers first by their previous rank (finish order holds), then active racers by ETA, then disconnected ones; retail's
sort is unstable, ours keeps the join order on ties (our choice, so every peer ranks the same). Gap = ETA minus the
leader's, plus this racer's timer minus the leader's finish time once the leader finished.

Moddability: `RaceTuning` (reference speed, epsilon, the 1 s leaderboard refresh) defaults to the retail values and a
race can replace them; a course is built from any volume points. Multiplayer: the tracker is pure data keyed by stable
racer ids, deterministic and frame-rate independent; the authority runs it. Tests in `race.rs` (ETA at 9 m/s,
projection skip, later legs, zero-length segment, rank classes, gap). In play: `race_host.rs`.

## Change: the race run (`crates/skate-core/src/challenges/race_run.rs`)

The race challenge machine from the retail graph `race_shared` (research b876, b982), player first: opponents only
report their finishes (`OpponentFinished`). Flow: setup_heat (teleport to the start, tracker reset, leaderboard) ->
countdown (CountdownDelay 1.5 s, then the 3.0 s 3-2-1 HUD when Include321) -> run_heat (count-up race time; with a
time limit a hidden TimeLimit - TimeLimitWarning timer, then the HUD timer for the last TimeLimitWarning seconds) ->
the finish or time up -> killed_it (3.0 s EndRoundTimer, banner) -> cleanup_heat (best time, result banner Owned
3.1 / Killed 3.3 / lose 2.0 s) -> results (Continue completes, Retry runs the heat again). Pause restart re-runs the
heat; abandon completes as Abandoned. Splits count in leg order and may be skipped (any later split index), never
backwards; the split loop has no break, so a volume listed twice counts as its later index (b985); a leg's last split
moves to the next leg, the last leg's last split is the finish. At a leg end before the last, a heat with a time limit
and a leg EndTimeBonus above 0 rebuilds the heat timer as the time left plus the bonus (b985; 0 on every disc row;
what the bonus does while only the hidden warning timer runs is not read, ours then skips it). Races have no out of
bounds. When AI racers come: an AI's time-limit expiry also ends the heat in single player (b985 corrected b982).

Result: first place (PlaceHigherToWin, 1 on every row) in time owns it; also under the heat's KilledItTime kills it;
placing behind an AI skater or running out of time loses (Abandoned). This is how retail plays
(TrueTrophies Skate 3 walkthrough) and the graph's rule [data, b984]: in a normal race the finish does not set
PlayerWon (that write at `run_heat.triggerentercollision` pc 385-391 runs only for FollowMe races; Lua 5.1 `EQ 0`
then `JMP`); `end_heat` pc 213-244 sets it only when the local player is in places 1..PlaceHigherToWin of the
standings (score = racers - finish position) with a time above 0, and `killed_it` clears KilledIt without it. The
game mode test (`Challenge.GetGameMode` 828401D0) gives SinglePlayer in career, so this path runs. The best time is written on any finish, won or not, when there is no stored best (under
1 s) or the new time beats it [data, b982]. The best time is kept as `best_time` in `settings/challenges.json`.

Moddability: every time, the place needed and the split volumes are data (`Params`, defaults the graph constants).
Multiplayer: the machine is pure events -> commands; the authority runs it. Tests in `race_run.rs`: killed it, owned
it, behind an AI loses but keeps the best time, the time limit's last 30 s then fail, skipped / backward splits, leg
change, best time and retry, abandon. In play: `race_host.rs`, AI racers in `race_ai_host.rs`.

## Change: races in play (`race_host.rs`)

First game wiring of a race, player only (b978 port step 4): `crates/skate-game/src/race_host.rs` reads `races`
from `challenges.json` and starts `SKATE_RACE=<id>` on that race's map (behind the Career and Challenges opt-in, like
`SKATE_CHALLENGE`). It arms the split trigger volumes, teleports the player to start slot 0 (b989 / b992), feeds the
player's trigger entries and 60 Hz ticks to the race run, updates the tracker from the player's position, shows the
challenge timer for the last TimeLimitWarning seconds and the owned it / killed it banners, writes ID_RACE_FINISHED
or ID_MISSION_CHALLENGE_FAILED as a central message, keeps the best time (`best_time` in `settings/challenges.json`,
a new optional field) and the completion, and sends the result to the career. Sign-up: see "Sign-up (2026-11-13)" under follow the leader. Added later: DPO
lines, leaderboard and gates. Not checked: the results screen (b995 / b997; results
continue at once, as the end dialog does without its movie). A completed race leaves the career's active list:
race_shared's `complete` calls CompleteChallenge with no re-activate flag (`CALL 5 3 1`, two arguments; research
b998), as films, follow the leader, hall of meat and contests do; only own the spot (true) and tutorials
(Persistent) pass one. Test: `race_host::tests` (a disc-shaped row loads, run parameters, slot 0,
course from the split centers).

### The 3-2-1-GO countdown (2026-11-08, b995 item 4)

- Retail [data, code]: after CountdownDelay (1.5 s) race_shared starts AddHUDCountdownTimer(3.0) and HUD2.StartCountdown
  (82850468: the `countdown` element visible, with the timer id) when Include321 is set. The movie `hud2/hudcountdown`
  (read from the disc movie 2026-11-08) has two states: SetState(2) = ShowCountdown, which reads
  `HUDComponents.Countdown_GetCountdownTime` ("#%d" of the seconds left, 8265D910), shows the number frame for "#3",
  "#2", "#1" and GO for anything else, and plays FE_SOUND_CHALLENGE_COUNT_3/2/1/GO (STAD_* when
  `Countdown_IsInStadium`); SetState(1) = HideCountdown.
- Ours: `RaceRun::countdown_hud_ticks` gives the HUD countdown's ticks while it runs; `race_host::countdown_hud` turns
  them into whole seconds (`ChallengeHudState::countdown`) and shows `Component::Countdown`; at the start it shows 0
  (GO) and hides after `Params::go_display_time`. `hud_challenge` sends SetState(2) on each new value and SetState(1) to
  hide; `Countdown_IsInStadium` answers false (races are not stadium events).
- After GO (2026-11-21) [code 82664990, data]: the countdown component's update (vtable 82306260 slot +0x18)
  sends SetState(2) on each whole-second change of its timer and simply stops running at 0; only its Stop (slot +0x40,
  82664938, the component switched off) sends SetState(1). The movie hides the number itself: `intro` (frame 1)
  plays to `invisible` (60) and stops at `nothing` (61), 2.0 s at 30 a second. So `go_display_time` is 2.0 s (was
  our 1.0, which cut GO short); the hide after it changes nothing on screen. A mod can change it.
- ShowCountdown (disc movie, read 2026-11-08): `mcNumber.gotoAndStop(r)` on the frame labels "#3" (frame 0), "#2" (10),
  "#1" (20); for "#0" `mcNumber.gotoAndStop(FELanguage.GetLanguage())` on the language label ("English" 30, "Spanish"
  40, ...); then `mcCountdownText.gotoAndPlay("intro")` and the sound. Our movie runtime matched labels exactly, so
  "english" missed "English" and GO stayed on the 1 frame; labels now match without case, as AS2's do (`apt_movie.rs`,
  every movie).
- Laptop run H (2026-11-08): the count timing was right (shown 3 s, GO 1 s), but the screen showed the "1" picture for
  3 and 2 and nothing for 1, while the same movie from a fresh export draws 3, 2, 1, Go! (data-gated test below). Open:
  whether the laptop install's hudcountdown json and its texture files disagree (prepare_hud is incremental).
- Tests: `race_run::tests::the_hud_countdown_reads_its_ticks_only_while_it_runs`,
  `race_host::tests::the_countdown_hud_counts_three_two_one_go_then_hides`, data-gated
  `hud_challenge::tests::the_countdown_shows_each_number_frame` (SKATE_SCORING_HUD_ROOT=<private/hud>: number frames 0 /
  10 / 20, GO on a language frame, a different picture for each).

### The leaderboard (2026-11-08, b995 item 1, b997 section 4)

- Retail [data]: race_shared shows the LeaderboardHUD component (`hud2/leaderboardhud`) at setup_heat and hides it at
  cleanup_heat; the tracker pushes rank and gap (finish time once finished) every 30 ticks [code b973 §6].
- The movie (read from the disc movie 2026-11-08 with `.local/tools/apt_dump.py`): SetState 1 = Show(true), 2 =
  Show(false), 3 = SetupScreen, 4 / 5 = RefreshAll, 6 = UpdateVOIPIcons. SetupScreen reads
  `HUDComponents.Leaderboard_GetSetupDataBlock` [players, top-team players, layout, (unread), is teams, online mission,
  show players] and `Leaderboard_GetLeaderboardNameBlock` (names in data order). RefreshAll reads
  `Leaderboard_GetLeaderboardDataBlock`, `playerStructItems` (8, set in the movie) items per row: rank (drawn "#" +
  rank), score, score text, highlight, turn, team, row slot (the `player_<n>` clip), sort id; `SetPlayerScore` shows
  the score text when the score is 0 or more, else "--". The movie sets its own constants (eLeaderBoardHUD_RankNameTime
  4, MAX_PLAYERS_AVAILABLE 8). `FELeaderboard.GetVoipStatus` is only read in online missions; `Mission.GetTitle` gives
  the title label.
- Ours: `hud_challenge::Component::Leaderboard` (own sync: 3, 1, 4 to show, 4 on a change, 2 to hide),
  `ChallengeHudState::leaderboard` (`LeaderboardHud { layout, title, rows }`, `LeaderboardRow { id, rank, score,
  score_text, name, highlight }`, serializable, stable racer ids), the natives above; `race_host` builds the rows at
  `Leaderboard(true)` (the player as a `#name` literal from settings/player.json, each AI racer by its look's `name_id`
  from skater_profiles.json, e.g. ID_COMMON_DANNY_WAY) and refreshes rank and time from `RaceTracker` every
  `RaceTuning::hud_refresh_seconds`. Export: `tools/prepare_hud.py` adds `leaderboardhud.json` and
  `tools/install_prepared_hud.py` installs it (a Refresh Game Files brings it to an install).
- The DPO sits above the leaderboard: the leaderboard movie writes `_global.LeaderboardHUD_Height` and the DPO movie's
  SetupDPO (run on its SetState 1) moves up by it when it is over 163 [data, both disc movies]. Retail runs all HUD
  movies on one `_global`; ours run each on its own VM, so `hud_challenge::SHARED_GLOBALS` names the value and its
  writer, the writer movies update first and the value is copied to the others before each movie updates.
- Setup block item 3 is the variant line under the title (HUD2 SetVariantString; hidden for "#Unknown" /
  ID_COMMON_UNKNOWN or a throwdown) [data movie, code b882 8265DBC8]. `LeaderboardHud::variant`, default
  `LEADERBOARD_NO_VARIANT` (hidden). Contests (2026-12-23, `contest_host::variant_line`): contest_shared
  setup_round.stateenter @353-372 sets SoloRun for a single player SoloRun / SoloRunCycle round, and @1005-1034 shows
  `ID_CONTEST_ROUND_VARIANT_SOLORUN` for it, else LeaderboardHUDSetVariantType(eContestType, flag): 828519E8 takes the
  row of the table at 83025D30 (flag true: a round without CumulativeScoring, or a photo challenge) or 83025D78
  (cumulative: the `_JAM` strings); both end in ID_COMMON_UNKNOWN, and the JAM table has no air line row (hidden).
  Both natives land in 8266A800, which writes "#" for the two unknown names and the localized text otherwise.
- Solid units (draws with no texture, e.g. the row backers) sample a plain white texture in the HUD renderer, and a draw
  whose texture is not loaded takes no slot (race run K panicked indexing past the slots).
- Row time text (b1083, 2026-12-10) [code]: 8265DDF8 formats with 8290EB38 like the results cells and DPOs
  (`DurationFormat::time_text`: `05.32`, `01:05.32`, `01:02:05`; widths from the localized `ID_COMMON_TIME_FORMAT`,
  `hh:mm:ss.ff`), its leading `#` marks a literal; a zero time reads `ID_RACE_LEADER` (`-:--`, `race_host::row_text`).
- Title (2026-12-10): Mission.GetTitle answers the running row's title id (`ID_CHALLENGE_RACE_DWTN_01_TITLE`, in the
  export), as on the end dialog; contests answer the setup's localized title first, as their end dialog does.
- Variant line (2026-12-23): race_shared setup_code @611-629 calls LeaderboardHUDSetVariantString with
  `ID_RACE_VARIANT_TRICKFORTIME` when RaceType is TrickForTime (1, 82855BC8), else `ID_RACE_VARIANT_DOWNHILL` ("Deathrace");
  RaceType is 0 on every disc row (probe of the race params, 2026-12-23), so career races show "Deathrace"
  (`race_host::race_variant`; the export's `race_type`, needs a Refresh Game Files, absent = 0). The row slot is
  rank - 1.
- Row times (retail as the user describes it, 2026-11-09): the leader's row shows the running race time, every other
  racer still riding its gap behind the leader, a finished racer its finish time (`race_host::row_time`). Before, the
  leader showed its own gap, 0:00.00. Gaps carry a leading `+` [code].
- Row text [code, research `.local/research/autopilot-open-questions.md` Q2, recomp checked]: the data block is
  `8265DFD8` (`8265E510` is the name block, not the time); a finished row (row byte +0x3B) shows its time
  (`sub_8265DDF8` flag 0), an unfinished rank-1 row copies a fixed string (read as "--" at 0x821F4B5C, not the race
  time), other rows their gap with a forced `+` sign (flag 1); a value of about 0 reads `ID_RACE_LEADER`. Ours follows
  the user's account for the leader (the running race time); open: which layout races set and what the leader string
  is in a real race.
- The Killed It banner reads "KILLED" [data]: `killedit` has three text fields, all `ID_CELEBRATE_KILLED` = "KILLED"
  in the disc's string table, and none of its nine bitmaps holds "IT" (checked 2026-11-09).
- Test: data-gated `hud_challenge::tests::the_leaderboard_shows_ranks_names_and_times`.

### Minimap race gates (2026-11-09; research `.local/research/race-gate-indicators.md`, [code] 82849B78 / 82849C88 / 8254E408, [graph] race_shared)

- Retail: at the countdown every gate of the leg goes on the minimap (`Map.AddRaceGate`, fe_map_icons `race_gate` =
  `mini_gate`) and the finish (`Map.AddRaceCheckPoint`, `race_spotgate` = `mini_spotracegate`), all in MiniMapManager
  group C (+0x438), at the volume's world (x, z), angle 0, scale 1, no tint; after each gate hit only the next
  `MaxMiniMapIcons` (3) gates show, which is also the group's draw cap. Every career race is skipable, so there is no
  "next full / after-next gray" styling (that branch is for non-skipable races; corrects b876 / b995).
- Ours: the export's per-leg `gates` (in course order) join the race's trigger volumes; the race host counts the
  furthest gate entered (`gates_passed`, a skipped gate counts as passed) and keeps a `race` minimap group of the
  window `skate_core::challenges::race::visible_gates` (the next `GateIcons::max_icons` gates; the finish once the
  window has room, ours for the nearest-three cap); the group goes at `RemoveGates` and at the race end. Icon records and
  `max_icons` are data (`GateIcons`, retail defaults) and read through the same fe_map_icons lookup as mod icons.
- Fix found on the way: the minimap loaded only the needle and `mini_skater`, so any other icon (race gates, mod
  icons naming another record) drew nothing; it now loads every `mini_*` texture of the menu movie set (31).
- Verified on the desktop: race_dwtn_01, `RACE_MINIMAP gates passed 0 of 13: 3 icons`, then 1 of 13; the screenshot
  shows the gate icons on the minimap rim (the next gates are beyond its 71 m radius).
- Open: whether 82DD8510 gives the volume's origin or box center (ours: the box center); the ribbons (anchor native
  `AddTriggerIndicator` not decoded yet).

### Minimap challenge icons (2026-12-03; research b574, [code] 8254DC68 / 8254DF70 / 82D53ED8, checked in Ghidra)

- Retail: in career free skate (MiniMapManager mode 4) group A holds one icon per challenge, drawn under the called
  skaters. A challenge is added unless its ChallengeType is 4, 9 (own the spot), 0x2A or 0x33; a 1-Up (0x20) only
  when one of its MapCategoryTags is `Pro` or `Map` (strings 0x82237888 / 0x8223788C); and only when its icon reference
  (field 0xE616ACDF5A36BFAC, an fe_map_icons record such as `challenge_pro`) resolves. The refill keeps the challenges
  of the current location that have a start locator (82D53ED8 returns the `Location` field) and places each icon at
  that locator. Starting a challenge clears the group (8254DB30).
- Ours: setup exports each map item's `icon` (the record name, or `Hash_<key>` when the challenge banks do not carry
  the record; the game resolves it against the skatercollections records). `HudMinimapRule` (skate-data, retail
  defaults, replaceable) holds the type and tag rules; `hud_minimap::challenge_icons` fills the `challenges` group from
  the Challenge Map items in the map's pool that the career has made available (`Challenges::available`, so mods'
  hidden challenges drop too), rebuilt only when the map, the running state or the career's gate changes.
- [inferred] The current location is the current map here (retail compares the challenge's world record); the group
  stays empty while any challenge runs (whether the refill runs during a challenge is open).
- Verification: skate-data `the_hud_minimap_shows_typed_located_challenges_of_this_map` (type and tag rules, map,
  start locator, record lookup by name and by `Hash_` key).
- Open: the state icons (`challenge_spotowned` / `_killed`) and the discovery group D.

### Race gate ribbons (2026-11-09; research `.local/research/race-gate-ribbon-anchor.md`, [code] 82D50418 / 827A9F48 / 827AF330, [graph] race_shared)

- Retail: at the countdown race_shared calls `VisualIndicators.AddTriggerIndicator(group, gate volume, IndicatorType,
  RibbonInstance)` (82D50418) for every gate of the leg, then for the finish (the last split) with
  `RaceFinalGateRibbon` (red, one leg) or `RaceLegFinishGateRibbon` (green). Entries are keyed by volume id, so a finish
  listed as a gate replaces the gate's ribbon (last add wins). The ribbon sits in the box frame (center, axes) and is
  scaled per axis to the box (2 x half extent / spline size; a flat spline takes the x scale for z, `827AF330`), with no
  indicator offset; the indicator row's Enabled flag is not read; its style is the row's own (`default`). Gates are
  type 2 (RaceNextGate). Passed gates keep their ribbon (it is only removed for gates with a Time_Bonus, 0 on every
  disc gate); everything goes at cleanup / retry (DeleteGroup).
- Ours: the export adds per gate `ribbon {indicator, colour}` (RibbonInstance, two RefSpecs), `time_bonus`, `audio`,
  and per race `gates {skipable, max_minimap_icons, grey_icon, grey_ribbon, final_ribbon, leg_finish_ribbon}` (null
  when the race vault leaves it to the framework; the game uses retail defaults). `race_host::gate_ribbons` fills
  `visual_indicators::RaceIndicators` at ShowGates (every gate of the leg, then the finish replacing a gate on its
  volume) and clears it at RemoveGates / the race end; `Placement { always, fit }` draws a disabled row and fits the
  spline to the box (`fit_scale`); `Hash_` row names resolve through the attrib hash.
- Open: whether the strip builder (827B0BA8) recentres the spline (the ribbon height on the box); what reads flag bits
  29 / 30 (next gate / finish may look different in retail).

### Race results table (2026-11-09; research `.local/research/race-results-rows.md`, b925; [code] 8265E950 / 828534B0, [graph] build_results / end_heat)

- Retail: build_results writes every competitor (finish order from end_heat's RoundStandings; an unfinished AI gets
  the count-up time plus Race.GetEstimatedTimeToFinish, an unfinished player DNF), title
  `ID_CHALLENGE_COMMON_RACE_TIMES`, layout eResultsLBType DeathRace (3; b982 / b995 said PlaceNameScoreTime 6, wrong),
  columns rank / name / time, status PASS / WON (within PlaceHigherToWin) / LOSE; slots Continue_Retry, Retry_Quit,
  ChangeDifficulty after a loss or exit. The movie: a lost race shows challengefailed_small (no table), a won race with
  2+ rows endchallengeoptions (the table).
- Ours: skate-core `challenges::results` (`race_results`, `ResultsView`, the 8-item data block, `ResultsRules` with the
  retail ids as data); race_host builds it at `Results`, opens the end dialog (on by default) and turns
  the player's choice into Continue / Retry; with the autopilot driving it continues after 3 s. end_dialog_host answers
  Results_GetNumPlayers / LayoutType / LeaderboardDataBlock / SelfRank / LeaderboardColTitle / ThrowdownType /
  LeaderboardType. The table movie reads `endchallengeoptions.STRUCT_ITEMS` and `eResultsLBType_*` that retail's
  native code sets on the class: the stage sets them before ShowScreen (the first laptop run showed an empty table).
- Verified: lost races show "Didn't cut it." with Quit / Retry / Change Difficulty (laptop race-results, 7 runs); the
  table after a win is NOT verified yet (statics fix pending a laptop rerun).
- Empty table after a win (laptop race-results5 and the stage test `retail_end_dialog_results_table_builds_its_rows`,
  2026-11-09): the statics arrive in time, but the table control (`source/controls/table`) builds each row as a
  `createEmptyMovieClip` clip (`row_N`) and attaches its cells (`col_N`) into it; our empty clips were script objects
  outside the movie's display tree, so `attachMovie` into them was unhandled and nothing drew. Fix: such a clip joins
  its movie's display tree as an empty sprite on the first `attachMovie` into it, with any empty clips between it and
  the movie (nested empty clips; which one the last unhandled call hit is not confirmed) (`Movie::adopt_empty`, standard AS2,
  NOT RETAIL YET); holder clips that only get a movie loaded into them (main, screenmanager, main3dhud) are unchanged. Verified by the laptop (results-table-test3, 2026-11-09 19:15): the stage test builds 4 rows with rank / name / time cells; apt_ 46 and retail_ 126 tests pass. In game: race-results6 had no win in 12 runs; `SKATE_RACE_PLACE_TO_WIN=<n>` (test switch, `race_host::place_to_win`, retail 1) lets any place up to n win so the won dialog can be checked. Seen in game (laptop race-results7, 2026-11-09 20:11, race_indu_01 with the switch): the title, the Rank / Name / Time headers, one row per racer in finish order with M:SS.hh times, the player's row highlighted, A Continue / B Retry. Fixed after it: the player's name showed `#Player` (an already literal cell got a second `#`). Fixed after it: the Rank header started outside the panel (next section). Open: a 23 to 30 ms hitch when the dialog opens. The switch only changes the dialog's pass (`race_results` + `passed`), not the race graph's result: a forced win ends `completion=Abandoned` with no pay and no reward screen. Laptop event-args-probe (20:40, a real win, race_indu_01 80.15 s): the player's row reads `Player` (fixed). Open: Darren Navarrette, still riding (no finish line for him in the log), showed the player's time 1:20.15 = the frozen race time + an estimate of 0, while Lizard King's 1:31.60 is the same time + his estimate. An estimate stays 0 when the racer's position is never found (no spawned NPC) or his remaining distance measures 0; the results now log every racer's leg, split, estimate, finish and whether its NPC exists (`SKATE_RACE <race> standing racer ...`) to tell which. Laptop results-headers (2026-11-10 00:40, 3 runs, all the same): Navarrette `leg 0 split 13 eta 0.00 finish None npc true`, so he is found and has passed split 13 of 14; the estimate measures to the finish point (`Course::remaining`, sub_82560790) and is 0 once he is past that point's plane. He is past the finish point but was never inside the finish volume (the AI tests one point, the deck position, per update). The AI now logs once `SKATE_RACE racer <id> past the finish point outside its volume: at <pos>, volume <box>` to show how he misses it. Same runs: the dialog-open hitch (28 ms) names `slowest=animation`. Laptop finish-volume (2026-11-10 00:03): the player lost this run (89.85, 3rd); Lizard King (74.58) and Navarrette (82.98) both finished through their finish volumes and no `past the finish point` line was logged, so the case did not come up; the line stays in for the next won run. Pause menu (verify path) unchanged after the header-width change.

### Save tag (2026-11-09; b948 / b957 S4)

- The autosave layer's corner tag (`_global.Save_EnableTag("false", "false")` / `Save_HideTag`, 825DF4F8): shown while
  any background save write runs (career, challenge records, career stats hold a `save_tag::Writing` guard), hidden
  when none does and it has been up 3.0 s (`SaveTag::min_seconds`, data); hiding re-shows the load tag during a load.
  When saves happen is unchanged (b957 S1-S3 open). Verified on the desktop: shown / hidden 3.0 s apart at a race end.

### Presentation runtime core (2026-11-09; b964 §2 R4-R11, port step 2)

- skate-core `presentation`: `Manager` with retail's queue (start now when idle, else queue in 8 slots; skip a group
  equal to the playing one with an empty queue or to the last queued; drop when full), events in order with mask skips,
  a finish message per group, skip = stop the running event + undo the run ones in reverse, `remove_owner`. Events are
  the career's `graph::Event` (type by name); the game's `Handlers` come next (registry, tutorial / career wiring).

<a id="presentation-handler-registry"></a>

### Presentation handler registry (2026-11-09; b964 §3, port step 3)

- skate-game `presentation_run::Registry` implements the manager's `Handlers` by type name: all 73 retail types
  (skate-core `presentation::EVENT_TYPES`, the export's order, b874) have a handler, so no group stalls on an unported
  type. `Wait` (type 4, 8257C820) is ported: arg1 seconds of game time [code b900]. A type without a host is a logged
  stub, done at once (`PRESENTATION stub <type>`); the hosts ported since are listed under "Tutorial presentation"
  (NIS, Speech, Teleport, Fade and Replay wait for their end as retail does; FMV is still a stub). An unknown name
  logs and finishes.
- Moddability: `set_mod(mod, type, handler)` adds a type or overrides a retail one while the mod is on; `remove_mod`
  drops them and the engine handler is back (run `Manager::remove_owner` first so the mod's running events stop).
  Ported hosts replace stubs with `set_engine`.
- Wired to the tutorials (step 4, next section); the career is next. Tests: `presentation_run` (3: every type
  handled and unknown ones finish, Wait holds its seconds, a mod override and its removal).
- **Lua (2026-11-20, ours).** `sdk.presentation.play(key, events)` (capability `presentation`) plays a group of the
  retail event types, each `{type, arg1?, arg2?}` as the disc's rows (FadeOut / FadeIn, Wait, NIS by scene name,
  Speech, SFX, TeleportLocalPlayer, CentralMessage, SetSimRate, the callout ...), as group `mod:<id>/<key>` with
  retail's queue rules; `sdk.presentation.stop(key)` skips it and `sdk.presentation.state(key)` gives `{playing,
  queued}`. The mod's groups are removed when it stops (`world_tuning::clear_owner`). Test
  `a_mods_presentation_group_goes_with_the_mod`; the VM's command cases check the event shape.

### Presentation event export (2026-11-09; b964 §5 step 1, b943)

- `challenges.py` now writes the events themselves, not their count: tutorial `presentation.intro / outro / restart`
  (the row's own fields, args from its local data binary) and every failure / hint row's `presentation` (args from the
  row's own bank binary), each `{type, args: [arg1, arg2], mask}` through `progression.presentation_events` (b892 / b874
  type table). The engine reads both forms (`challenge_objectives::EventList`: a list, or a count from an older install),
  so tutorials keep loading before a Refresh Game Files. Expected rows: b943's per-row table (masks all 0). Played by
  the presentation manager since step 4 (next section).
- `decoded_events` reads the arguments from the row's binaries in turn (tutorial: local vault, then bank; failure /
  hint row: its own bank binary, then the tutorial's) and keeps the count with a `challenges:` stderr line when none
  fits. The first version raised instead and the export skipped the tutorial (laptop presentation-export 2026-11-09:
  1 of 12 tutorials left). Laptop presentation-export2 (2026-11-09 20:24): 12 tutorials / 94 objectives / 16
  challenges back; every failure / hint row decodes (tut_sksc_08's rows match b943; b943's sixth row tut_sksc_08_3 is
  not in tut_sksc_08, a b943 table error); all 599 masks 0; SpeechNoWait's id arrives as the string "5360". Open: the 22
  tutorial intro / restart lists decode from neither the local vault nor the bank binary and stay counts;
  `SKATE_EXPORT_EVENT_DEBUG=1` dumps their records and the bytes at each offset. Laptop event-args-probe (20:41): the
  arguments are in the tutorial's local vault binary (`tut_sksc_01`, `tut_sksc_01_startlocator`, `8191`); the first
  string follows the .bin's 8-byte header, so `progression._cstr` now also accepts offset 8 (`BIN_DATA_START`).
  Verified (laptop presentation-export3, 2026-11-09 20:54): 0 counts left, 314 lists, 658 masks all 0, unittests 14 OK; numeric arguments stay strings ("8191", "5360"; retail atoi / atof them in the handlers).

<a id="results-table-header-widths"></a>

### Results table header widths (2026-11-09)

- Symptom (laptop event-args-probe, race_indu_01): the Rank header started outside the panel and the Time header sat
  left of its column; Name was right.
- Cause [code: source/controls/table, the header loop after SetColHeaders]: each header cell is a `Header Text` clip
  `col_N` holding `headerText` with `autoSize = "left"`; the table places it by justify with the CLIP's `_width`:
  right `colXLoc + (colWidthMax - _width) - 2`, center `colXLoc + (colWidthMax - _width) / 2`, left `colXLoc`. Our
  clip `_width` was the static frame-0 bounds (the authored field box, 104), not the autosized text, so right / center
  headers moved left by the difference (Rank -33.9 instead of 0, Time 434 instead of 504).
- Change (`apt_movie.rs`): when an autosized field is measured, the sprites holding it get `_width` / `_height` from
  their live children (`live_bounds`: the bounds walk 82E59C28 over the display list, clip-depth children left out;
  an autosized field counts with its measured width anchored at its autoSize side), times their scale.
- Verification: the data-gated `retail_end_dialog_results_table_builds_its_rows` now checks each header clip's `_width`
  equals its text's (fails without the change: 104 vs 33.6 to 43.5); apt_ 46 and retail_ 126 pass.

### Tutorial presentation (2026-11-09; b964 §5 step 4)

- One manager per game (`presentation_run::Presenter` in `Challenges`, retail's PresentationManager singleton). A
  tutorial's StartPresentation (intro / outro / restart) adds the exported list as group `<tutorial>/<slot>`, owner the
  tutorial id; the state machine gets PresentationFinished when the manager reports that group finished, so a Wait in
  the intro now holds the teleport. A list with no events (an export with counts only) or a dropped group (queue full)
  finishes at once.
- A failure row queues its tip group `<tutorial>/obj<N>/failure<R>` before ObjectiveFailed reaches the state machine
  (so the restart group queues behind it); a hint row queues `.../hint<R>` only (82C755B8, b942).
- The manager runs once per frame on the frame's game time (the tutorial's 60 Hz ticks), plus zero-time passes so an
  instant group finishes in the frame it starts. Completion and abandon remove the tutorial's groups (82DBA8F8): the
  running event stops, queued ones go unplayed.
- A type without a port is a logged stub done at once. The manager runs every frame (`presentation_run::tick`). Ported since: world script commands, callouts, speech, NIS, sim rate, achievements,
  (2026-11-20) SFX and TeleportLocalPlayer, and (2026-11-21) the sim controller's other types, the pin, the session
  marker blocks, CentralMessage and Replay (next section), and (2026-11-22) the minimal scoring HUD:
  - ActivateMinimalScoringHUD (49) / DeactivateMinimalScoringHUD (50) [code]: PresHudGroup_Start (82578A80) finds
    the `trickdisplay` element of movie `main` and sets its part bytes +0x8D..+0x8F to 0 (Activate) or 1
    (Deactivate), with +0x90 = 1 (dirty). Undo (82579478) does the opposite. Stop (825799F8) sets them to 1. The
    trick display HUD's update (TrickDisplayHud_Update, 82666BC0) sends, while dirty, one screen event per part
    (20 / 22 / 24 hidden, 21 / 23 / 25 shown) and clears +0x90. The trickdisplay movie's SetState [data]: 20 / 21
    set `multiplier_mc._visible` false / true, 24 / 25 `mcScoreModes.mcScore._visible`; 22 / 23 have no case. So
    the minimal HUD hides the multiplier and the score. Ours: `presentation_run::MinimalScoringHandler` keeps the
    parts (`Presenter::trick_display`), and `scoring_hud` sends the changed parts' events through
    `hud_runtime::Runtime::set_state` (a HUD reload resends them). Tests
    `minimal_scoring_hides_the_trick_display_parts_and_undo_and_stop_show_them`,
    `set_state_hides_and_shows_the_multiplier_and_the_score` (the installed movie). Not seen in a lesson yet.
  - SFX (65) [code b874]: hash64(arg1) to the audio object's vt+0x2C, the call Audio_PlayFeSound makes, so it plays
    the `fe` record named arg1 (the lessons use tutorial_off 35, tutorial_pause 15, tutorial_freeze 14,
    tutorial_slowmo 11, all in the install); done at once. `presentation_run::SfxHandler`, played by `play_sfx`.
  - TeleportLocalPlayer (8) [code b874]: arg2 empty = a teleport to locator arg1 with the 0.5 s transition, done when
    it ends. The export resolves every such locator of a tutorial (17 names, e.g. `tut_sksc_02_startlocator_01`) in
    its map into `locators` (`challenges.py` `teleport_locators`; a name that does not resolve is logged and left
    out); `challenges.rs` moves the skater there and finishes the event when the move is no longer pending. A named
    target (arg2) and a teleport while no tutorial runs are logged and done at once. Needs a Refresh Game Files.
  - Tests `sfx_queues_its_record_and_a_teleport_holds_its_group_until_the_move_ends`,
    `test_teleport_events_resolve_their_locators_once`. Tests: `tutorial_run` (the intro holds the teleport for its Wait, abandon removes
  the tutorial's groups; the existing run test with count-only lists).

<a id="tutorial-player-control"></a>

### The lessons' hold on the player (2026-11-21; b900 §3 to §5, b902 §2, this pass)

- Retail [code]: the sim controller (owner +0x1C8) takes FixSkaterInAir / Unfix (+0xC), EvaluateObjectivesWhileSimPaused
  / Stop (controller +8 -> +0x80), PauseSim (pause mode 5 push, 8256E638) / UnpauseSim (every mode 5 entry removed,
  825621A8), EnableInputRestriction (`mask |= atoi(arg1)`, dirty) / ClearInputRestrictions (mask 0). Its update
  (8256E4F0) gives the local player's skater the mask once when dirty (skater slot 32, 82592510: actor +0x774) and,
  while fixed, calls skater slot 30 (82592468) each frame: actor +0x770 bit 23 set, and the fix stays only while the
  physics state category is 200 (air). Actor +0x774 is the word the riding input fill (825999F0) tests bit by bit
  (bit 11 push, bit 9 manual, bit 10 off-board, bit 0 steering, bit 6 wipeout, ...); bit 23 reaches the physics packet
  (+10375, 82593640) as the air selector's hold (`flags_2468` bit 3). Undo: fix -> unfix, evaluation off, pause ->
  unpause, restriction -> clear; the handler's stop (82579B90) resets all five. The lessons use masks 8191 (Ollie
  Timing, with the pin) and 2047 (Pumping Transition), and FixSkaterInAir after the freeze sound in the Advanced
  Grinds / Air Tricks hints.
- PinLocalPlayer / Unpin (8257C938) post cMsgPinPlayer(type == Pin), the message `AI.PinAI` posts for the local player
  (8284ADC8), so it is the contests' and races' pin. Undo unpins only after a Pin; stop always unpins.
- Enable / DisableSetSessionMarker and Enable / DisableUseSessionMarker (8257A960): Disable adds the local player to the
  TeleportManager's list (+0x48 set, +0x98 use; 82D55710 / 82D55828), Enable removes it; undo the opposite. Where the
  lists are read was not found (a recomp scan for loads of those offsets finds only the manager's own add / remove /
  clear); ours reads them as "may not place / may not return" [inferred from the names].
- CentralMessage (23): arg1 (null: `ID_COMMON_UNKNOWN`) into the central HUD's first slot. Replay (19): the NIS player
  replays the last atoi(arg1) seconds; the event waits for the scene's end.
- Ours: `presentation_run::SimControl` (fix, mask, evaluation flag, pause requests), `SimStateHandler` (eight types),
  `PlayerHost` with `PinHandler`, `SessionMarkerHandler`, `CentralHandler`; `ReplayHandler` with `ReplayHost`;
  `apply_sim_control` each frame: the pause requests on `ThePauseMan`, the mask into `PlayerControls::actor_flags`
  (the intents already ported read it), the fix into the physics profile (`GamePhysics::set_fixed_in_air`, packet
  +10375), the central messages, the Replay window as a reel clip on the instant replay (done when it ends).
  `input::player_pinned` includes the presentation's pin; the session marker's place / return read the blocks;
  tutorial objectives evaluate while the world steps or while EvaluateObjectivesWhileSimPaused holds. A lesson's
  end (the controller reset 8256E460: rate, fix, mask) also drops a PauseSim the lesson left and the pin (OURS: the
  groups are removed without the undo that would release them, so an abandoned lesson never leaves the world
  frozen).
- Tests: `a_lesson_pins_restricts_pauses_and_blocks_the_marker_until_undone`,
  `a_skipped_lesson_group_undoes_its_pause_pin_and_restriction`, `atoi_reads_like_c`.

<a id="presentation-fade"></a>

### Presentation fade (2026-11-10; b900 §1, b902, b964 §5 step 5)

- Retail [code b900 / b902]: FadeIn / FadeOut events (8257B040) start a slot of the owner's fade object (+0x214;
  82D5BEB0) with arg1 seconds (lenient float 82AE9028). The object's update (82D5BB80) takes a fixed 1/60 s off each
  active slot per tick and posts the overlay alpha: FadeIn remaining / total (1 to 0), FadeOut elapsed / total (0 to
  1), flash a 0 to 1 to 0 triangle split at 0.5. A FadeOut that reaches 0 holds black (alpha 1) and posts
  cMsgEffectFinished(2); a FadeOut while held finishes at once; a FadeIn clears a held FadeOut. Other modes count 5
  ticks after 0, cancel (overlay off), and post their finish on the next tick. The event is done on the finish
  message for its own mode; undo cancels every slot (82D5C010); stop does nothing.
- Ours: `skate_core::presentation_fade::Fade` (slots, `start`, `tick`, `cancel_all`, `reset`; `FadeParams` step 1/60,
  end ticks 5, flash split 0.5 as mod-replaceable defaults). `presentation_run::Presenter` owns one shared
  `FadeHost` (whole 60 Hz ticks from the frame time, last alpha, finishes seen); `FadeHandler` registers for FadeIn and
  FadeOut; `Presenter::update` steps the fade, then the manager; `Presenter::fade_alpha` gives the alpha.
- The alpha is not drawn, and retail draws no overlay from it either (2026-12-09, research b1081): the one C++
  subscriber of cMsgFadeAmount (827A9CA0, poster 82D5C080 from the fade update 82D5BB80) feeds the post_fx color
  grade (827AAF10 -> 827AB790 -> 827F5450: the `functions_success` curve, then a blend toward
  `colour_matrix_success`, a warm tint). The shipped curve (x 0, 1, 5, 10 / y 0, 0, 1, 1) gives 0 for every amount
  0..1, so with retail data the screen does not change. The menu fader 825E6B30 (the real fade to black) is not
  called from it. The seconds come from the event argument, the step is a fixed 1/60 per sim tick (820849C8).
  Ported (2026-12-10): `colour_matrix::ColourRecords::success` loads colour_matrix_success and the functions_success
  curve (post_fx Hash_ED113C540D32B72D, Sk8::PointNegGraphData4); `update_grade` reads `Presenter::fade_amount` (the
  amount the last fade tick posted, None when it posted none, as 827AAF10 resets it to -1 after each record) and
  lerps the built matrices and the two distances by t = curve(amount) toward the success look (`blend_success`);
  zombie mode and the replay's looks win over it. With disc data nothing changes on screen; a mod's curve or record
  shows. Mods get the amount as retail scripts can (cMsgFadeAmount): `sdk.presentation.state` returns `fade_amount`, and
  `on_event {name="presentation_fade", amount}` comes each frame while a fade posts. Each replay frame records the amount (827AAF10 writes it into the frame
  record, b904); during playback the grade reads the frame at the cursor instead of the live fade (`replay.rs` `fade_amount`).
  NOT RETAIL YET: the NIS / +0xD5C 0x800 priority states of 827F5450 are not checked. No retail Lua listens (2026-12-10, b1081 status): no challenge state graph
  in db.big (41 graphs, 1530 entries) handles cMsgFadeAmount (0x859AECE8) or reads NormalizedAmount, and neither do
  miscload's challenge scripts (data/script, 34 .stategraph files).
- Tests: `presentation_fade` (FadeOut linear and held, second FadeOut at once, FadeIn clears held; FadeIn finishes
  six ticks after 0; flash; cancel and reset), `presentation_run` (a FadeOut group finishes when black, a FadeIn
  clears it, the lenient float).
- Laptop presentation-fade (2026-11-10 02:12): build OK, presentation_fade 4, presentation 4, tutorial 2 pass. The
  exported tutorial lists have no FadeIn / FadeOut event (most used: ShowTutorialCalloutHUD 172, SpeechNoWait 138,
  HideTutorialCalloutHUD 53, SFX 52, Wait 48, NIS 22, SetSimRate 22, TeleportLocalPlayer 19, RestoreSimRate 19), so
  no fade played in game; tut_sksc_01 with pass unchanged (Owned, no group stuck).

<a id="tutorial-hud"></a>

### Tutorial HUD (2026-11-10)

- Retail [data b858]: make_hud creates the tutorial's HUD group {ObjectiveHUD, TutorialInstructionHUD, OwnedItHUD};
  challenge_running shows ObjectiveHUD, the owned it banner shows at completion.
- Ours: the tutorial's ShowHud commands (only logged before; the desktop run showed no tutorial HUD) are now
  `tutorial_run::Action::ShowHud`; `challenges.rs` shows / hides `Component::OwnedIt` from them. Tests:
  `tutorial_run` (objective HUD requested on arrival, owned it banner at the end).
- Superseded 2026-11-18: the row texts are the objective definitions' title words (b947, already exported by
  `challenges.py` `objective_rows`; the dev install's challenges.json predated that code, a Refresh Game Files
  brought `title_id` / `display_in_hud`). tut_sksc_01 shows two of its 22 rows, in row order: `tut_sksc_01_33`
  ID_CHALLENGE_TUT_SCHOOL_03_OBJ_04 "Cross the finish line" (retail reuses lesson 3's string) and `tut_sksc_01_0`
  ID_CHALLENGE_TUT_SCHOOL_01_OBJ_01 "Skate through the gates" [data], as in the PS3 recording (2026-11-16, 11:40).
- Change (2026-11-18): the tutorial's ShowHud(Objective) shows the objective component; while shown, the rows come
  from `TutorialRun::objective_rows` (follow the leader's `ftl_host::objective_rows`: DisplayInHUD rows, title id,
  state) and the activity name line is the tutorial's title (`ChallengeHudState.activity_title`, answered by
  Objective_GetActivityTitle / NameVisibility; the recording shows "Riding On 4 Wheels" and no activity type line).
  Hiding the component clears both. Own the spot keeps no activity line.
- Checked (`.local/poc-tests/nis-run.ps1 -At 32`): after the lesson demo the panel shows "Riding On 4 Wheels",
  "Cross the finish line", "Skate through the gates" bottom right.
- Fix (2026-12-11): the rows' check boxes never drew, in any row state. The PS3 recording (2026-11-16 11-13-28, 11:33)
  shows empty boxes on the start pad. hudobjective2's SetObjective sends a row of type 0 to its `fraction` frame,
  which hides the box, check and X (row clip 47, depths 8 / 10 / 12); any other type gets the state frames
  [data]. The objective HUD component's constructor (82664B90) sets every row's type (+0x2F0 + 4i) to 1 and its
  state to 5 [code]. Our rows sent type 0 (research b844 had the two swapped, now corrected). Every row now has
  `hud_challenge::CHECK_ROW` (1). Test `an_inactive_row_draws_its_box_like_an_active_one` (data-gated): two rows
  draw two empty boxes at state 2 and 3.
- The row fill (82664CC8, vtable 823062A8 slot +4; read 2026-12-11) [code]: row i points at its objective
  (+0x300 + 4i); type = objective +0x504; state from the objective status +0x4F8: 1 -> 4 (disabled), 2 -> 2, 4 -> 3,
  8 -> 1, else 0, with a front end notify on a change. Ours mapped Inactive (1) to 2: now 4, as retail
  (`ftl_host::objective_rows`, test `hud_rows_map_the_objective_status_like_the_retail_row_fill`). A type 0 row is a
  counter: its text is objective +0x508 (SetFractionValue) over the attrib field FractionTotal, and a count up by
  exactly 1 posts sound / event 0xE1471C521B560B43. The objective constructor 82C726E8 sets +0x504 to 1, then to 0
  when the objective's attrib field FractionTotal (0x2B245EC6D20A64AA, short) is > 1 [code, laptop 2026-12-11,
  checked]; reset (82C73EB8) clears the count +0x508 only on such a row.
- Change (2026-12-11): counter rows. SetFractionValue (82C69418) takes ONE argument, rounded to an int, and stores it
  on the current objective (+0x508); SetFractionNumerator (82C601E0) does the same by index [code, laptop round 10,
  checked]. Ours took (n, d) into one value per group, which nothing read. Now: the export writes `fraction_total`
  per objective (`challenges.py`, FractionTotal 0x2B245EC6D20A64AA; 46 of 568 objectives above 1: tutorials 02 / 03 /
  04 / 07 / 10 / 11 / 12, 18 film rows, 17 Hall of Meat rows); `DataObjectives` keeps a count per objective (all
  resets clear it, a single reset only on a counter row); `ftl_host::objective_rows` makes such a row type 0 with
  the text `#count/total` (821F5230 `#%d/%d`; `#` = literal text), no clamp. Test
  `set_fraction_value_counts_on_its_own_objective_and_a_reset_clears_only_counter_rows`.
- Change (2026-12-11): the counter tick. 0xE1471C521B560B43 goes to Audio::TheAudioSystem (DAT_830CFDC4) vtable +0x2C,
  PostMsg_PlayMenuSound 82482B10: a front-end sound [code, laptop round 11]; in our audio manifest that hash is the
  `fe` record `subobjective_success` (id 392). `hud_challenge::counter_ticks` (called from `scoring_hud::advance`)
  plays it once per counter row whose count rose by exactly 1 (a jump or a drop is silent, as retail). Test
  `a_counter_row_ticks_only_on_a_rise_of_exactly_one`. [inferred] a row that is new or shows another objective does
  not tick. Films, photos and follow the leader (`ftl_host`), Hall of Meat (`hom_host`) and the lessons
  (`tutorial_run`) all build their rows through `objective_rows`. Since 2026-12-30 they call `group_rows`, which lists
  the goals by the retail rule (see "Which goals are listed").
- Fix (2026-12-11): with Inactive drawn as disabled, the second start-pad row of tut_sksc_01 ("Skate through the
  gates") drew dim (capture startpad3). Cause: our ActivateChallengeStartObjectives activated row 0 only
  [inferred]. Retail (82C61158, b934) sets every row of the group whose ActivationMode (D7332063BE5CC0EB) is 1 to
  status 4 directly [code]. Before that, the group's activate pass (82C6D168, from Objective_ResetAll 82C6F430 and
  per new objective in MakeObjectivesFromGroup) runs every row through 82C75850 in flow mode 0 (the tutorials'
  ObjectiveFlow (0, 1), b858): a pending mode-0 row goes to 4, any other mode to 2 [code, laptop round 8 2026-12-11,
  checked]. So a start = that pass (`activate_all`), then the mode-1 rows active (`Group::start_active`), in
  `DataObjectives::activate_first`; a mode-0-only group (tut_sksc_09) is all active. Test
  `the_challenge_start_activates_every_mode_1_row`. Flow modes 1 / 2 (windowed passes) followed the same day (next
  item).
- Change (2026-12-11, core only): the windowed flow passes. `Group::activate_flow(mode, count)` ports 82C6D168's
  modes from b934 [code]: mode 1 activates the first `count` (min 1) rows the activation accepts (a complete or
  failed row does not use up the window) and turns every later armed or active row back to inactive; mode 2 tries
  the first `count` rows in list order and leaves the rest. Test `the_flow_pass_windows_modes_1_and_2`. The source:
  guess_Objective_BuildGroupList 82C6CD28 stores one u64 at group +0x60 (`std` at 82C6CDB4: mode high word, window
  low word), passed from 82C60700, which sets the local to 1 (mode 0, window 1) and fills it from attrib
  CE53161A0E754F51 = hash64("ObjectiveFlow") of the challenge row (A4F35B159D7432B5) [code, laptop round 18,
  checked]. The export now writes `objective_flow` per film / photo / FTL / HoM and tutorial row (inherited from the
  family rows; scratch export 2026-12-11): films 20 (0,1), film_indu_02 (0,4), film_indu_03 (2,6), film_anyw_11
  (1,1), 9 anywhere films (1,2); photos 22 (0,1), 10 anywhere photos (1,1); HoM 20 (0,1), hom_univ_04_sp (1,1),
  hom_dwtn_03_sp (1,4), hom_indu_03 (1,5); tutorials 01 / 03 (0,1), 06 / 08 / 09 (1,1), 04 / 07 / 11 / 12 (1,2),
  05 (2,1), 02 / 10 (2,2). `DataObjectives::set_flow` / `activate_flow` run it (test
  `a_windowed_flow_activates_only_its_window`). The pass runs again after a completion: PostMsg_AllObjectiveComplete
  82C6F7D8 calls it (82C6F8AC) whenever a row completed, from CompleteObjective 82C6F8C0 and the evaluation loop
  82C6E4B0; a failure alone does not [code, laptop round 19, checked]. Its five callers: ResetAll 82C6F430,
  ResetAt 82C6F4D0, CreateFromCollection 82C6D070, SetTargetAndActivate 82C6D4D8, 82C6F7D8. Ours: `Group::flow`,
  the pass after any `Completed` in `handle_with` (test `a_completion_moves_the_flow_window_on`), and the flow pass
  in the start (`activate_first`), `reset` and `activate_flow`; films, photos, FTL, HoM (`load_groups`) and lessons
  (`MakeObjectives`) set it from the export. Every reset binding runs the pass: ResetAll 82C6F430 unconditionally
  (82C6F4B8, after every row's reset, state 1 and ClearVars), ResetAt 82C6F4D0 when the index is in range (82C6F520);
  Reset.ResetAllObjectives 82C63FC0, Objectives.ResetObjective 82C613A8 and Flow.ResetObjective 82C63200 only choose
  Objective_Reset's booleans [code, laptop round 20, checked]. Ours now does the same in `FlowCommand::ResetAll` (also
  clearing the variables), `FlowCommand::Reset(i)` and the lessons' `reset_only`. The master objective (group
  +0x48): guess_Objective_SetTargetAndActivate 82C6D4D8 stores the target at +0x4C and, if none yet, appends a new
  objective built from the default collection (class 59A34A6C5074F88A) row `global_points_objective` (string
  820B86D0); MakeObjectivesFromGroup 82C60CC0 (82C60F90) and 82C60700 (82C60964) call it when the group row's
  PointRequirement (0C0CFEFB9FC6EB73, checked = hash64) is > 0, and the binding Objectives.AddPointsObjective 82C619B8
  does it on demand. In the pass it never takes a window slot and is activated after the rows; its
  cMsgObjectiveActivate carries byte 1 (rows 0) [code, laptop round 21, checked]. cMsgObjectiveActivate (0x72DCD7A9)
  fields: +0x10 ObjectiveGroup, +0x14 ObjectiveIndex, +0x18 IsPointObjective (LuaBridge_Push 82398358, strings
  822F3708); posted only by the pass 82C6D168 and Flow.ActivateObjective 82C630A0 (IsPointObjective 0, only when
  UpdateState returns 1); no native subscriber, only the script bridge (823C64E8 / 823984A8) [code, laptop round 22,
  checked]. So any reaction to an activation lives in the challenge graphs (our `Event::Activated`). Ours: own the spot applies the
  points gate natively (`challenges.rs` `bank`), as before. The default row (main bank, class 59A34A6C5074F88A):
  activation 0, trigger bytes 1 and 4, completion `GetGroupAccumulatedPoints >= GetGroupPointsRequirement`,
  PointsValid false, title `#Global Points Objective`. The export now appends it (`master: true`) to the
  film / photo / FTL / HoM groups whose PointRequirement > 0 and writes `owned_points` / `killed_points`
  (2026-12-11 scratch export: only 9 HoM groups; the film and photo groups with a requirement, such as
  film_indu_02_2, are not the challenges' owned / killed groups). Core `Group::master` keeps it out of the flow
  window and activates it last (test `the_master_objective_sits_outside_the_window`). 9 HoM rows complete on
  `GetAccumulatedPoints >= GetGroupPointsRequirement`; their points come from each bail (below). The writers of objective +0x2BC [code, laptop round 23,
  checked]: Objective_Reset 82C73F80 (clear); Objective_PointsValid 82C75690 (+= the line score when PointsValid holds,
  from SequenceComplete 82C6DB50 on a cMsgSequenceComplete with bytes +0x28 / +0x29 both 0); Objective_Evaluate
  82C752A8 (when obj+0xF88 is set: clear it and add the trick state's block 15 +0x6C once, no PointsValid). obj+0xF88 =
  ObjectivePoints.AwardSequencePointsImmediately's OptBoolean(1, false) (82C653D0); ours treated a missing argument as
  true, now false (the one data use, photo_univ_02, passes true). No HoM row calls it, so their points must come
  through SequenceComplete. cMsgSequenceComplete (0x781C092D) fields: +0x10 PlayerID,
  +0x14 SequenceScore (block 15 +0x6C, the same word the immediate award adds), +0x18 StartVisualGameTick, +0x1C
  StartTick, +0x20 TotalTrickCount, +0x24 StoredTrickCount, +0x28 Wipedout (= block +0x3923 == 0, cleared when the
  update bailed), +0x29 UsedSessionMarker, +0x2C StartSimGameTick; one poster, Score_DispatchPlayerEvents 82DF0878 on
  block +0x3922 [code, laptop round 24, checked]. A bail-ended line is Wipedout, so 82C6DB50 skips it. The HoM path
  [code, laptop round 25, checked at the dump]: guess_Objective_OnWipeoutOver 82C6D890, for a list whose +0x40 matches
  the message's player and whose group byte +0x218 is set (BuildGroupList 82C6CD28: playlist field
  0x02B828CCDB4785E4 == 0x1F, the Hall of Meat type [inferred]), adds the player's scoring block +0x34DC (the bail's
  total: HoMWipeoutScorer_ScoreAtBailClose 82DADC48 writes DamageScore + BonusScore there once, called from
  82DAE4F0 on the in-bail falling edge right after +0x3936 is set [code, laptop round 26, checked]; block 15's reset
  runs first in FinishFrame and the queue drains after the step, so the handler reads the fresh value) through AddSequencePoints 82C6F2B8 (PointsValid per row), then evaluates (82C6E4B0). A fourth
  source, cMsgPointsAwarded 0x071DE273 (82C71ED8), adds msg +0x14 to every matching group (not ported); its one
  poster is Score_DispatchPlayerEvents 82DF0878 (82DF123C) when block word +0x88 > 0, with +0x14 = that word [code,
  laptop round 26, checked]. Block +0x88's one writer is
  Score_ScoreHolder_PublishToOutput 82DA6630 (store 82DA6818): (int)max(holder +0x24, holder +0x20) - holder +0x34
  [code, laptop round 27, checked]; no Lua binding writes it. The holder fields [code, laptop round 28, checked]:
  ScoreModule_Update 82DA33E0 sets +0x34 = +0x20 (and +0x24 = 0) at the start of every score step (82DA3574);
  RewardAirSequence 82DA6468 adds a banked air to +0x20; PublishAndResetAirSequence 82DA6538 sets +0x24 = the line's
  final score (also block +0x6C) at line end and clears +0x20. So block +0x88 is one-shot: the points banked in that
  step, and at line end the remainder; over a line it sums to the final score. cMsgPointsAwarded thus delivers a
  line's points step by step, cMsgSequenceComplete the total at the end; its handler adds only to groups with byte
  +0x44 set. Group +0x44 [code, laptop round 29]: 1 at creation
  (BuildGroupList 82C6CD9C), switched only by guess_ObjectiveSet_SetActive 82C6CF90 from the chase marker toggle; no
  data sets it, so every live group takes both messages. A bail line ends through PublishAndResetAirSequence
  (caller 82DA37B0 / 82DA3AE0) with final = banked * a bail factor (module[0x14] +0x154), so +0x88 <= 0 and no
  remainder is posted [code; the bit 30 edge inferred]. AddSequencePoints' third argument is 1 from SequenceComplete
  and 0 from WipeoutOver / PointsAwarded; ours passes it as the PointsValid context's `sequence` (the HoM award now
  false; no retail HoM PointsValid reads it: they are `true` or EnteredVolume). AddSequencePoints 82C6F2B8 [code, laptop
  round 30, checked]: for each active row (state 4) it builds a context {+8 = the third argument, +9 = 0} and runs
  PointsValid 82C75690 (+0x2BC += points when it returns 1, then cMsgObjectivePointsAdded 0x85DBB90D); held rows
  (state 8) are scored only from SequenceComplete's held list, with +9 = 1. IsSequenceCompletePoints 82C65230 returns
  +8 (no retail data uses it); IsSequenceNewlyCompletePoints 82C652A0 returns +8 && +9. Nothing dedupes: a
  `return true` row (for example hom_indu_03_4) takes a landed line's PointsAwarded steps and then its total. Block
  +0x88 is also what our NPC reaction manager compares: `ScoringRuntime::reaction_score` returned the running
  max(last reward, banked), now the step's increment (`ScoreHolder::step_start` / `step_award`, test
  `the_step_award_is_the_points_banked_in_that_step`), so a skater's trick reaction fires in the step points bank,
  not on every tick a big line stands. The cMsgPointsAwarded handler 82C71ED8 [code, laptop
  round 31, checked at the asm]: for each group with +0x44 set and +0x40 == the message's player, AddSequencePoints(
  group, msg +0x14, 0, 0) (82C71F18..28) and nothing else: no evaluation, no activation. Score_DispatchPlayerEvents
  posts cMsgSequenceComplete before cMsgPointsAwarded (and cMsgWipeoutOver before cMsgWipeout). Ours (ported
  2026-12-11): `ScoringRuntime` keeps each score step's positive award (`take_awarded`), `Challenges::
  awarded_this_frame` hands them to the tutorial / FTL / film / photo / HoM feeds (`FeedInput::awarded`), which send
  `Message::PointsAwarded { score }` after the frame's SequenceComplete messages; core awards with sequence 0 and no
  evaluation (test `points_awarded_scores_without_evaluating`). Rows whose PointsValid is not guarded by
  IsSequenceNewlyCompletePoints (for example hom_indu_03_4's `return true`) now also take landed lines' points, as in
  retail. Ours approximates the step order inside one frame (all SequenceCompletes, then all awards).
  Held rows [code, laptop round 32, checked at the asm]: every +0x4F8 store goes through guess_Objective_SetState
  82C73FC8; state 8 = complete (EvaluateComplete 82C75400 returns -2 and sets 8). The evaluation loop 82C6E4B0 lists
  the rows completed in this call, and Objective_SequenceComplete 82C6DB50 evaluates byte 1 first, then
  AddSequencePoints(group, score, 1, that list), so held = "completed in this SequenceComplete's evaluation", as ours
  (`award(.., &completed, ..)`). When the completing ROW's byte +0x104 is set (82C6E5A8, r27 = the row),
  every other row of the group not yet complete (any other state) is first forced to 8 and held too
  (82C6E5B4..82C6E604). Row +0x104 = the first byte of attrib 0xBC7D59ECBB20868D (Objective_Ctor 82C73908; cleared at
  82C7281C, default 0, no binding writes it) [code, laptop round 33, checked]. Set on 15 retail rows (scratch vault
  probe 2026-12-11): tut_sksc_01_33, _02_13, _03_10, _04_0, _07_0; hom_dwtn_05_sp_0, hom_dwtn_07_sp_01 / _03,
  hom_univ_08_sp_00 / _00_b; otl_indu_02_tag_01_0 / _02_0 / _03_0, otl_univ_01_tag_01_0, otl_univ_02_tag_01_0.
  Ported 2026-12-11: export `completes_group`, `Definition::completes_group`, the forced rows complete (with their
  Completed events) before the row itself (test `a_completes_group_row_completes_the_rest_of_its_group`). The export
  carries it on 9 objective lists (tut_sksc_01 / 02 / 03 / 04 / 07, hom_dwtn_05_sp owned and killed, hom_dwtn_07_sp
  twice); dev install patched the same day (`patch-objective-fields.py completes_group`, backup
  `challenges.json.completes-group-backup`). hom_univ_08_sp was left out whole until 2026-12-12 (export report: "start locator hom_univ_09_startlocator: 0
  records"): its start, sign-up and all 31 objective volumes name `hom_univ_09_*` and sit in the hull
  `missions/hom_univ_09` (there is no challenge row hom_univ_09), not in `missions/hom_univ_08`. The exporter now
  takes the hull that holds a Hall of Meat's start as its hull when its own lacks it (as the contests already did
  for a start), so hom_univ_08_sp exports with its 31 volumes, 6 start slots and its two completes_group rows
  (needs Refresh Game Files). Open: the five otl_*_tag_*_0 rows are not exported as objectives because no own the lot activity is exported as a playable challenge yet (checked 2026-12-12: the export lists the 12 career lots with 102 children, 15 accumulation / 37 gap / 20 tag / 16 simultaneous trick / 14 trick list, but the children appear only in `own_the_lots` and `map_items`; `FAMILIES` covers own the spots only). Their completes_group rows follow once the activities export. GetAccumulatedPoints 82C65108 reads +0x2BC, GetSequencePoints 82C64FE0 +0x2B8, GetGroupAccumulatedPoints
  82C65188 sums +0x2BC; a whole-binary search found no other +0x2BC writer. Ours: `Message::WipeoutOver { score }`
  carries the closed bail's total (the career host closes it in FixedUpdate, before the feed's Update), and a group
  with `wipeout_points` (set by the HoM host) awards it before the evaluation (test
  `a_hall_of_meat_group_banks_each_bail_score_at_wipeout_over`). With that, `load_groups` now keeps the master rows
  and sets each group's requirement from `owned_points` / `killed_points`. A Refresh Game Files writes them; the dev
  install was patched on 2026-12-11 with `.local/tools/patch-entry-fields.py` from a scratch export (objective_flow,
  owned_points, killed_points; 635 challenges matched, 9 master rows appended; backup
  `challenges.json.entry-fields-backup`). Open: the master (points) objective activated last is
  not modeled.
- Fix (2026-12-11): a wipeout clears waiting rows' variables. The cMsgWipeout handler (82C71BD8) walks every row in
  status 2: a mode-4 row goes to 4, and any status-2 row whose tObjectiveTriggers (D4965ED3BD43EC44) byte 13 is 1
  runs Objective_ClearVars (82C75C48, b871) [code, laptop round 9 dump, checked]. Ours never cleared them.
  `DataObjectives::handle` now resets those rows' variables on `Message::Wipeout` (5 Hall of Meat rows in the export:
  mode 4 with byte 13). Test `a_wipeout_clears_the_variables_of_waiting_byte_13_rows`. The handler matches lists by
  message +0x10 = PlayerID and skips a message whose +0x14 byte IsAPhysicsTeleport is set (field names from
  LuaBridge_Push_cMsgWipeout 823A2550, strings 822F4480 [code, laptop round 12, checked]): a teleport wipeout arms
  and clears nothing. The one native poster is Score_DispatchPlayerEvents 82DF0878: it posts when the scoring
  block's "bailed this update" byte (PhysOut +0x3C, +0x3926) is set, PlayerID from the player's vtable +0x2C,
  IsAPhysicsTeleport = PhysOut_State (PhysOut +0x1C) byte +0x45 [code, laptop round 13, checked], which b1026 §4
  names the wipeout's auto-reset teleport request, our state flag 69. Ours: `FeedInput::physics_teleport`
  (`challenge_objectives::physics_teleport`) drops the Wipeout message on such a bail edge. Test
  `a_physics_teleport_bail_arms_nothing`. [inferred] our bail opens on the state 300 edge, retail on the scoring
  flag; they differ only if the two disagree on a frame.
  The scoring flag (+0x3926) is a one-update pulse: PublishOutput 82DA43C4 copies module +0x80, which
  Score_ScoreModule_SelectCollector 82DA4010 sets to (new kind == 3) only when the collector kind changes [code,
  laptop round 14, checked]. So the message rides the edge into the wipeout, as ours does.
- Fix (2026-12-11): WipeoutOver timing. Retail posts cMsgWipeoutOver from +0x3936, set by the HoM wipeout scorer
  (82DAE4F0) when its "in bail" byte +0x8B4 falls; in bail = state group 4 and PhysOut_State +0x44 and +0x45 both 0
  [code, laptop round 14]. So the bail ends when the auto-reset countdown or request starts, while the state is still
  the wipeout. Ours closed it on leaving state 300. Now `ObjectiveFeed` keeps the same "in bail" (`FeedInput::bail_reset`
  = state flags 68 / 69) and sends WipeoutOver on its fall, after that frame's first evaluation (a queued MsgBus_Post
  [inferred order]), so a row reading Wipeout.IsWipeoutOver (which also reads +0x44 / +0x45) still completes. Test
  `the_auto_reset_request_ends_the_bail_after_the_frames_evaluation`. MsgBus_Post 82B938D8 only queues (pooled event, DispatchNow 82B93960
  when a post-office drain such as 82481A98 consumes it) [code, laptop round 15, checked], so the handler runs after
  the scoring update, not inside it. GameSession_StepSimulation 8285C928 drains the Simulation post office
  (LockedDrain 8285C968) first and steps the worlds after (StepWorldsByMask), and GameSession_Update 826D78B0 drains
  it again after the step [code, laptop round 16, checked]: a message posted in step N is handled after step N's
  objective tick, before step N+1's. Ours now sends both Wipeout and WipeoutOver after the frame's first evaluation.
  The event bytes are one-step pulses: PhysOut_CopyFromDefaults 82DE53F0 copies the whole 0x3950-byte block 15
  back from its defaults (memcpy at 82DE5534) as the first call of the hi-LOD player's FinishFrame (82DB6EE8) [code,
  laptop round 17, checked], so +0x3936 posts once per bail, as ours. 0x49F84DD6 = cMsgLineTimerStarted (82387108), not used by objectives. Modes 2 / 3 (volume
  activation) are used by no exported row; they stay immediate.

<a id="presentation-speech"></a>

### Presentation speech (2026-11-10; b874 §2 / §3, b1014)

- Retail [code b874]: Speech (2) / SpeechNoWait (3) start 8257C308 map arg1 (speaker name) to an eSk8Characters id
  through a map built from the 104 names (TU3 0x82232694; SkateCoach 31, Reda 30, CameraMan 40), take arg2 as the
  speech id and call the speech system vt+0x3C(character, id, 0). Speech holds its group until cMsgSpeechEnded
  (payload +0x10 character, +0x14 id; posted when the stream ends, or at once when the line is not found, b1014
  status) or a 10.0 s timer (821963E4); SpeechNoWait finishes at once. Ids from 5000 take the NIS path (b1014).
- Data [data]: `data/audio/<lang>/nis.big` holds 927 bare `.sns` bodies `<char>_<id>_<CAT>-<TAG>_<take>[_360]`
  and `nisresident.big` one 8-byte `.snr` header each (532 (character, id) pairs; up to 12 files per pair).
- Ours: setup extracts the speaker names into `menu-tables.json` `speakers` (`skate_data::menu_tables::speakers`,
  checked on the TU3 image and the disc build: 104, same order; `menu_tables.py` requires them) and exports
  `private/audio/speech/nis.json` (926 lines: character, id, category, tag, take, x360, snr) with every line
  decoded to `speech/nis/<file>.wav` (`world_audio.nis_index` / `decode_nis`; mono 48 kHz, checked on three
  lines; not gated by the Ped Speech switch). `presentation_run::SpeechHandler` resolves the speaker and line,
  queues a `SpeechPlay` (`Presenter::speech_out`) and, for Speech, holds the group for the line's length capped at
  10 s; an unknown speaker or a missing line finishes at once (logged).
- Takes [code b1014, verified on the disc]: retail builds each line's take list from nisresident.big's file table
  in order (824A5A08: character = name chars 0..1, id = chars 3..6; 927 files, 626 lines: 490 with 1 take, 59 with
  2, ... one with 12; nis.big's order is the same). 82482130 plays them round-robin; at the start of each pass a line
  with more than 2 takes is shuffled with count / 2 random swaps (824821C0), so 2 takes alternate. `_360` takes are
  never preferred (no take has both). Ours: the export walks the resident table the same way (927 lines);
  `SpeechLines::pick` keeps the order and cursor per line, with a seeded xorshift in place of the global PRNG
  (82A8AF10). One stream: a request while a line plays does not play and ends at once (824A5568 posts Started +
  Ended); ours tracks `SpeechLines::playing`.
- Retail mix [inferred b1014]: 2D on the main cast's stream channel 0 (no actor or position); MixMap Obj:Speech input
  2 is raised while the scripted-dialogue state (+0x1BD28) is 2, which ducks the music.
- Playback: `game_audio::nis_speech` takes the picked lines (`Presenter::speech_out`), reads the wav on a thread
  (`nis-speech`), puts it in its own mixer bank (`skate_audio::world::speech::NIS_BANK`, beside the living world /
  main cast / announcer speech banks) and opens a 2D direct voice (gain 1, no position); while it plays,
  `WorldSpeech::scripted` raises MixMap Obj:Speech input 2 (the retail Global then ducks the music). Logged
  `AUDIO_NIS_SPEECH <file> voice ..`.
- Captions (2026-12-30) [code b1014 section 5, `menus-m6/subtitles.md` section 2]: a take whose text `SPEECH_SCRIPTED_<FILE>` exists
  shows it while it plays (824A9D38, message 0x61363201) and clears it at the end (824A54D0), with Video Settings > Subtitles
  on (retail's default is off). A page stays the `[ms]` in front of it, else 45 ms a byte plus one second; the next `[` starts
  the next page (825E0F60, 825D8B50). 807 of the 927 exported lines have a text [data]. Ours: `subtitles::TimedLine`,
  `presentation_run::captions`, drawn by the movies' own subtitle movie; the texts follow the player's language and a mod can
  replace them like any other text. Main-cast lines under id 5000 post no caption in retail either. Cutscene subtitles
  (SceneSubtitler, 8282A8F8) are not ported. Tests `subtitles::tests::a_timed_line_turns_its_pages_and_ends`,
  `presentation_run::tests::a_spoken_line_shows_its_caption_while_it_plays`. Not seen in game.
- Laptop presentation-speech (2026-11-10 12:01): build OK; Refresh Game Files 404 s (environment + audio redone):
  `speech/nis` 927 wav (732 MB), menu-tables speakers 104; menu_tables on the disc data 2, presentation 8, tutorial
  2, setup 12 pass. Startup `104 speakers, 626 lines`. tut_sksc_06: SpeechNoWait SkateCoach 5227 picks
  31_5227_TUT-JORD_1 (2.13 s), the mixer opens its voice 9 ms later; the second line 5213 4 ms later is refused
  (one at a time). tut_sksc_01: 5012 -> 31_5012_TUT-JORD_3 (5.08 s) plays. Runs muted: not judged by ear yet.
- Desktop run (2026-11-10 12:25, after Refresh Game Files, sound on): tut_sksc_01's SpeechNoWait
  SkateCoach 5012 played 31_5012_TUT-JORD_3 0.8 s after the tutorial started; the line was heard clearly
  ("You'll only need a couple of pushes to get up to speed. Coach Frank uses one." in the retail subtitle string);
  the callout followed 0.2 s later. No music played (the engine has no licensed-music player), so the ducking was
  not heard. The tutorial's objective HUD did not show in that run; `challenges.rs` handles its ShowHud commands now.
- NOT RETAIL YET / open: the line's gain and the main cast channel's stream DSP (ours: a plain direct voice);
  the `Unknown` speaker's AudioCharacterOverride; the per-character flag (2 / 3 / 0) passed with the
  line; setup exports the speech language it was run with (`world_audio.py` `speech_language`; doc 52).
- Coach Frank's quit line (2026-12-11, b1014 §1, 824A4EE8): while a line plays, every request is refused except
  SkateCoach (31) 5706, which stops the current line and plays next. The stopped line's Speech event ends with it
  (retail posts cMsgSpeechEnded for the stopped line). Ours: `SpeechLines::may_play` / `QUIT_LINE` in
  `presentation_run.rs` for both play paths (Speech events and the FE natives' `play_line`). A started-line counter
  ends a Speech whose line was replaced. Test `only_the_quit_line_cuts_in_and_the_stopped_speech_ends`.
- Tests: `presentation_run` (Speech plays and waits for the line, SpeechNoWait and an unknown speaker finish at
  once; takes round-robin, 2 alternate, more shuffle per pass); `skate-data` menu_tables (speakers on both builds); setup `test_world_audio` (line names),
  `test_menu_tables` (speakers required).

<a id="career-presentation-groups"></a>

### Career presentation groups (2026-11-10; b964 §5 step 7, R12)

- Retail [code, Ghidra 2026-11-10]: Events.ExecuteEventsAndChangeState (cfunc 827D16F0; binding name 821A7D18,
  table 82311734) hashes the target state name (FNV-1a 64), builds a callback object (vtable 82311908) and asks
  827D1480 for a group of the current state's events. No events: the state changes at once. Otherwise the group
  goes to the presentation manager (82DBACA0: start now or queue, up to 8) and the change happens in the callback
  when the group finishes (827D1420: graph vt+4 with the hash). With its second argument true and a global flag set
  it first calls 827CFC58 (clears pause reason 6 and some HUD bits) [code; purpose inferred]. DeferEventsAndChangeState
  (827D1970) builds the group with 827D1870 (callback 82311900), pushes it on a deferred list without starting it,
  and changes state at once.
- FIXED: ours changed state in the same call for Execute. Now `graph::Runner` holds the target (`Running::waiting`)
  when the state has events and `Runner::events_finished` / `Career::events_finished` enters it; `Request::Events`
  carries the target.
- One presenter for the game: `presentation_run::Presenter` is a resource (retail's singleton), updated once a frame
  by `presentation_run::tick` (unless a tutorial already ran it with its zero-time passes), with a finished-group
  list (`take_finished`). The career host (`career.rs` `run_presentation`) starts an Execute group
  `career/<graph>/<state>` (owner `career`) and calls `events_finished` when it finishes (at once if the queue
  dropped it); released deferred events start as `career/deferred/<n>` groups; GrantAchievement is a handler
  (`GrantHandler`) whose names the career grants. Without a presenter the old at-once path remains.
- Tests: `career::graph` (Execute waits for the state's events, a state without events changes at once).
- Laptop career-presentation (2026-11-10 11:27): build OK; core career 40, game career 5, presentation 6, tutorial 2,
  challenge 21 pass. Progression: 247 graphs, ChangeState none 244 / Execute 17 / Defer 27; 10 land on a state with
  events (Execute: press_photo_anyw_11, gpmm_starting, gpmm_billboard_photo, photo_anyw_01 / 11 / 21 / 31 / 41
  billboard celebrations; Defer: tut_skpk_univ_01 meet_photographers, ftl_univ_03). The tut_sksc_01 pass run starts
  none of them, so the wait is not seen in game yet (needs a photo billboard or tut_skpk_univ_01); it ends Owned,
  the callout hides with -20 at completion, save restored identical.
- Open: the 827CFC58 flag. Callouts reach the HUD whatever runs (`hud_challenge::show_callouts`, since 2026-12-31;
  before, only in lessons and races, so the University contests' tips after their flyovers never showed).

<a id="trick-done-and-began"></a>

### Trick done and began lists (2026-11-10; b863 §2, b865 §1 / §2)

- Retail [code b865]: the trick-done message 0x92CC9BBD (which the objectives' trick list and DidSpecificTrick /
  DidSpecificTrickGroup / GetNumTricksDoneInTrickGroup read) and the ThisFrame variants come from the ended list,
  filled only when a trick carrier completes landed (82DA5F98), and only for a trick that was announced first
  (rec+0xBE clear); bailed or unannounced tricks post nothing. BeganTrick / BeganTrickGroup (82C670D8 / 82C671D8)
  read the began list, filled on the announce edge (82DA5DE0).
- FIXED: ours fed the announce edge to the done reads, so a trick counted as done the moment it was announced, even
  when the skater then bailed. Now `ScoringRuntime` keeps both: `announced` (the began list, `take_announced`) and
  `done` (a valid carrier that completes landed and was announced, `take_done`); the tutorial passes `done` as its
  trick messages and ThisFrame list and `began` to the new BeganTrick / BeganTrickGroup (exact key, or any member of
  the group).
- Effect: tut_sksc_06's hint rows (Tricks.BeganTrick) now load; rows that ask for a trick count it when it lands,
  not when it is announced.
- Laptop trick-began (2026-11-10 09:31): build OK; challenge_objectives 1, tutorial 2, scoring 8, presentation 6
  pass. tut_sksc_06 loads 5 rows, 0 failure rows, 31 hint rows (was 0 hint rows); hint rows 2 and 4 fire at the
  start: callout 246 + 10 (key bs_5_o, ID_CHALLENGE_TUT_SKSC_06_HINT_03), then 10 (popshuvit,
  ID_TRICK_FLIP_POP_SHUVIT). BUG: the verify shot at 41 s shows no callout panel; gesture tips (10) draw nothing in
  game, as in the data-gated test, while text tips (12) draw.
- FIXED (2026-11-10): the generic HUD show / hide are SetState -10 / -20, not 246 / 236. The movie pushes them with
  the signed-byte action 0xB5 (our VM decodes it signed, `apt_vm.rs` 0xb5); b866's table read the unsigned dump, and
  b945 already noted 826678A0 sending -10. So our show never matched: text tips drew only because state 12 sets
  `mScreen._visible` itself; a gesture tip (10) stayed invisible. Found with a per-state trace in the data-gated test
  (show 246: mScreen stays hidden; 12: visible, 11 to 12 drawn units; 10: hidden, 0 units). Now
  `callout::STATE_SHOW` = -10, `STATE_HIDE` = -20, and the test asserts the gesture tip draws the menu set's
  gesture_item textures (desktop: passes).
- Laptop callout-show-fix (2026-11-10 10:18): build OK; presentation 6, tutorial 2, challenge_objectives 1,
  scoring_runtime 14 (data-gated included), the callout test pass. tut_sksc_06: -10 + 10 (bs_5_o), then 10
  (popshuvit); the shots show the panel with the right-stick gesture icon (RS, arrow) and "Pop Shuvit". tut_sksc_05:
  4 rows, 0 failure rows, 32 hint rows (was 0); its first tip (text, HINT_03) shows -10 + 12 and hides 10 s later.
- ObjectiveAir.GetTimeToGrind and IsDoingSpecificBoardAdjust (b1013, 2026-11-10) [code]: GetTimeToGrind (82C65E70)
  reads the air output: while +0x1BB is set (82DB6EC0 copies trajectory selector byte 9653, set when a grind is
  found on the center trajectory) it returns +0xB4 - +0xB0 (predicted contact time minus time in the air, seconds),
  else FLT_MAX (DAT_8206D108). Ours: `AirOutputFields` `flag_443`, `collision_time_180`, `time_in_state_176`
  (`skater.player_input.physical.air`), `api::NO_GRIND_TIME`. IsDoingSpecificBoardAdjust(n) (82C65FD0) compares n
  with the board adjust 82BE1AE8 copies from the animation packet (1 left, 2 right, 3 up, 4 down): ours
  `ScalarAttributeInputs::board_adjust` (`skater.animation_input.fields.board_adjust`), `api::BOARD_ADJUST_*`.
  Both now in `SkaterFacts` (its default keeps FLT_MAX). tut_sksc_05 uses `GetTimeToGrind() <= 0.5` and adjusts 3 / 4.
  Not proven (b1013): that 82C73E50's record is 82DB6EC0's player block; when our selector reset clears flag_443
  against retail's 82D67228.
- Grind.GetLastGrindLength / GetTotalGrindLength / GetMaxGrindLengthInSequence / GetTotalGrindLengthInSequence
  (b894 §1, 2026-12-10) [code]: on each GrindCompleted, 82C74528 sets every active objective's last length
  (obj+0x47C), adds it to the line's sum (+0x488) and keeps the line's longest (+0x484); SequenceBegin zeroes the
  two line values; a clean SequenceComplete (82C6DB50) adds the line's sum to the total (+0x480), so a bailed or
  marker line never reaches it; a full reset clears all four. Ours: `Records::{last_grind_length,
  total_grind_length, max_grind_in_sequence, total_grind_in_sequence}`, `Group::record_grind`, `FeedInput::grinds`
  (from `Challenges::grinds_this_frame`, the same counted grinds Grind_Length contests score), routed as the
  GrindCompleted message (mask byte 10). [inferred] The message's two gates (msg+0x14, msg+0x18 must be 0) are not
  decoded; ours sends only counted grinds. DidSpecificGrind (82C65A68): the message's two ids (msg+0x20 / +0x28)
  join the objective's list (+0xB10) once each; the call compares each id as a double with its number argument
  (anything else 0). Ours: `Records::grinded`, filled with the rail last ground (`ObjectiveFeed::last_rail`, the
  `[spline id, type signature]` IsGrindingGUID compares) [inferred: that the message's ids are these two].

<a id="presentation-sim-rate"></a>

### Presentation sim rate (2026-11-10; b900 §5, b902 §2)

- Retail [code b900 / b902]: SetSimRate (47) calls the sim controller's vt+0x7C with 1.0 / atof(arg1); RestoreSimRate
  (48) and SetSimRate's undo call vt+0x80 (rate 0). While the rate is set, the controller's per-frame update
  (8256E4F0) posts OnRequestSetSimRate {timestep, count 1} every frame; the Simulation (82857EC8) turns the timestep
  into a wall-clock tick rate (integration stays 1/60) and returns to 1/60 two ticks after the posts stop. So arg1
  is a tick rate: "30" plays at half speed, "45" at three quarters. The handlers' stop (82579B90) restores it too.
- Ours: `presentation_run::SimControl` (timestep, `restore`), `SimRateHandler` for both types,
  `Presenter::sim_timestep` / `reset_sim` (tutorial cleanup); the challenge system posts
  `SimulationRateRequest { timestep, ticks: 1 }` each frame into `CameraRuntime::presentation_rate_requests`, applied
  with the camera's requests by the physics clock (`physics/clock.rs`), not online (as the camera's).
- FixSkaterInAir, PauseSim / UnpauseSim, input restrictions and objective evaluation while paused: ported
  2026-11-21 ("The lessons' hold on the player" above). Open: whether our audio follows the slower ticks is not
  checked.
- Tests: `presentation_run` (a rate holds until RestoreSimRate or reset, an unreadable rate is ignored); the clock's
  own tests cover the 30 Hz period.
- Laptop presentation-sim-rate (2026-11-10 08:38): build OK, presentation 6, tutorial 2, clock 8 pass. All 22
  SetSimRate lists are hint rows (tut_sksc_03 objectives 8 / 10, tut_sksc_05 rows 5 / 6, tut_sksc_06 row 1) or
  failure rows (09, 11, 12): none fires in a verify run. tut_sksc_05 / 06 load 0 hint rows because their conditions
  call unported APIs (`Tricks.BeganTrick`; `ObjectiveAir.GetTimeToGrind`, `ObjectiveAir.IsDoingSpecificBoardAdjust`).
  Not seen in game yet.

<a id="tutorial-callout"></a>

### Tutorial callout (2026-11-10; b945 §2, b866 §1, b964 §5 step 6)

- Retail [code b945]: ShowTutorialCalloutHUD (type 20) writes the tutorialinstruction component's instruction
  (82D29B60): no key = a text-only tip (always marked changed), with a key only a new key or text changes it; the
  component becomes visible. HideTutorialCalloutHUD (21, 82578A80) writes key `none`, text `#` and makes it
  invisible. The component update (82667A70) sends hudtutorial's SetState: text only 12 on first show, 11 while shown,
  13 for `#` or after its shown timer reaches 10000; gesture mode 10, 11 for `none` / `tutorial_none`, hide for
  `clear` / `tutorial_clear`; 77 on a stance change.
- Ours, step 1: `skate_core::challenges::callout` (`Instruction` show / hide with a revision instead of the changed
  flag, `Panel::update` giving the states in order, plus the generic HUD show 246 / hide 236 when the visible byte
  changes; `CalloutParams.text_timeout` 10 s as a mod-replaceable default).
- Ours, step 2: ShowTutorialCalloutHUD / HideTutorialCalloutHUD handlers write the presenter's shared `CalloutHost`
  (instruction + panel; `Presenter::update` runs the panel and logs `PRESENTATION callout state <n>`); tutorial
  cleanup hides it (`Presenter::reset_callout`). `hud_challenge::take_callout` moves the states, the text and the
  resolved gestures into `ChallengeHudState.callout` (serializable; a running count so no state is sent twice);
  `Component::Tutorial` (hud2/hudtutorial) sends them as SetState in order and answers GetTutorialHalText (the text
  through the movie's language), GetTutorialGesturesButtons (`[count, gesture, button, connector, ...]`) and
  PlayerStance_IsRegular. Gestures: `TrickGuide::callout_gestures` (scoring_trick record slots, else scoring_tutorial,
  loaded by skate-data's trick guide reader; up to 4, until the first empty slot; button remap by stance), from the
  `TrickGuideData` resource the menu stage inserts.
- HUD imports (`hud_imports::HudLibraries`): hudtutorial imports "Gesture Item" / "Button Item"
  (source/controls/gesture_item, button_item2). The challenge HUD now loads every imported library from the menu
  movie set (with shared.json merged, as the menu stage does), links them into the movie, runs the libraries' root
  init actions first (class definitions, `Object.registerClass`), binds registered classes by linkage name, runs class
  constructors, and handles `createEmptyMovieClip` / `attachMovie` on its clips; imported shapes join the HUD's
  shape map with texture paths re-rooted at `../menu-movies`. prepare_hud.py writes HUD `exports` as bare ids, so the
  HUD side drops them from the import table.
- Stance (2026-12-10): PlayerStance_IsRegular is the player's natural stance (`SkaterAnimation::regular_stance`, CAS
  byte +120), set on the callout host every frame before the tutorial steps, so a stance change re-places the gestures.
- Tricks.IsStanceTrickGesturesFlipped (2026-12-28, research `b1182-tricks-menu.md`): hudtutorial turns on the gesture
  items' `mUseInGameStance`, which mirror the gesture when `!Tricks.IsStanceTrickGesturesFlipped()` [data]. Retail
  825C2D60 boxes 825DE940, which returns switch byte `[[FE+0xE0]+0x14]` == natural stance byte `+120` (stride 168,
  active player) [code, checked in the recomp code]: the negation of the button remap condition (sub_82619FC0).
  Ours: `skate_core::trick_guide::gestures_flipped`, answered on the tutorial HUD stage (`hud_challenge.rs`, `Tricks` now
  one of its host objects). The flip takes the live riding-switch flag (`SkaterAnimation::riding_switch`, set on the callout host
  each frame). The buttons follow the same flag: GetTutorialGesturesButtons 82661238 maps
  each through 82619FC0, which reads it (2026-12-30). The menus never reach this call (the Trick Guide
  mirrors through PlayerStance_IsRegular). Tests: `trick_guide::tests::gestures_flip_exactly_when_the_buttons_do_not_remap`.
- The 10000 timer is milliseconds [code, 2026-12-10]: TutorialCalloutHud_Update 82667A70 passes its time argument
  unchanged to 82667B58 (adds it to +0x34, hides past 9999). It is slot +0x10 of the callout vtable 82305D8C (slot 0 the
  deleting destructor 826599B0; the same slot as OtsHudComp_Tick in 82306170). HudManager_Update 82C0F870 calls every
  active component's +0x10 with its own dt, and its owner 825D8B50 passes dt = param / 100, the same dt it scales by
  0.001 (82063A48) to seconds for another call: a 10 s auto-hide, as ours does. In the data-gated test the movie draws no units after 246 + 10 (the label and the
  gesture item are set and visible), a test-side gap: in game it draws (below).
- Laptop tutorial-callout (2026-11-10 08:17): build OK; callout, trick_guide, presentation, tutorial, hud_challenge
  and the data-gated test pass. tut_sksc_01: the hint3 tip logs 246 + 12 at the hint and 13 exactly 10.0 s later;
  the shots show the retail panel ("Coach Frank Says", the coach portrait, "3 pushes = Max speed") on the right
  and nothing after the timeout. tut_sksc_11 (verify run, 40 s): no callout state (its gesture tips are failure rows
  and nothing failed), so the gesture row is not seen in game yet; it is covered by the data-gated test only.
- Tests: `challenges::callout` (gesture tip once and repeat no-op, stance 77; text tip 12 / 11 / timeout 13 / `#`;
  hide, clear stays cleared, none); `presentation_run` (callout events reach the HUD state in order, cleanup hides);
  skate-data `trick_guide` (scoring_trick / scoring_tutorial class hashes); data-gated
  `the_tutorial_callout_shows_its_text_and_gestures` (desktop 2026-11-10: label "Do a kickflip", then "Turn", hidden
  after 13 / 236; with the libraries linked, mcGestureItem0 visible for the kickflip tip and hidden for a text tip).

<a id="the-dpo-killed-it-time-and-position"></a>

### The DPO: killed it time and position (2026-11-08, b995 items 2a / 2b, b997 sections 1 and 2)

- Retail [data b982, code b997]: setup_heat sets DPO 1 when the heat has a KilledItTime (DPOSetTitle
  ID_CHALLENGE_RACE_KILLED_IT_TIME, DPOSetIcon KilledIt = 1, DPOSetFormatType Time = 2, DPOSetParams(0, KilledItTime);
  the dpo movie switches to its countdown mode on that title) and DPO 2 = ID_DPO_POSITION, Ints = 0, (1,
  NumCompetitors). run_heat's RacePassTimerUpdate (every 1.5 s, re-armed) puts the local place in DPO 2. The formatter
  `8266AF68`: numerator Ints / Points / Players a plain integer, Distance ID_COMMON_DISTANCE, Time the time text;
  denominator Ints ID_COMMON_NUMBER, Points ID_DPO_STR_POINTS, Players ID_DPO_STR_FINISHED, Distance
  ID_COMMON_DISTANCE, Time the time text. The movie shows "#" + numerator and the denominator as given; it never draws
  the icon (item 3).
- Ours: `skate_core::challenges::dpo` (DpoFormat with the retail values, `icon`, `numerator` / `denominator`,
  `time_text`, retail duration format); race_run emits `DpoKilledItTime`, `DpoPosition { of }` (Params.competitors = AI racers + 1),
  `RacePassTimerUpdate` (Params.pass_refresh_time 1.5) and `DpoHide` at cleanup_heat; `race_host` fills
  `DpoSlot { title, icon, value: DpoValue { format, numerator, denominator } }` and the place from
  `RaceTracker::rank`; `hud_challenge::dpo_texts` turns a value into the texts through the movie's language
  (`fe_language::format_string`). Own the spot still writes its texts directly (no value).
- The time text's digit counts (b1083, 2026-12-10) [code]: the language setup (82D0815C) stores the hash of
  `ID_COMMON_TIME_FORMAT`, whose text (`hh:mm:ss.ff` in English, also the code's fallback) the pattern parser
  8290E9F0 / 8290E8F0 turns into the descriptor; Dpo_FormatScore passes no flags, so a zero time is empty. Which DPOs a race shows (2026-12-10, race_shared
  setup_heat.stateenter read from the disc graph): single player with KilledItTime > 0 shows the DPO with the KilledIt
  time in slot 0, else hides it; then, only when TeamsEnabled (setup_code: single player = the row's Teams flag or
  SimulPlay; online = Online.IsTeamChallenge or SimulPlay), the position DPO (ID_DPO_POSITION, Ints, (1,
  NumCompetitors), team color): in slot 1 with DPOUseSecondDPO after a KilledIt DPO, else shown alone in slot 0. Four
  disc races have Teams (race_dwtn_03, race_indu_01, race_univ_02, race_univ_03); the other six show only the KilledIt
  time. Ours: `Params::teams` (the map item's `teams`, read by `race_host::load`), `Command::DpoPosition { of, second }`.
  No race script handler updates the DPOs after setup (the run_heat pass timer only plays the pass speech); native
  RaceStats_Tick does, every tick (below). Checked 2026-12-22 [data] (disc race_shared, race_based and default graphs, every handler): the only DPO calls are in setup_heat (DPOSetTitle, DPOSetFormatType Ints, DPOSetParams(1, NumCompetitors), DPOSetTeamColour); run_heat and its timer / trigger handlers make none, so a numerator change comes from native code: b1101 (2026-12-22, re-read the gate and call in the recomp code): the race stats tick 82560170 ends in 82560468, which every tick, when the DPO element +0x680 is set and the HUD element +0x67C has byte +0x232 (LeaderboardHUDInit arg 4 = TeamsEnabled) set, calls the DPO formatter 8266AF68(+0x680, place from 82560108, racer count +0x474, slot = simul ? 1 : 0). The flag +0x65D is StartRaceStats arg 3 = SinglePlayer, else SimulPlay (run_heat.stateenter @22-33), so a single player race uses slot 1. Recomp trace (2026-12-22, session b1101_team_race, Deadly Ditch from Completed > Team Challenges, standing still; hook DPOFMT on 8266AF68, category race): setup gives slot 0 and 1 (0, 75) then slot 1 (1, 6); from the start every tick 82560694 writes slot 1 = (place, 6) (5, then 6) and 8256071C writes slot 0 = (elapsed, max(75 - elapsed, 0)) up to (100.9, 0). Ours (2026-12-22): `race_host::race_stats_dpos` every race tick in run_heat when the position DPO is set (the pass timer no longer touches the DPOs). The recomp is not retail; on screen not checked.
- Tests: `dpo::tests` (position texts, time text), `race_run::tests::setup_heat_sets_the_two_dpos_and_racing_refreshes_the_position_every_one_and_a_half_seconds`, `race_host::tests::race_stats_move_the_place_and_the_killed_it_clock`,
  `hud_challenge::tests::dpo_values_become_the_movie_texts_through_the_language`.

## Change: race AI racers (`challenges/race_ai.rs`)

The AI side of a race (b978 port steps 5-6):
- Setup exports every challenge family's AI lines (research b969): `data/content/aipaths/AIPATH_Challenge_<set>.rx2`
  in `miscload.big` are RW4 arenas holding AIPATHDATA, the same objects as the city tiles, so they go through the
  same reader into `private/living_world/challenge_paths/<set>.bin` + `index.json` (the pack and index layout of
  `skater_paths`; the index's `districts` are the sets, e.g. `ch_race_dwtn_02`). 59 sets on the disc: the 10 race sets
  (8 to 51 lines, flags 7 / 0x47, as b969 counted) and the follow the leader, contest, film, photo and 1-up sets.
  `tools/asset_pipeline/living_world_skaters.py` `challenge_line_sets`; the existing outputs do not change.
- `crates/skate-core/src/challenges/race_ai.rs`: the line-up (82566740 + setup_code, b987 / b992: the player is id 0,
  AI ids 1.. take the row's competitors after a forward Fisher-Yates, at most 6 racers), the per-racer state the graph
  drives (PinAI / UnpinAI, StartLapPaths leg, StartPath, finish), the leg part of the line test (82456970, b972: flag
  bit 9 + leg keeps a line off that leg; no retail line sets it) and the race rubber band (8246F0F0, b969:
  `d = ETA(player) - ETA(racer)` ramps 0 at 2 s to 1 at 5 s, negative when the racer is ahead, the player flag caps it
  at -1) with the speed shape (82470830: `s + 0.3 s shape + 0.125 s factor`). The tunables are data (`BandTuning`).
  Tests: `race_ai::tests`.
- In play (`crates/skate-game/src/race_ai_host.rs`, driven by `race_host.rs`): a race with competitors loads its set
  `ch_<race id>` and the racers' looks (ai_characters `look` -> characters_marquee) and shuffles the line-up from the
  session's population seed. The run's commands carry race_shared's AI calls: TeleportToStart places each racer at
  its start slot on the line starting within 4 m (`replay::choose_line_from`, b972 §4; the racers placed before it
  count as riders, so the branch score's crowding term spreads neighboring slots over the lines) and pins it (a
  racer already out is replaced, RepositionAI). Racers ride only their set: the set's ids are their line filter at
  branches and line ends (`NpcLineFilter`, the challenge path filter of b972 §3; without it a racer took no line at
  its first line end and left, laptop run 2026-11-07). Clock and filter are attached when the racer spawns. Racers
  skip the ambient leave fade at a dead end (8246EA90 is the ambient skater's leave; a racer takes its set's next
  line instead [inferred]). RaceReset adds them to the tracker (AddPlayerToRace), RaceStart lets them go
  (UnpinAI + StartPath), RaceStop pins them, the end removes them (UnspawnAI) and their lines. Racers are the living
  world's challenge AI skaters (`LivingWorld::spawn_scripted`, retail kind 3): spawned through the normal records,
  kept apart from the ambient roster and its culling, and while one rides the ambient skaters stop
  (`TickInputs::scripted_skaters`, 8245C4A8). Every world tick their positions feed the tracker (ETA, rank), a split
  volume containing a racer moves its progress, the finish calls FinishPlayer and the run's OpponentFinished (so
  finishing behind one loses, b984), and the band adds or removes cursor frames (`NpcRaceClock`; held frames while
  pinned).
- Racers as full skaters: a racer is spawned at its own start slot (setup_heat's RepositionAI; `NpcRaceClock::start`
  = slot position and heading) on the line whose start lies nearest it, and switches to the physics tier there at once,
  placed facing the slot heading. While pinned (PinAI) its placement hold does not count down, so it stands still with
  no path following or stuck watch; on release the hold's last tick gives the spawn push along its line's node 0 step.
  The push test's "left its place" anchor follows a pinned racer, so the settling on its slot (0.3 to 0.6 m, laptop
  run C) does not refuse the start push.
  The slot placement lands onto the ground like a travel (`SkaterRuntime::fit_next_arrival`, retail fit-up `82598428`,
  b475): race_dwtn_02's slots are authored 1.8 m above the ground, and the racers dropped in from there before the
  push (laptop F1 burst 2026-11-08). Two racers may share a line (race_dwtn_02: 3 line starts, 5 slots) but never a point. Racers ride over the ambient
  cap, so placed racers without a body top up the loaded-body pool on the loader thread during the countdown and wait
  for it ("race rider waiting for a loaded body"); before, the two bodies over the pool size loaded on the game thread
  at the release (laptop 2026-11-08: 206 + 196 ms, a 410 ms frame). A released racer is a full skater at any distance
  and is never handed back for distance (retail races its AI as full skaters). There the line-end fallback of the physics tier
  applies (`82458968` mode 1: no set line within 4 m -> the nearest valid start at any distance, b972 §4), and the
  band moves the push speed instead of the cursor clock: the race host sets `NpcRaceClock::scale` =
  `shaped_speed(1, 0, factor)` (k2 = 0.125, the shape term `[pc+4]+0x34` unread and 0), the push target is the line
  speed times it before the avoid clamp (`82470830`, b969). Splits and finishes test the racer's deck position
  (`NpcSim::deck_position`), not its line sample.
- Test runs: `SKATE_PLAYER_ON_FOOT=1` keeps the player standing off the board: every placement (`SkaterRuntime::travel_fit`:
  race slot, teleporters, challenges, menus, mods) lands off the board, and the map spawn (built on the board) gets one
  off-board press at tick 30 unless a placement already put the player off it (`controls::step_off_for_test`). Before
  it the unattended runs' player rolled away on the board (all 2026-11-08 laptop runs), which moves the branch scores'
  player distance. Mods: `sdk.player.teleport{on_board = false}` (sdk/ENGINE_API.md).
- Laptop race_dwtn_02 runs 2026-11-08 (unattended, player drifting on the board): base replay-tier racers 4/5 finished (64.85 to
  70.93 s); physics-tier racers with own slots, start push and loader-thread bodies 4/5 (66.35 to 73.67 s), worst
  frame during the race 19.7 ms. OPEN: line `..00` ends at node 26 (about [376, 67, -9.5], after the node 17 jump)
  with no line of any kind starting within 10 m (`NPC_SKATER_CHAIN_FAR`: the nearest are ambient lines 10.5 m away
  and 5 m higher), so a racer that reaches that end chains to an unreachable start, goes lost and bails; whether
  retail's racers take a junction branch before it is not checked yet.
- History: before the physics tier, a racer that branched onto a side line with no set line starting within 4 m of its
  end stopped there (desktop run 2026-11-08: racer 3 at a race_dwtn_02 line end 41.6 m from the nearest start).
- (Reworded 2026-12-11: the gate ribbons, the leaderboard rows and the results rows of b995 item 6 are ported, see
  `race_host.rs` `gate_ribbons` / `leaderboard_rows` / `end_results`.)
- Change (2026-12-11): racers and contest riders use their ai_characters row's own profile. Retail resolves a
  challenge actor's AI profile through the row's +0 RefSpec (8284A248 -> 824FF028, b993 §2), free roam through the
  look's marquee `aiprofile`; e.g. `reynolds_race` wears `andrew_reynolds` (aiprofile `default`) but rides profile
  `reynolds_race` [data + code, b993]. The export already had `ai_characters.<row>.profile`.
  `race_ai_host::looks` returns an `ActorRow` {look, name_id, profile}; `spawn_scripted` takes the profile and it rides
  on the spawn record (`SpawnChoice::Skater.profile`, wire `WireChoice::Skater.profile`, so peers and replays get it);
  `NpcSkater.profile`; the trick table, slot tricks and landing skill resolve through
  `SkaterTrickProfiles::profile_name(look, own)`. A mod's trick override by profile name applies to the row's profile.
  Tests: `a_competitor_row_keeps_its_own_profile_apart_from_its_look`, the core spawn test (look + profile on the
  record), the world tuning trick test (own profile before the look's). Race-tuned profile values (research b1103,
  checked 2026-12-23): 913D / F83A / 0602 are the landing chances per trick difficulty tier (tiers 0..3 = 913D,
  F83A, 0602, F83A; 1DD7 scales them per half turn), read by AITrick_RollLandingBail 82460460 and already ported as
  `LandingSkill` (`npc_tricks.rs`). E518 (layout +372, runtime +32, clamped to [-1, 1]) has no reader found in
  TU3 (scans only; a trace of runtime +32 would close it), so ours has none either.

## Change: the end dialog (`challenges/end_dialog.rs`; research b920, b923)

Retail's offline end dialog is FE screen 4 (vtable 82302750), opened when a challenge graph calls
FrontEnd.OpenContinueRetryDialog (82854360): tutorials, lot activities and the objectives_shared families (films,
follow the leader, photos). Own the spot never opens it (b929: ownthespot_shared_mlui has no such call and no
hudcontinue / hudretry handler; its end_options only picks complete or restart, as `ots.rs` does). Rules ported to skate-core `EndDialog` (engine free):
- Four option slots, after a reset [10 Continue_Retry, 11 Retry_Quit, 12, 12] (825ECD18); graphs overwrite them
  with SetEndChallengeOption (82855548). 10 resolves to Continue on a pass and Retry on a failure, 11 to Retry / Quit
  (825ECF80). The count is the slots before the first 12 (825BC6A0).
- Movie (init 825F0CE8): a failure shows challengefailed_small (template 36); a pass with two or more result rows, or
  with the challenge's force flag (Bool 0x03B86F8338D5EC92, false in all shipped data), shows endchallengeoptions
  (33); otherwise endchallenge_small (34).
- Keys (825F12E8): A slot 0, B slot 1, X slot 2, Y slot 3, with no count check. Continue, Quit and MoreActivities
  close and post hudcontinue after the outro; Retry / Rematch post hudretry, after a pass behind the rematch confirm
  popup 217; ChangeDifficulty pushes FE 45 (825F13F8).
- Close (825F0F98) resets the slots unless the dialog was left for a settings screen.
- Lot activities (b923): pass with MoreActivities [10, 11, 18, 12], without [10, 11, 12, 12]; fail with both
  [10, 11, 18, 19], without MoreActivities [10, 11, 19, 12].
Option text ids (table 8221EB28) are `default_texts`, our data. Tests: `default_slots_resolve_by_result`,
`lot_activity_slots_and_reset`, `movie_choice`.

In play (tutorials): the run's end options emit `OpenEndDialog` (opened as passed, b920) and wait; `challenges.rs`
opens `EndDialogScreen`, the menu stage (`retail_menu_stage.rs`, `END_DIALOGS`) opens endchallenge_small or
challengefailed_small, shows it after its intro and maps Apt keys 2 / 3 / 5 / 4 to slots 0..3 (825F12E8). The pick
goes back to the run as HudContinue / HudRetry. `end_dialog_host.rs` answers Mission.GetNumEndMissionOptions /
GetEndMissionOptionText ("#" + text id) / GetWinState / Results_GetKilledIt / GetTitle and
HUDComponents.Results_GetNumPlayers (0: our families write no result rows, b925). Logged `SKATE_CHALLENGE end dialog`
and `RETAIL_MENUS end dialog slot <n>`. Test runs: `SKATE_VERIFY_TUTORIAL_PASS=1` (with `SKATE_VERIFY_TUTORIAL`) completes the objectives once they evaluate, so the dialog and the career's reward chain run unplayed; `SKATE3_RETAIL_MENUS_KEYS` presses through them. Laptop runs 2026-11-07: the dialog draws (endchallenge_small; its movie path must match the exported key's case, the
stage's lookup is case sensitive), its buttons read the localized option texts (text natives answer `#` + the
localized text), its title comment comes from the movie's own `Math.random()` pick, and A picks Continue and completes
the tutorial. On by default since 2026-11-14 (desktop verify, tut_sksc_01 with `SKATE_VERIFY_TUTORIAL_PASS`: the dialog
draws, A continues; `SKATE_RETAIL_END_SCREENS=0` turns it off); without the movies the run continues at once. NOT
RETAIL YET: Retry after a
pass skips the rematch confirm popup 217; retry's fade and music restart (b923 §3) and ChangeDifficulty (FE 45) are
not ported. Own the spot has no dialog in retail either (b929).

## Change: the sign-up poster (`challenges/poster.rs`)

Research b932, b935, b939. Retail shows a poster before a single challenge starts: FE screen 0x1B (the lot list's
screen) on page 0, template 23 SignUp_Poster, movie `challenge/challenge_signup`, movie state 20 (a lot row gets
state 10, the lot list). A on it starts the challenge (825EE188 -> 82D52B60); B closes it and cancels the pending
sign-up (82D52C98). Retry and the pause restart never show it, and an activity picked on the lot list (a chained
start) skips it (b939). Rules in skate-core `Poster` (engine free):
- The CIC menu (825C1E88): Start first, then Pick Teammates when career teammates are usable, then Sign Up Co-op
  when the challenge is co-op capable; `#NO OPTION` alone when the team gate (825EE7A8) fails.
  SetCICMenuOptionIndex stores 2 for entry 1 without teammates (index 2 always means co-op).
- Keys (825ED410): A on Start (gate passed) starts, A on Pick Teammates opens its page ("Team contests"), B cancels;
  the first accepted start or cancel locks the poster.
Tests: `options_follow_the_team_and_coop_flags`, `entry_one_without_teammates_is_coop`,
`a_starts_b_cancels_and_the_first_press_locks`, and the host's `natives_answer_from_the_view`.

In play: one challenge in reach plus D-pad Up opens `PosterScreen` (`challenges.rs` `sign_up`) instead of starting at
once; the menu stage opens the movie, shows it after its load / intro call (or the same 30-update fallback as the end
dialog), posts state 20, sends A / B to `PosterScreen::press` and every other key to the movie. `poster_host.rs`
answers SignUpPoster.GetSignUpTitle / GetSignUpDescription / CanSignUpToChallenge / GetCICMenuOptions /
SetCICMenuOptionIndex / GetCICMenuOptionIndex / IsCompetitorChallenge / GetCompetitors, the poster's Mission natives
(owned, killed, killable, rewards, teammates, competitors) and HUDComponents.SignUp_GetNumObjectives /
SignUp_GetObjectiveTitle. Logged `SKATE_CHALLENGE poster <id>`, `RETAIL_MENUS show poster`, `RETAIL_MENUS poster key`.
Data (research b947): the export adds `description_arg` (Int8 0x0AF3F024F18EAB9D, the description's one "%d"
argument) and `objectives_enabled` (Bool 0x858D73CD6085C8EC) next to `description_id`; killable (827CDA70: type 0x13
or a non-empty ObjectivesKilledIt) and the owned / killed board sales (OwnedItReward / KilledItReward +4) come from
the career's `progression.json` (`killable`, `challenge_rewards`); own the spot objective titles are
`ID_OBJECTIVE_BEAT_SCORE` with the owned / killed point requirement (8264D130, type 9). Arguments are printed as
plain decimals before substitution [the substitution itself inferred]. On by default since 2026-11-14, its own
switch (`SKATE_RETAIL_POSTER=0` turns it off; the end dialog and reward screens are on by default too).
Desktop verify 2026-11-14 (ots_dwtn_03, `SKATE_VERIFY_CHALLENGE`): the press opens it and it draws (title, description,
Kill it objective, reward, B Decline / A Accept); test `apt_stage::tests::retail_sign_up_poster_draws`. Before, with the
poster off, a D-pad Up in a sign-up sphere started the challenge at once, so returning to a session marker (LB + D-pad
Up) near a spot started it (play session 2026-11-14: two unwanted attempts, each ending in the leave countdown). The log now has `SKATE_CHALLENGE sign-up press` and
`SESSION_MARKER placed` / `returned`. The co-op bonus is online only (0 here); the killed objective row
is shown when the killed points are above 0 [inferred stand-in for a non-empty ObjectivesKilledIt]; no teammates or
co-op offline, so Start is the only option. Several challenges in reach keep our pick
popup; the map's Sign Up is in `challenge_map.rs` (retail's arrival path skips the poster, b913).

## Change: player autopilot (`autopilot.rs`; ours, not retail, 2026-11-08)

- Why: a testing aid for challenges and the career (the brain attempts a challenge and the result is logged), and a mod
  surface (scripted sequences). Retail has no player autopilot; the brain it runs IS retail's NPC skater AI (doc 26e).
- How: the brain does not press pad buttons; it gives a body the AI record (`SkaterRuntime::ai_physics`), its trick
  signals (`PlayerControls` intents) and `ai_driven`, all on the player's own types. The autopilot spawns a scripted NPC
  skater (`Possessed`) and `possess_in` / `possess_out` (around `npc_sim::simulate`) swap the player's physics context,
  runtime, controls and camera into its `NpcSim` and back (`npc_sim::swap_player`, `GamePhysics::swap_player_context`),
  so the brain and its step run unchanged on the player; scoring, challenges, career and camera see a normal player.
  The player's own controls and physics step stand down while it drives; one arming tick avoids a double step.
- Start (ours): the nearest node of any line within 30 m, a node heading away from the player counting 10 m farther,
  never the last two nodes; the NPC is pinned at the player's spot like a racer at its slot (it takes a body at once, at
  any distance) and released once it holds the player. Retail starts AI skaters at a line start.
- Guards: the possessed NPC's body never goes to the pool while it holds the player's (`pool_from`); prop ownership
  stays with the main physics during the swap, so the autopilot pushes no props (NPC steps never do); the possessed NPC
  is hidden and silent (the player is drawn and heard); it does not avoid its own body, and other NPCs avoid the player,
  not its hidden line sample (`npc_avoid`).
- Speed (ours): the record's velocity step (flag bit 28, `82C05868`, up to 0.2 m/s per tick toward the recorded
  skater's velocity) is dropped for the autopilot (`ai_record::without_speed_pull`); position and facing still steer.
  With it the player gained speed uphill with no push (desktop Industrial runs: 2.4 m/s over 12 ticks on a 12 %
  rise, no push); without it every ground speed-up in a 3 min Industrial run has push ticks or a downhill, at the same
  pace (843 m at 6.0 m/s vs 908 m at 6.1 m/s). `NPC_SKATER_SPEED` now counts the push ticks in its window.
  The laptop recheck (autopilot-speed-20261108-2133) left three more launches, now off for the autopilot too: the spawn
  push after the handover and after every bail respawn (0 to 4.6 to 6.9 m/s in a few ticks; it now pushes off,
  `NPC_SKATER_PUSH ... none: the autopilot pushes off`) and the recorded jump arc (`with_trajectory`: the recorded
  skater's launch speed, 4.5 -> 10.4 m/s going up); its jumps use its own ollie physics. Desktop DownTown 3 min after:
  926 m at 6.2 m/s over 14 lines, 4 bails.
- Jumps (ours, `skate-core` `living_world::autopilot_brain`, rules in `JumpRules`): the laptop recheck of the change
  above (autopilot-launch-20261108-2158) showed 0 pushless ground rises, but more bails, mostly from the air (DownTown 4
  -> 6, 1 -> 3 from the air; Industrial 2 -> 5), with takeoffs 2 to 4 m/s under the recorded jump speed: retail stops
  pushing 40 frames before a trick and its NPCs get the rest from the speed pull. Now, within 240 recorded frames of a
  jump, the autopilot pushes toward that jump's recorded flat takeoff speed and keeps pushing until 12 frames before it
  (`jump_ahead`, `push_target`, `trick_cuts_push`); the recorded arc is used again only when its own flat speed is at
  or above the recorded takeoff speed, so the arc never adds speed (`keeps_arc`). 45 frames before a jump and under
  85 % of its takeoff speed, it switches to another line whose node is 1 to 12 m ahead, at most 4 m to the side (the
  brain's lost radius is 6 m), within 2.5 m of height, heading its way within 45 degrees and whose own next jump its
  speed can make (`should_switch`, `switch_line`), on the next tick through the brain's own cursor restart; with no
  such line it tries the jump. A push adds about 2 m/s per push at walking speed but little above 8 m/s, so jumps
  recorded at 10 to 12 m/s (built from hills) are out of reach on the flat. Logs: `AUTOPILOT_JUMP` at every takeoff
  (flat speed, the needed speed, arc used, approach ticks below it, ticks pushing, why the others did not push),
  `AUTOPILOT_SWITCH` per switch decision. Desktop DownTown 3 min (the runs repeat tick for tick): before 3 bails at
  6.16 m/s, with the push to takeoff speed and the arc rule 6.38 m/s, with the switch at 45 frames 6.46 m/s (3 bails,
  1 from the air, 4 switch decisions, 2 switched). Deciding at 90 frames with a 20 m radius switched 11 times, left the
  path (LOST) twice as often and fell to 5.05 m/s; with the 4 m side limit at 90 frames 4.90 m/s: kept at 45.
  Laptop (autopilot-jumps-20261109-0029, against 9a93bbe1): bails 13 -> 8 and air bails 6 -> 3 over the three maps at
  the same speed; but 3 of 17 switches were lost at once (the new node 8 to 11 m away), one switch came at the takeoff,
  one mid-grind onto an 11 m/s uphill line, and a stopped autopilot climbed 3 m up a 20 % slope with no push. Now a
  switch needs the node within 5 m in all (under the 6 m lost radius), 15 to 45 frames before the jump, riding
  (PhysicsGround), and a recorded speed at most 1.5 x its own (at least 3 m/s); and the record's position step keeps
  only its flat part across the line (`ai_record::sideways_position_step`): it steers onto the line but never carries
  the board along or up it. Desktop 3 min after: Industrial 5.20 m/s, 3 bails, none from the air, no switch lost;
  DownTown 7.14 m/s, 0 bails. One flat pushless rise left (Industrial, 3.3 -> 5.5 m/s in 7 ticks, on the path).
- Races (ours, 9ecd94c7): on every race start (`TeleportToStart`, counted in `Races::placements`) the brain lets go
  of the player, waits 10 ticks for the slot teleport to land and engages again at slot 0, picking only the race's own
  lines (`PopulationState::scripted_lines`, the AI racers' set); it is held at its slot (`NpcRaceClock` not moving)
  until `RaceStart` (`Races::started`) and races with no rubber band (it is not one of the AI racers). Splits and the
  finish fire from the player's own body as always. At the end it logs `AUTOPILOT_RESULT race=<id>
  completion=<..> time=<s> place=<n> brain=<look>` and goes back to an ambient line (the race's lines leave with it).
  Dev: `SKATE_CHALLENGES=1 SKATE_RACE=<id> SKATE_AUTOPILOT=1` on the race's map. Not run yet in a race (the desktop
  install had no challenges export; refreshed 2026-11-09).
- Teleports (ours): the player's deck moving more than 10 m between the brain's step and the next tick (any teleport
  outside the brain: `--teleport`, the teleport menu) restarts the brain where the player arrived; the brain's own
  bail respawns do not count. Before, the laptop's Mega-Park run (autopilot-megapark-20261109-0733) engaged 11 ms
  before `--teleport` landed, found itself 315 m from its line and walked for 108 s until a bail respawn put it back.
- Race fixes (2026-11-09, laptop autopilot-races-20261109-0812 and desktop runs): a line switch only picks the
  race's own lines (`switch_line` gets `PopulationState::scripted_lines`); a simulated skater's branch and line-end
  choice now honors its challenge line filter (`NpcLineFilter`; before, the simulated path used only the per-character
  lines and chained the autopilot off the course); the autopilot's line clock is held while it waits at its slot (as
  the AI racers' `NpcRaceClock::held`), so at GO its line has not run 30 m ahead. `AUTOPILOT_RESULT` gains
  `outcome=won|lost|time up` (the record's completion is 0 for a lost race too; retail has no lost value). Desktop
  after: race_dwtn_01 2nd in 109.47 s (Busenitz 90.07 s), race_univ_01 3rd in 89.73 s (Haslam 71.32 s, Drehobl
  77.17 s), both on the race lines to the finish.
- Learning from bails (ours): two bails on one line within 60 s and the autopilot leaves that line for the nearest
  other line (`AUTOPILOT bailed <n> times on line ... leaving it`); not in a race; a teleport or race start clears it.
  It came from Danny Way's map, where it respawned onto the mega ramp lines at a standstill and bailed 9 times in 2 min.
- Pumping: the autopilot pumps down slopes (doc 26c "DLC map lines and opt-in pumping").
- Wedges (ours): moved less than 3 m in 6 s while riding (not bailed, not held at a start) and it gives the spot up
  (`AUTOPILOT wedged: ...`): outside a race the line joins the avoided lines, and it picks the nearest other line; in a
  race it picks the nearest node of the course again. For the curb lip and planter ledge wedges of the laptop runs.
- Direction (2026-11-09): the autopilot is meant to play like a capable but imperfect player that still makes
  mistakes (it is a test aid); it is not tuned to dodge cars.
- Line lists in free roam (ours, a test aid): `SKATE_AUTOPILOT_LINES=<id>,<id>,...` starts on the first line; when
  the brain leaves the current line (line end, branch, re-pick) the player is teleported to the next line's node 0 and
  the brain engages there; the list loops (`AUTOPILOT_LINES left <id>: line <k> of <n> <id> at its start [...]`). Not
  in a challenge with its own lines. Desktop DownTown 160 s with three lines: two full loops; line `...68a2` wedges at
  nodes 30-35 every pass (a repeatable spot for the wedge rule).
- Dev: `SKATE_AUTOPILOT=1` engages at the start, `SKATE_AUTOPILOT_CHARACTER=<look>` picks the brain's character
  (default danny_way), `SKATE_AUTOPILOT_LINE=<32 hex digits>` the start line; any pad input releases the player.
  `AUTOPILOT` log lines: engaged / released and every 2 s position, speed, state, line and node.
- Verified (desktop, DownTown, 60 s): it walks to the line, then rides six lines in a row with airs, no bails; before the
  avoid fix it slowed for its own body (31 avoid entries naming the player), after it none. A stop at a turn (speed
  5.4 -> 0.5 m/s while it left and rejoined the path) is the retail brain's own.
- Laptop (autopilot-20261108-2053, the pull still on): DownTown 722 m over 15 lines, Industrial 262 m over 8, University
  336 m over 7 (the given line's fallback works); no panics, the player visible and followed by the camera; wedged on a
  curb lip (~28 s) and against a planter ledge (~14 s, then a bail), bails from the air, one bail from a car.
- Next: wedge / crawl recovery, traffic, races as a racer, free-roam line lists,
  the challenge-aware layer, `sdk.player.autopilot` (the `JumpRules` there too).
- Tests: `autopilot::tests::the_pick_is_the_nearest_node_heading_the_players_way`,
  `autopilot::tests::a_line_id_parses_from_32_hex_digits`, skate-core `ai_record` (the record without the speed step),
  skate-core `autopilot_brain` (push target, trick cut, arc rule, line switch), `ai_record` (the sideways position step).

## Files

- `tools/asset_pipeline/vlt.py` (`field_bytes`), `tools/asset_pipeline/test_vlt.py`
- `tools/asset_pipeline/challenges.py` (new), `tools/asset_pipeline/test_challenges.py` (new),
  `tools/asset_pipeline/objective_lua.py` (new), `tools/asset_pipeline/test_objective_lua.py` (new)
- `tools/asset_pipeline/install.py` (the export step, after teleporters)
- `tools/asset_pipeline/map_volumes.py` (`strict`), `tools/asset_pipeline/retained.py`, `test_retained.py`
- `tools/prepare_hud.py` (the six challenge movies)
- `crates/skate-core/src/challenges/` (mod, timers, ots, ots/tests, objectives, predicate), `crates/skate-core/src/lib.rs`
- `crates/skate-game/src/challenges.rs` (new), `scoring_runtime.rs` (banked sequences), `main.rs`, `app.rs`
- `crates/skate-game/src/challenge_records.rs` (new), `crates/skate-game/src/hud_challenge.rs` (new), `scoring_hud.rs` (hosting), `hud_central.rs` (colors shared)
- `crates/skate-game/src/startup_loading.rs`, `app.rs`, `splash.rs` (`SKATE_BACKGROUND_WINDOW`)
- `crates/skate-game/src/modding/challenges.rs` (new), `modding/mod.rs`, `crates/skate-mods/src/vm.rs`, `api.lua`,
  `tests/engine_api.rs`, `sdk/ENGINE_API.md`; `crates/skate-game/src/living_world/opt_ins.rs` (the opt-in)
- `crates/skate-game/src/popup_host.rs` (`signup_state`), `retail_menu_stage.rs` (overlay state per prompt,
  `MenuStageSet`), `teleporters.rs` (state 2, prompt order), `apt_stage.rs` (overlay test for both states)

## Verification

- `python -m unittest tools.asset_pipeline.test_challenges tools.asset_pipeline.test_map_volumes
  tools.asset_pipeline.test_retained`: OK.
- Export against the disc: `ots_dwtn_01` start (-132.75, 30.98, 143.53), owned 1000, killed it 1500, boundary
  `ots_dwtn_01_challengeboundary_01`, spot `ots_dwtn_01_scoreboundary_01`.

## Moddability

Challenge ids are the retail key strings. Mods read, start, abort, hide and re-tune challenges through
`sdk.challenges` (see "the mod entry"); a whole new own the spot challenge comes from `sdk.challenges.add` (2026-11-20, below).

## Open questions

- Who opens the owned it / killed it screens (FE templates 26 / 27): not found statically; ours shows the banner
  movies through the OwnedIt / KilledIt components. A recomp trace on OpenScreen during an own-the-spot win is planned.
- The timer text below a minute (the format's digit bytes are 0 in the static image).
- Box versus stored bounds for the trigger test (`ots_indu_02`).
- The sign-up gate: the owner (+4) that decides show or hide, what each veto's condition means (b856 open list).
- The multi pick: retail's sphere slot order, the element list's capacity, the input mode pushed while the popup is up
  (826DB498 with 3), and whether the Sk8Popup movie draws the title (b851 open items).
- What the retail flagged list (+0x34) means; what the Challenge Map and the sign-up marker read from the record.

## Contests

2026-11-11, world/challenges; research `.local/research/b1009-contest-machine.md` (single player, the retail graph `contest_shared` re-read) and `b877` (rows, bindings).

### Team contests (2026-12-16)

The 13 team rows (Teams on; 9 contests, 4 races) run `Competitors.Count * 2` riders in retail, split into two teams:
slots 1 .. Count (the player first) and the rest (research b1080 section 6, b1092).

- **Who rides [code]:** 8256D970 lines up a selection first, then the row's Competitors; 8256D8D8 counts both. The
  sign-up gate 825EE7A8 blocks a Teams row until `Team_CountUnlockedMembers` (the player plus joined teammates,
  827CAEE8) reaches the row's competitor count. Career teammates join as the story goes on. So the player's team is the
  player plus Count - 1 teammates, and the listed riders are the other team. 82566740 shuffles the AI order only
  without Teams (RandomizeCompetitors and not Teams). The Goofy vs Regular row (IsGVR, street_indu_03) reads one of two
  other 3-rider lists instead (fields 0x59256683F52EC31E / 0x28A62C38AF3D1420; which one: a check not decoded).
- **Scoring [code, contest_shared]:** a team's round score is the sum of its members' (UpdateScore adds each rise,
  setup_code @64-86; setup_round adds the SoloRun rolls, @877-892). The team strictly ahead is rank 1; level teams are
  both rank 2 (setup_code @337-415, setup_round @956-991). End of round: the rank 1 team gets one point, a tie none,
  and no place points are given (end_round @142-218, the jump @344). Result: Win only with strictly more points than
  team 2, a tie loses (end_challenge @39-54).
- **Ours:** `contest_run.rs` `Params::teams` (`team_of`, `team_round_scores`, `team_leader`, `team_totals`), and
  `contest_host.rs` `rider_rows` (joined teammates, then the listed riders; no shuffle on team rows), and the sign-up
  gate `challenges.rs` `team_gate` (a contest offer carries `team_size`; no career = no gate, as 825EE7A8 without its
  career check).
- **Team names [graph, setup_code @341-431]:** IsGVR: the player's team takes ID_GVR_TEAM_REGULAR or _GOOFY by the
  player's stance, the other team the other; else the player's career team name and a random TeamNames entry
  ("#Missing TeamNames. Fix Data" when empty). Text ids show cut by `string.sub(text, 2)`. Ours: `teams.rs`.
- **Leaderboard [code + movie, research b1093 §1; offsets checked in 82851230 / 82851018]:** the setup block's
  isTeams and top team count, each row's team (data item 5, 1 or 2), rows slotted per team (team 2 from the top
  count), the name block's two team names (N + 2), and two team rows of [score text, rank, highlight]. Contests set
  the team scores and ranks on each score change; races highlight the player's team (the race layout hides team
  scores). Ours: `hud_challenge.rs` `TeamBoard`.
- **Goofy vs Regular riders [code, 8256D970; checked 2026-12-17]:** on an IsGVR row (street_indu_03) the listed riders
  come from one of two lists instead of Competitors, by the player's stance **setting** (the stance interface at
  player +0x70C, vfunc 0x80, the read Stance.IsRegular uses): regular (0) -> Hash_59256683F52EC31E, goofy or no player
  -> Hash_28A62C38AF3D1420. Export: `teams.competitors_regular` / `competitors_goofy`; ours: `contest_host::rider_rows`.
  The player's team slots come from the other list (8256D4F0, checked 2026-12-17): goofy player -> 0x59256683F52EC31E,
  else 0x28A62C38AF3D1420, so each list is one stance's riders; the first 8 indices are shuffled (a pool of 8 random
  words at sel +0x28..+0x44, cursor +0x48) and the first `competitors - 1` fill the slots. The pool stays zero
  [trace, b1104, 2026-12-23: three recomp sessions, its refill (vtable slot 20, 8256DAE0) never ran], so every swap
  picks index 0 and the order is fixed: for positions 1.. upward, swap with 0. A goofy player on Goofy Vs Regular got
  koston, busenitz from [busenitz, kalis, koston], as the rotation predicts. Ours: the same loop with a zero pool.
- **Team slot fill [code, 8256D4F0]:** runs when the poster opens; returns at once (count 0) unless the challenge
  system's vfunc 0 is false and the row's field 0x68341E15DD55A179 is set; then count = Race_GetCompetitorCount - 1.
  Other rows: slot k = the k-th name of the table at 83043F24 ("teammate_01"..) while career teammates are usable and
  k < unlocked members - 1, else the k-th name of the table at 83043F2C (dumped 2026-12-17: `teammate_01`,
  `teammate_02` / `ambient_skater_01`, `ambient_skater_02`; both ambient skaters are ai_characters rows). Ours:
  `contest_host::rider_rows` with `FILL_INS`. The poster's Pick Teammates page replaces them (next item).
- **Pick Teammates [code + movie, 2026-12-30]:** a page of the sign-up poster (FE 0x1B page 3, movie state 30, the
  `controls/pick_teammate` clip inside `challenge_signup`).
  - Offered (825EE890, 825EEA68) with a usable career, the row's Teams field and not IsGVR; behind the team gate 825EE7A8.
  - Rows (825C2F80, movie RefreshTeammates): the team name as a header, then the first `unlocked members - 1` team
    members by name. So the list grows with the story; a member needs no created look to be listed.
  - Slots (825C3480): the count of 8256D4F0, competitors - 1; the object holds two.
  - Rows off (825ED218): the header and a member picked already.
  - A (825ED410, page 3) stores the cursor (S+0x5C, SetTeammateMenuIndex 825BFF98) in slot S+0x60 + 4k. Nothing is
    written until the last slot: then every slot gets its member's character key (member +0x16) and the poster returns
    (page 0, or 2 for a type 42 activity; state 20). Start is a separate press.
  - B empties the last filled slot; with none filled it returns and writes nothing. No other key is handled there.
  - Not remembered: 825EE0D8 calls 8256D4F0 when a poster opens, which refills the defaults; 826470A0 does the same for
    the map's challenge panel. A retry shows no poster, so it keeps the riders.
  - The poster's own rider list: ShowCareerTeammates 825BFE48 (the Teams field), HasUnlockedEnoughTeammates 825C0020,
    GetSelectedTeammates 825C3128 (a member's name, else the character's).
  - Ours: `poster.rs` `TeamPick` and `Page::PickTeammates`, natives in `poster_host.rs`, riders from
    `challenges.rs` `add_offer_team`. A start stores `PosterScreen::selection` (`TeamSelection`: challenge id and
    character keys); `contest_host` / `race_host` `arm` seat `PosterScreen::riders`. A map sign-up clears it.
  - Ours, differs from the code read: the cursor also follows OnMenuHilight, and A on a member picked already does
    nothing. In retail the movie reports the cursor before it moves off the picked row, so a second A at once looks
    like it would take the same member twice (not checked in a run).
  - Tests: `the_teammate_page_fills_each_slot_and_returns_to_the_poster`,
    `b_on_the_teammate_page_empties_a_slot_then_leaves_with_the_riders_kept`,
    `without_the_entry_the_teammate_page_stays_closed`,
    `the_teammate_natives_list_the_joined_members_and_the_picks_reach_the_start`,
    `a_goofy_vs_regular_row_shows_its_riders_without_the_pick_entry`,
    `retail_pick_teammates_page_moves_past_a_picked_member`.
  - The movie reads the list from a script object of its own, `TeammateSelect`. `crossbar_host.rs` `objects` must offer
    every object a menu movie calls: a missing one fails silently and leaves the page empty.
  - The Challenge Map's own Pick Teammates (82648C28 kind 2, state 22) uses the same page: doc 31 "Challenge options page".
  - Mods: `sdk.career.set_team_picks` (doc 43 "Team picks from a mod"). Not seen in game.
- Race team names (2026-12-23) [code, race_shared setup_code @303-341]: single player only, team 1 =
  Progression.GetTeamName (the player's team), team 2 = a random TeamNames entry, localized with its first character
  cut (string.sub(text, 2)), or "#Missing TeamNames. Fix Data" for an empty list. No IsGVR branch (contests have one;
  the only IsGVR row is the contest street_indu_03, b1080). Ours: the shared rule with IsGVR off for races
  (`race_host` -> `contest_host::team_display_names`). The team results screen and the team countdown banner are in
  (2026-12-18, below).
- **Team intro NIS [code, contest_shared nis_with_characters / race_shared dynamic_character_nis, b1080 section 1]:**
  a team row plays its IntroNIS (exported `intro_nis`; dom_intro, dom_intro_01, Goofy_vs_Regular on the 13 rows)
  after the start and holds the start commands until the scene ends (nischallengenotify -> setup_challenge). The
  cast (`teams::intro_cast`): team 1's competitors in order, -1 up to slot 3, then team 2's; a Goofy vs Regular
  contest with a regular stance player puts team 2 first (races never swap). Slots are the outro's (contest: the
  competitor index; race: the player 0, AI racer k at k + 1), each wearing its rider's look. A map change during the
  intro ends the scene. Before it, nis_overview (2026-12-29, b1080 section 1): setup_code fills
  the intro presentation group from C.IntroPresentationEvents (the row's, else its framework parent's; exported as the
  contest / race row's `intro`, `challenges.py` `framework_events`), nis_overview starts it and its
  presentationeventgroupfinished goes on; ours plays it with `start_presentation` and holds the start commands (and
  the team intro) until it ends (`contest_host` / `race_host` `overview`); a dropped challenge removes its groups. An
  empty list starts nothing (retail's empty group finishes at once). On the disc (refresh 2026-12-29) five rows have one: street_dtwn_01
  (street_dwtn_02_intro), street_dwtn_04 (TestFlythrough1), vert_ind_01 ("No NIS scenes from Rosetta loaded"),
  vert_univ_04 (05_ProChallenge_DannyWay), race_dwtn_01 (01_ProChallenge_Busentiz); a scene name the NIS table lacks
  finishes at once (`nis_player.rs` "not in the scene table"). wait_for_assetload's 0.5 s wait is
  `ASSET_WAIT_SECONDS`.
- **Team races [code, race_shared]:** the single player heat ends at the player's finish (run_heat.triggerentercollision
  @378-391), so riders still racing did not finish. Place i scores N - i (read in the time-up path run_heat @205-221;
  the finish path's scoring is research b1092, not re-read); with teams and N <= 4
  every finisher but last gets +1, last place and a DNF score 0 (end_heat @103-162). Team points add up (@370-485);
  more points rank 1, level points go to the team of the heat's winner (@486-542). Result: the player's team at rank
  1 owns it, or kills it when the player's own time is within KilledItTime; else a loss (killed_it @0-44).
  Ours: `race_run.rs` `team_points` (the opponents' finish order from `OpponentFinished { competitor }`),
  `race_host.rs` `rider_rows` and the same sign-up gate. The team results table, the team names and the pass speech
  are in (2026-12-23 for the speech: race_shared run_heat.timerexpired @460-588, single player, every 1.5 s pass
  check: the player dropped a place while not first and PlayerPassedDelayOk -> the racer now just ahead says
  RaceSpeechAIPassCode (908, cast event 18); else the player moved up past a racer of its own team -> that racer says
  911 (cast event 290); a line clears the flag for RaceSpeechAIPassDelay seconds (1); setup_heat @20-21 starts
  LastPosition 1, the flag true; `race_run::PassSpeech`, `race_host` with each racer's look voice; the heat fields
  exported as `race_speech_ai_pass_code` / `_delay`, needs a Refresh Game Files). A race without teams plays 911 too:
  Online.GetTeam (828463D8) is the player slot's team plus 1, and the slots start at -1 (824FA9A0, 824FBAB8), so every
  racer is on team 0.
- Team banner (2026-12-18, b1093 section 3, b1097): with teams, countdown.stateenter @0-31 shows on round 1 only HUD2.ShowTeamCentralMessage(CentralMessageHALIDTeamIndication, player team - 1, Normal, the team name). eTeamMessageType Normal / Assignment / Winning = 0 / 1 / 2 [data, 82165A10 / 8231A844 / 82060C50] post the screen events 13 / 15 / 16 (826642C8); hudcentral SetState 13 calls ShowTeamMessage(mTeamMessage, Central_GetTeamMessageData() = [formatted text, team index]) (red for team 1, blue for team 2, the team logo by index); 82664550 hides it after 120 updates (4 s) with the screen event 14. Ours: `CentralMessage::team` and `TEAM_DISPLAY_SECONDS` in `hud_central.rs`, the export's `team_indication` (`ID_CHALLENGE_CENTRAL_MESSAGE_TEAMINDICATION`, "You are on {0:s}", on all 26 contest rows), the host's round 1 countdown with the player's team display name. Checked by main 2026-12-18: the three type values (dump: 0.0 / 1.0 / 2.0) and 82664550 (Ghidra: +0x1F0 counts to 0x78, then the screen event 0xE); the asset test runs SetState 13 / 14 on the retail hudcentral movie. The team logo: Game.ImageRenderer_LoadTeamLogo (825A5B20) loads the team's logo texture by team index (`image_renderer_host::ImageSlots`, since 2026-12-20; see the stance logos and default logo notes below).
- Team results screen (2026-12-18, b1093 section 2, b1097 section 3): the end dialog opens template 35 endchallenge_teams whenever team results are set (`end_dialog_host.rs` `EndDialogScreen::movie`; a set without the movie keeps the other end movies). Its one native `Mission.GetTeamResultsDataBlock` answers 17 items from `TeamResultsView` (skate-core `challenges/results.rs`): offline flag, table field 0, title, final flag, the player's team, the player's row in its team, the layout (TeamChallengeInt 10 / Float 11); per team its name, rank (by rounds won; equal: both 2), round score, rounds won and its rows. Rows sort by score (825BCDC8 with 825BCD58 / 825BCD90) and get places across both teams (825BCE90: both lists walked together, a tie gives both rows the place and skips one). Checked by main 2026-12-18 in Ghidra: the two comparators, the sort, the place walk, the row builder 825BD398 and the local row 825BD0C8. Contests fill it at each round's results (`contest_host.rs` `team_round_results`). The menu movie export now includes endchallenge_teams (a Refresh Game Files adds it; trial export 2026-12-18: 70 movies). The end options (contest_shared end_options.stateenter @210-398, read 2026-12-19) open it too (`team_final_results`): final flag set, title CONTEST_STANDINGS, the team rows ranked by rounds won with the rounds won as their score (3-arg Results_SetPlayerData; the rounds won field is written as 0, how the binding fills a missing 7th arg is not checked), and the member tables in layout Name (13): each team in TeamStandings order (the last round's scores, highest first) with every score 0, so the place walk ties each pair (1, 3, ...), as retail's does. Races with teams fill it at the end dialog (`race_host.rs` `team_race_results`; race_shared build_results.stateenter @3-414 and setup_code's HeatTimeSorter, read 2026-12-19): team rows ranked by the heat's points (TeamData Rank / TotalPoints, `RaceRun::team_points`), layout PlaceNameScoreTime (6), each team's racers in HeatTimeSorter order (finishers by time, then the racers without a time) with their race points (`RaceRun::heat_points`); no final flag (build_results never sets it). Team rank (race_shared end_heat.stateenter @486-539, read 2026-12-23): more TotalPoints ranks 1; on a tie the team of RoundStandings[1] ranks 1 when that racer has a time, else both teams rank 2 (`RaceRun::team_points` leader). The rows' time item (825BCCB8, read 2026-12-19 with a dump of 82165A10 / 822217BC / 822217C8): a time of 0 or more prints as the race rows' time text (82FDE25E through Text_FormatDuration), a negative one as "%s" of ID_RACE_DNF; race rows carry the racer's finish time or -1. The float layout (0xB) shows the distance (825BCC10, read 2026-12-23: clamped at 0, `%.1f` at 822217A0 into ID_COMMON_DISTANCE; `results::Cell::Distance`, rendered by `end_dialog_host::cell_value`). Contest rows, which no Results_SetPlayerTime reaches, keep the reset time 0.0 (825EC878 from 825ECD18, read 2026-12-23), whose time text (8290EB38) is empty. The DNF byte +0x48 (ID_SCORE_NOT_COUNTED through 825BCB08) stays clear, as in retail single player: its only writer is Results_SetPlayerScoreIgnored (82854E98), called only by turn_based_uniform, spot_battle and hall_of_meat (db.big search 2026-12-23), from PlayerData.ScoreIgnored, which turn_based_uniform setup (closure @23-35) sets only in team play for a team's players ranked past the smaller team's size; the stance logos (2026-12-20, [code] 82561D50 / 8255B050): a row with IsGVR (field 16FD5744C575EB3F, the "type record" byte) shows logo_goofy / logo_regular instead of its list, team 0 goofy when the player check (830CFD94 +0xC4, vt+0x80) is 1 (and when no player is found), else regular; ported (`team_logo_assets` swaps by the player's stance), NOT RETAIL YET: that check read as goofy is not checked, the two textures come from createacharacter.big (0x2c7f3818003700b5 / b6, b1098; fedynamic.big has no copy), exported by setup as `logo_object_team_brand_logo_goofy_mat` / `..._regular_mat` (`prepare_menu_movies.py` `stance_logos`, 2026-12-22; needs a Refresh Game Files); a team challenge without a logo list shows element 0 of online_unranked_red / _blue (825A5B20 takes element v mod 8; v from 82742E78 is not read); the HUD team banner shows the team logo since 2026-12-20: `scoring_hud.rs` loads hudcentral with its import libraries (`hud_central::Runtime::load_linked`, the challenge HUDs' `HudLibraries`, registerClass and the class constructor step), so source/controls/image_renderer's Image_Renderer_Component links; the central bindings answer `Game.ImageRenderer_*` with an image slot set holding the challenge HUD state's `team_logos` (set by the contest and race hosts), and the HUD decodes a `slot/<n>` draw's `asset/<name>` from the menu set's fe/cas/logos images (manifest) on first use. Test: `hud_central::tests::the_team_banner_loads_its_teams_logo_through_the_linked_image_renderer` (data-gated). On screen: not checked yet (needs a Refresh Game Files and a team challenge run). Team logos (2026-12-19, research b1098, its claims checked: the disc lists of street_dwtn_02 / race_univ_02 / street_dwtn_01 and the hashes of current_singleplayer, logo_cliche, logo_deluxe; the textures in the install): `challenges.py` exports each team row's logo list (field E10D67CDC096505D, challenge_team_logos rows by hash) as the menu export's texture names (brand rows `logo_object_team_brand_<row>_mat`, team color rows `logo_object_team_<row>_mat`); `contest_host::team_logo_assets` turns `current_singleplayer` / `current` into the career logo and fills the defaults; the team results view carries them to the image slots, and `image_renderer_host` answers LoadTeamLogo(team, slot) with that team's texture (team below 0: nothing, 825A5B20).

**Problem.** The street / vert contests and demos (eChallengeTypes 8 Street, 0xF Vert, 2 Demo; the career's contest family) had no runner, so their challenges, their results and the contest music could not run.

**Retail [data, b1009].** Rounds: setup, countdown (3 s), the round (RoundTime), end of round, results, cleanup, back to setup. The round score is the best single score, or with CumulativeScoring the sum of scores of at least CumulativeMinScore; AI scores in normal rounds are multiplied by AIScoreAdjustment. SoloRun: the player's best of SoloRunNum runs counts, each AI rolls one score in SoloRunAIScoreMin..Max at setup. TimedRunSingle: the round timer running out scores the player 0. End of round: rank by round score, place points N - i into the totals (a tie with the place above keeps its points). Result: a demo wins unless a round fell under its DemoTargetScore; otherwise the player wins with the top total, ties win. Completion Owned or Abandoned (no killed it). Music triggers: 0 Countdown, 1 Start, 6 AlmostOver (RoundTime - 3), 7 Over (end of round), 8 / 9 Win / Lose.

**Change (step 1).** `skate_core::challenges::contest_run` (`ContestRun`, `Params`, `Round`, `RunType`, events and commands in the race run's style; graph constants as overridable defaults; the SoloRun RNG seeded by the authority).

**Change (step 2, the export).** `tools/asset_pipeline/challenges.py` `contest`: challenges.json `contests`, 26 rows from the disc (street_ind_01 has no rounds). Field names matched by hash against the round rows (class 1E04F6C0A209B06A, reached through the params row's ContestRounds): RoundTime (Int16 s), RunType (0 normal, 1 SoloRun, 3 TimedRunSingle, 4 TimedRunMulti, 5 unnamed), ContestVariant, AIScoreAdjustment, CumulativeScoring / CumulativeMinScore, SoloRunNum, SoloRunAIScoreMin / Max (Int16: real ranges such as 3500 / 2000, not the 0 of b877's float reading; min can exceed max), DemoTargetScore (5000 on demo_indu_01), StartLocation / WaitLocation, RoundBoundary, SpotVolumes, Paths; competitors from the bank row as for races. The rows b877 could not convert (street_indu_02, vert_indu_02 / 03) export. Each round's start locator has its world matrix (`start_matrix`) from the contest's hull (some rows name another contest's locators: that hull), all 26 resolve. `music_playlist`: the challenge's aud_playlists key (attrib 874EC914B4D34708; no disc contest sets it, so retail's default 614B4D4D82510720).

**Change (step 3, the host).** `crates/skate-game/src/contest_host.rs`: `SKATE_CONTEST=<id>` arms the contest on its own map (dropped on a map change) and feeds the run the player's banked sequences (`Challenges::banked_this_frame`, taken once per frame by the challenges system). `ContestRun` emits `TeleportToStart` at setup_round (SoloRun: before each run); the host puts the player at the round's `start_matrix`. Music: the contest's triggers go to `music_zones` `contest_trigger` (the playlist branch of 8248B258 -> 8249E1E8): 0 Countdown stops the music, 1 Start queues the challenge's playlist on the soundtrack graph, 12 StopChallengeMusic gives the music back to the zones, which wait while a contest owns it. Tests: contest_host rows to params, music_zones contest trigger.

**Not retail yet (labeled in the code).** The AI competitors' scores are a stand-in (retail's AI riders land their own tricks): solo runs roll from the round's SoloRun ranges (data), and in normal rounds a competitor without a riding NPC scores the player's round score times a seeded 0.7 to 1.3 (contest_host.rs `AiScoreStandIn`; no retail or disc source, audit b1114); every banked sequence counts (no trick-type, boundary or spot volume gates).

**Verification (step 3, 2026-11-11).** Desktop dev build, `SKATE_CHALLENGES=1 SKATE_CONTEST=street_dwtn_04` on DownTown (install given the step 3 contests export, restored and hash-checked after, settings too): three 90 s rounds, the player placed at each round's start locator, a 3 s countdown per round, place points 3 / 6 / 9 to all four with an idle player (the stand-in scales the player's 0), end Owned (ties for first win, b1009 §1). With the soundtrack on no contest music plays (retail: Interactive Mode only); in Interactive Mode trigger 1 queues the challenge's playlist and its first song plays. Trigger 0 at an env start is dropped while the saved music mode is still being applied at map load (test start only).

**Change: the HUD timer text and its font pair (2026-11-11).** The time text follows retail's duration formatter 0x8290EB38 with the descriptor 0x82FDE25E, whose digit widths are written at runtime: a recomp watch run read `02 02 02 02 00 ':' ':' '.'` (hours, minutes, seconds, fraction widths, sign, separators), so the text is `01:12`, `33`, `05`, nothing at 0 (hours and minutes only when non-zero or after a printed field, a field after a printed one padded to 2, the HUD call drops the fraction). Ported as `timers::DurationFormat` (data, so a mod can change it); before it showed `1:12` and `5`. The timer movie places only the APT font "Futura Shadow" (the shadow atlas, glyphs in alpha only); retail 825D6B68 draws it black and the paired native font futuraheavy over it in the text color, looked up in the whole font table even when the movie places no such font. `tools/prepare_hud.py` exported only the fonts a movie places, so hudtimer and hudtutorial drew the shadow atlas alone in the text color: a pale blur. The HUD export now adds the pair's atlas (as the menu export already did); data-gated test `the_timer_is_opaque_after_its_intro` (opaque after the intro, a black futurashadow pass and a futuraheavy pass in the text color); desktop frame shows a crisp `01:06`. Takes effect at the next Refresh Game Files.

**Change (step 4, the contest HUD).** `contest_host` drives the race HUD movies: the 3-2-1-GO from the countdown state's 3 s HUD countdown (`ContestRun::countdown_hud_ticks`), the round timer from RoundStart to RoundStop, and the leaderboard set up at setup_round (one row per competitor: the player's name, then each competitor's look name id from `skater_profiles` as for races) and refreshed on every score change with the round score and round place (descending, a tie keeps the place above). The layout follows setup_round's UseIntScore (contest_shared `setup_round.stateenter`@742-807, read 2026-11-11): Sequence and its trick-type variants, Air_Spin, Best_Line, Air_Only and Grind_Only use RankNameScore (3, whole points); Grind_Length, Speed, Air_Distance, Air_Grab_Time, Air_Height and Air_Time use RankNameFloatscore (6). eContestType values by the image's string order (b877, inferred; the same order gives eRunType's values the export uses). The export's `variant` is read per round. The leaderboard row clip is the row's place in rank order (tied ranks by row id), so tied rows each get their own clip (a race never ties). Score text (2026-12-10) [code]: the data block 8265DFD8 picks it by layout: an int score grouped (8290E178, `12,345`), a float score `%.1f` of the score clamped at 0 put into ID_COMMON_DISTANCE (8265DF38: `12.3 m`, or x3 feet under imperial units), a race time through 8265DDF8 (`contest_host::score_text`, the HUD data block in `hud_challenge`). Verified on the desktop 2026-11-11 (street_dwtn_04, Sequence rounds): 3-2-1-GO, the round timer, and the leaderboard with the player highlighted and the three pros, all rank 1 at 0.

**Change (step 5, the round results).** results_screen without elimination or teams (contest_shared `results_screen.stateenter`@220-450 and 776-850, read 2026-11-11) in the end dialog (FE 4, `OpenContinueRetryDialog(true)`): two result blocks, the round results shown first (menu RoundResults 1, title ID_CHALLENGE_COMMON_ROUND_RESULTS, rows by round score, layout BestTrickNonElimInt 5 or Float 4 by UseIntScore, option Next; HighlightReel only with highlights, none recorded yet) and the contest standings (menu FinalResults 0, title ID_CHALLENGE_COMMON_CONTEST_STANDINGS, rows by total place points, BestTrickNonElimInt, options Continue / Previous). Place = position in score order; int layouts write the score as the int, float layouts -1 and the score as the float (Results_SetPlayerData). Column titles from the round row (`ResultsScreenHALIDCol1..3`, exported as `result_columns`: ID_COMMON_RANK / NAME / SCORE). Ghidra: SetEndChallengeOption 82855548 writes the slot into the active block (R+0x3C), so each block has its own options; Next 825F1768 activates block 0, Previous 825F17C0 block 1, both refill the movie (SetState 6). Ours: `results::contest_results`, `end_dialog::Action::Page`, `EndDialogScreen::other` + `refill` (the stage sends SetState 6). Continue goes on to the next round; without the dialog movies the run continues at once; the autopilot continues after 3 s. Verified on the desktop (street_dwtn_04, injected keys A / B / A / A): round results with Next, standings with Continue / Previous, both pages refill, Continue starts round 2.

**Change (step 6, the end options).** end_options without elimination or teams (contest_shared `end_options.stateenter`@0-80, 192-212, 399-440, 659-757, read 2026-11-11), single player: Result Win -> Owned, else Abandoned; one block (FinalResults), slots Continue_Retry / Retry_Quit / ChangeDifficulty after a loss, title ID_CHALLENGE_COMMON_CONTEST_STANDINGS, rows by total place points (BestTrickNonElimInt), the last round's column titles, no rows for a demo; `OpenContinueRetryDialog(won)`, so a loss shows the failed dialog. Continue completes the contest, Retry starts it again (setup_challenge). A single player win plays the row's OutroNIS first (2026-12-09, research b1078): `challenges.py` exports `outro_nis` (Sk8::tNISPlaybackDefinition: the scene name as a text offset into the row's .bin, the located byte +6 = flags 0x100, position +0x10, direction +0x20; the local rows, else the framework parent with its own .bin) for 24 of the 26 disc contests and every race's heat (`NISOutroDefinition`, all 10; races play it for first place, race_shared `outro_nis.stateenter`@0-57). `contest_host::play_outro` asks the NIS player for the scene placed at the definition (`NisHost::placement`; NIS manager vt+0x24 8285EE18 copies position and direction into the request, the ScenePlayer keeps it at +0x50 / +0x60). Its end, played out or skipped (A on FE 1, the screen that stays on top during any scene: its key handler 825EFF98 posts NISSkip), goes through guess_NISMan_Complete 8285F720 (pops FE 1) to cMsgNISChallengeNotify, and the single player handler goes on to cleanup_challenge: the challenge completes, no end dialog (b1084; 82618428, once read as a choice here, is FE 2 PhotoSelect's finish callback). Who pushes FE 1 for a challenge outro (cMsgNISFEPushState, posted only from Lua per b1084): no script on the disc names it [data, 2026-12-16: a raw search of every db.big and missions.big .bin / .vlt / .txt and of miscboot, miscload, fedata, fedynamic and scene.big found no `NISFEPushState`, `NISFE`, `FEPush` or `PushState`, while the same search finds `ChangeState` in 32 graph vaults; not searched: the district stream archives and the DLC]. Our skip works during any scene without it (`nis_player.rs` skip_input). The located scene uses retail's look-at frame (guess_NIS_SnapVecBody 825316E8: scene -Z along the normalized direction, pitch kept, X level with up; `nis_player::located_frame`). The cast (b1082): the host submits competitor slots in standings order (`NisHost::cast`) with each slot's look (`NisHost::slot_looks`: the AI rider's or racer's characters_marquee look); NISMan_FindDynamicPlayerEntry 82823F88 gives actor i of kind `dynamic` slot cast[i], so the winning player keeps their own look on the player's rig and the other `dynamic` actors wear their competitors' looks; -1, a slot past the cast or an empty slot leaves the actor out (8282C788). guess_NISMan_UpdateLoad 8281EF88 (load state 1) copies the request's position and direction unchanged and passes up (0, 1, 0) for a located definition; the scene's own place is replaced, not composed (a named locator passes its own up instead). NOT RETAIL YET: the player is taken as slot 0 (the offline slot table is not read), and FE 1 itself (pushed by the cMsgNISFEPushState handler 825DDC88, posted only from Lua; which script and when is open). The end options open in the same frame the last round's Continue closes the round results (same movie, so the stage neither closes nor reopens it): every contest results open asks for a refill (SetState 6). end_round turns the HUD off: RoundStop hides the timer and the leaderboard. Verified on the desktop (full three-round run, background window): every round's results page and continue, the end options reload (a fresh Results_GetNumPlayers after the end), Continue completes Owned.

**Change (step 7, AI contest riders: riding).** Retail scores the AI competitors like the player: `run_round.sequencecomplete` maps every skater's own `cMsgSequenceComplete` to its competitor (`GetCompetitorIndex(PlayerID)`) and scores every competitor (contest_shared @0-439), and the native scoring update posts that message for every skater in its player list (82DF18B0 -> 82DF0878, from each skater's own score state). So the competitors must ride and land their own lines. `crates/skate-game/src/contest_ai_host.rs`: the contest's competitors (its competitor rows, in order, as competitors 1..) ride the contest's challenge lines (`ch_<contest id>`, the race racers' line export), spawned and pinned at setup_round, released at run_round (AI.UnpinAI + StartPath), pinned at end_round, removed at the end or on a map change. Each round filters the set by its `Paths` (below). setup_round then calls `AI.RepositionAI(id, CurRound.StartLocation, id, false, 0)` for every competitor (contest_shared setup_round.stateenter @430-442), so competitor n stands on child n of the round's start locator, like the race heats (b992); the export writes each round's `start_slots` (6 per round on the disc). Each rider spawns on its slot and takes the line the path follower picks from there (the ones placed before it count as crowding). Which rider stands on which slot is rolled when the contest starts (the race line-up's Fisher-Yates over slots 1..N, the player on 0), from a seed that is new every start (`race_ai_host::start_seed`, also used by races now; `SKATE_CHALLENGE_SEED=<n>` pins it for repeatable runs). The first desktop run had all three riders on the round start (one shared point, so one line): stacked bodies failed their first physics tick ("Grind graph received inconsistent completed filtered outputs") 226 times, each retry rebuilding the full skater (about 150 ms, 150 hitches over 100 ms in the round); on their own slots the same round had 0 physics errors and 3 hitches over 100 ms (the promotions themselves). Contests without an exported line set (e.g. street_dwtn_04) run without riders. Their scores (step 8: a scoring runtime per rider, the AI landing bail roll 82460460) replace the stand-in next.

### Contest line gates (step 9)

**Retail** (contest_shared, read from the disc graph). `run_round.sequencecomplete` @17-206 scores `M.SequenceScore` unless the first failing gate zeroes it (an if / else chain): out of the round boundary (`inBoundary`), a round with spot volumes and a line that hit none (`hitSpotVol`), or the round's trick type missing: Sequence_Grab / Grind / Footplant / Handplant / Hippyjump need `Trick.GetNumTrickType(PlayerID, eTrickType) > 0`, Sequence_Flip needs `didFlip`. The state behind them: setup_round @173-224 starts every competitor in bounds, in no spot volume; the trigger handlers set `inBoundary` on entering / leaving `RoundBoundary` and count `inNumSpotVol` up / down on the round's `SpotVolumes`, an entry also setting `hitSpotVol`; `sequencebegin` sets `hitSpotVol = inNumSpotVol > 0` (not in Best_Line) and clears `didFlip`; `aircompleted` sets `didFlip = GetCompletedAirNumFlips != 0`. For the local player a wrong-type line adds to a counter that warns at 3 (`ShowModifiedCentralMessage("ID_CONTEST_WRONG_TYPE", n)`, n = 2 air rounds, 3 grab, 4 grind, 5 spin, else 1; `ChallengeSpeech` 307) and resets; a scoring line resets it. `Contest.eContestType` values come from its enum builder 8284C8A8 (each name pushed with its number: Sequence 0, Sequence_Grab 1 .. Grind_Only 16), which proves the order b877 inferred.

**Change.** `contest_run::{Gates, gate_line, WrongTricks, wrong_type_modifier, variant}` (pure, tests); the export writes each round's `boundary_volume` and `spot_volume_shapes` (the shapes from the hull the round's locators came from); banked sequences carry their completed tricks by catalog category and a body flip flag (`scoring_runtime::BankedSequence`; NPC skaters' through `NpcSkaterEvent::SequenceComplete`, plus `SequenceBegin`). `contest_host` tests every competitor's position against the volumes each tick of the round and applies the enter / exit edges, opens the sequence on the scoring runtime's rising edge, and gates every line before `UpdateScore`. [inferred] The tested point is the hips (the player's hips joint, a rider's root + 1 m); retail tests the skater's own trigger body. [inferred] eTrickType names matched to catalog categories by name (Grab 4, Grind 5, Footplant 13, Handplant 6, Hippyjump 10). Air rounds (2026-12-10, research b1085): setup_round sets `AirContest` for Air_Distance .. Air_Time (9..13) and `UseSequence` for Sequence, Best_Line, the trick type and flip rounds, Air_Only and Grind_Only; run_round.sequencecomplete scores lines only with UseSequence, and run_round.aircompleted scores every clean air of an air round by `Trick.GetCompletedAir*` (horizontal distance, grab time, height, abs spin degrees, air time), zeroed out of the boundary or without a spot volume hit. The natives read the score state's completed-air record (P+0x2648..0x2674, valid at P+0x3932), the air collector's measurements snapshotted by 82DA8360 when the air ends: +0x930 updates (time = ticks x 1/60, 0x820849C8), +0x318 takeoff-to-landing distance without the height, +0x31C peak above the takeoff, +0x328 seconds with a grab as the current trick (added in the class-2 reward branch, 82DA97D4), +0x928 signed half turns, +0x92C body flips. Ours: `contest_run::{uses_sequence, air_contest, air_points, CompletedAir}` (pure, tested), `ScoringRuntime::take_completed_airs` (the same measurements, pushed when the air collector ends landed), `Challenges::airs_this_frame`, `contest_host` scoring the player's airs. The wrong-type warning (run_round.sequencecomplete @228-295, read 2026-12-10): ShowModifiedCentralMessage("ID_CONTEST_WRONG_TYPE") with the text id alone (default style, no format strings), then ChallengeSpeech.PlayAnnouncerSpeech(307, n) with n per variant (2 air rounds, 3 Sequence_Grab, 4 Sequence_Grind, 5 Air_Spin, else 1); the binding (828436A0) passes (line, n, default -1) to the speech owner at audio system +0x1F0, object +0xC, vt+0x3C, not decoded further. The warning also plays announcer line 307 (`307_TypeWrong`, event 24684) with word 17 = 1 << (modifier - 1) (research b1095; the contest names its announcer, see "Contest announcer"). NOT RETAIL YET: Speed (8, on no disc contest; run_round has no speed handler) still scores lines. Grind_Length (7, 2026-12-10): run_round.grindcompleted scores each counted grind's `M.GrindLength`, zeroed out of the boundary only; the message's length (cMsgGrindCompleted +0x1C, pusher 8239D220) is taken as the grind commit's P+0x38F0 (82DA9B08 counted branch: P+0x3927, the grind tracker's distance), the value career stat row 13 adds on the same flag (0x82774230) [inferred: the reflection poster 823861D0 has no direct caller]. Ours: `contest_run::grind_points`, `ScoringRuntime::take_completed_grinds` (the grind slot's distance when the grind collector ends counted), `Challenges::grinds_this_frame`. Riders (2026-12-10): each simulated rider's own scoring runtime reports its airs and grinds the same way (`NpcSkaterEvent::AirCompleted` / `GrindCompleted`, also the mod events `npc_air_completed` / `npc_grind_completed`), and `contest_host::frame_moves` scores them for the rider's competitor after that competitor's own gates; the stand-in score is left for competitors without a riding rider.

**Verification.** Unit tests `line_gates_follow_the_contest_graph`, `three_wrong_lines_warn_and_a_scoring_line_resets`; export check: every contest round resolves its boundary and 1 to 8 spot volume shapes.

### AI rider scores (step 8)

**Retail.** Every skater's score state posts its own `cMsgSequenceComplete` (82DF18B0 -> 82DF0878 for each skater in the player list), and contest_shared `run_round.sequencecomplete` maps `msg.PlayerID` to the competitor and calls `UpdateScore(CIndex, SequenceScore)` (x AIScoreAdjustment for non-players, b1009 §0).

**Change.** The NPC sim drains each simulated skater's banked sequences (`scoring_runtime::take_banked`, the same output the player's contest scores come from) into `NpcSkaterEvent::SequenceComplete { id, score, wiped_out }` (also a mod event `npc_sequence_complete`); `contest_host` scores a rider's non-bailed sequences for its competitor id, and the run applies the adjustment. The stand-in (`AiScoreStandIn`) now only scores competitors without a riding rider (a contest without an exported line set, or a rider that was not spawned).

**Verification.** Desktop run street_dwtn_01 (hidden window, muted, install restored and hash-checked): riders banked their own lines (e.g. 440 -> 337.5 with the round's 0.75 adjustment), 63 landing rolls with 4 bails, 0 physics errors.

### AI landing roll

**Retail.** `AIPathCtrl_AirLatch` 8246A700 (at 0x8246A9B4), on the landing edge: when the posted trick (path controller +0x34C, our `TrickSlot::trick`) is a flip, fingerflip or grab (categories 2 / 3 / 4) other than the coffin grab (0x3C), and the skater's AI is not ambient (`[[skater+0x724]+0x9C] != 0`), `AITrick_RollLandingBail` 82460460 computes `chance = profile[+16 + 4 * tier] * profile[+40] ^ half_turns` (tier = the trick's `Sk8::Score::ETrickDifficulty`, scoring_trick +0x74, 0..3, else the +28 slot; half turns = score state +0x3018) and posts WipeOutRequest when `chance < rand01 * 100`; the posted trick is cleared. The profile block holds `ai_skater_profiles` `Hash_913D2B5F07880189` (+16), `Hash_F83A843573435E6C` (+20 and +28), `Hash_06025FDC568AA983` (+24), clamped 0..100, and the optional `Hash_1DD7BEA0203DD57B` (+40, clamped 0..1; a missing one reads the zero default block 0x830D0850, checked in Ghidra). On the disc these are on all 193 records, e.g. `busenitz_ftl` 100 / 100 / 100 with 0.0 per half turn (lands every straight trick, bails every spin), `ali_boulala_skate` 85 / 75 / 70 with 0.8.

**Change.** `skate-core` `npc_tricks::LandingSkill` (formula, clamps, fallback tier) and `rolls_landing`; `skate-data` reads the trick difficulty (`scoring::Definition::difficulty`) and each profile's landing skill (`SkaterTrickProfiles::landing_for`); `npc_sim` captures the half turns every airborne tick and, at the landing edge of a physics-tier challenge rider (one with an `NpcRaceClock`; ambient skaters never roll), rolls with the NPC's own seed and the world tick and posts WipeOutRequest on a bail (log `NPC_LANDING_ROLL`). Mods change the odds through the profile data.

**Verification.** Unit tests `landing_roll_matches_the_retail_formula`, `only_non_ambient_flips_grabs_and_fingerflips_roll`; data-gated `every_ai_profile_carries_its_landing_skill`.

### AI path filters

**Problem.** The first contest rider run (laptop, street_dwtn_01, 2026-11-11) logged "no line near the round start" for every rider in rounds 1 and 2, so no contest rider was spawned: the riders searched all 84 lines of `ch_street_dwtn_01` for a start within the 4 m chain radius of the round start, with no fallback.

**Root cause.** Two retail steps were missing. (1) `AI.FilterPaths` (8284A4C8) turns each name of a row's `tRoundPaths` (contest round `Paths`, race heat `AIPaths`) into a 16-byte filter id (824570F0) and the rider may only take lines whose id matches one of them (82457620); the flag at +0x320 == 1 (FilterDisabled) turns the filter off. (2) The path follower's line pick from the skater's body point runs in mode 1 (82458968): a filtered start within the radius by branch score, else the nearest start (b972 §4); we had the fallback off.

**Evidence.** Ghidra + recomp code of 824570F0 and its token helpers 82457928 (longest name in a table), 82457780 (location), 82457850 (subset), 824579C8 (number), 82457A20 (token up to `_`); name tables 0x830432FC (`am`, `ch`, `ob`, `te`, `*`, `am_*` = id byte 0) and 0x830432B0 (17 kinds `1up` .. `vert` = id byte 5). A name is `<prefix>_<kind>_<location>_<instance>[_<subset>]_<index>`: the subset is only taken when a further token follows, so every disc name selects exactly one line (kind, instance, subset, line index; the location bytes are stored but not compared). Data check (`.local/tools/path-filter-check.py` on the desktop install): race_indu_01's 27 names select its 27 lines, race_univ_01's 12 its 12, every other race heat has the filter off.

**Change.** `crates/skate-core/src/challenges/path_filter.rs`: `filter_id`, `matches`, `RoundPaths::valid_lines` (tables as data). The setup export writes contest rounds' `ai_paths` as `{names, all_paths, param}` like race heats (`tools/asset_pipeline/challenges.py`; the old bare name list is still read, as filter on). `contest_ai_host.rs` and `race_ai_host.rs` pass the filtered lines as `valid_lines` (also as the riders' `scripted_lines`, so they keep to them when they chain) and search in mode 1 with the fallback. A rider that still finds no line logs "not spawned"; each spawn logs its line id and position.

**Fix: filtered-out lines are not a fallback (2026-11-11).** Desktop runs showed the riders and the test autopilot chaining onto ambient lines at a line end. Ghidra of `82458968` shows why that is wrong: each line first goes through `82458860` (the path filter, then the 0x200 object overlap), and a rejected line is skipped before anything else, so it is never a candidate nor a fallback; the fallback's valid / invalid split is the mask / leg test `82456970`. Ours passed the filter as `valid_lines`, which made filtered-out lines fallback candidates. Now `replay::FilteredLines` hides them from the line search (lookups by id still see every line) in both tiers (`npc_skaters` step, `npc_sim` line end chain), and `valid_lines` is the per-character mask again. Test `a_filtered_out_line_is_never_a_fallback`.

**Fix: the player stands on slot 0 (2026-11-11).** The contest teleported the player to the round's start locator; street_dwtn_01 round 2's locator lies 1.3 m under the plaza (the map's collision there is at y 16.8 to 17.6, `skate-data` example `collision_at`), the arrival fit casts from 0.75 m above the asked point, found nothing and the player fell through. setup_round places every competitor with `RepositionAI(id, StartLocation, id)`, the player (competitor 0) on slot 0: the player now goes to `start_slots[0]` (the locator when a round has none). The test autopilot is told about the teleport (`Autopilot::host_teleported`) and picks a line where the player lands; its own deck jump test missed it while the brain drives.

**Moddability / multiplayer.** A mod's contest round or race heat names its riders' lines with the same strings (or turns the filter off); the filter is a pure function of the row data and the line ids, so every client computes the same set.

**Verification.** Unit tests `path_filter` (names parse like retail, the match rules, a round picking its named lines); contest tests pass. In game: laptop milestone 3 (needs Refresh Game Files for the new export).

**Next.** the trick-type and boundary gates on the player's sequences (b1009 §2). The AlmostOver fade is in
(2026-12-30, doc 11 "Contest music near the end of a round").

**Verification.** Unit tests `contest_run` (place points and ties, best vs cumulative and the AI adjustment, ties for the top total win with the music order, SoloRun best run and AI rolls, TimedRunSingle zero and the failed demo).

### AI riders at a line end (2026-11-12)

**Problem.** In a contest the riders all took the same line and jammed at its trick spot, and at a line end they ran back to a start on foot to ride a line again.

**Retail.** A rider's line end uses the same search as any AI skater (b1017): `8246D3C0` -> `8246C7F8` -> `82458968` mode 1 with the round's path filter; with no filtered start within the radius it takes the nearest one at any distance, and the lost test (4.5 m) then hands it to the NavMesh controller, which walks it there. Riders on the same line keep apart only through the avoider (slow down / speed up behind a skater, `82465578`, `82470830`). The contest script adds no line-end handling of its own (b877, b1009: only the out-of-bounds timer's `RepositionAI` to the start location).

**Change (the user's contest rule, not retail's chain).** `PopulationState::contest_riders` lists the running contest's riders (set by `ContestAi::place`, cleared by `remove`). At a line end a contest rider searches only `contest_lines` (`npc_sim.rs`): the round's lines it has not ridden this round and no other rider is on; with none left, the ones it has not ridden; with none of those, any but its own. The usual mode 1 search then takes the nearest start among them, and the rider rides there on the board: the lost walk-back and the mode 7 step-off are off for contest riders (the stuck tracker's resnap / respawn stay). Riders that end up on one line keep apart with the avoider, as in retail. Log line `NPC_CONTEST_LINE` (lines done, lines to choose from).

**Riding over.** From a chain until its body is within the line end's lost radius (4.5 m) of the new line's start node, a contest rider's follower stays on that node: no search, no line end, the line waits (`ChainScratch::riding_over`). Without it the windowed search (`82455BB0`, 4 nodes a tick) crept along the new line towards the body, and street_dwtn_01's round lines end where the riders stood, so they chained again within a second (28 of 121 chains). A rider not there after `RIDE_OVER_TICKS` (12 s) is placed on the line by the stuck respawn.

**Files.** `crates/skate-game/src/living_world/mod.rs`, `living_world/npc_sim.rs`, `contest_ai_host.rs`.

**Verification.** Desktop contest runs street_dwtn_01 (2026-11-12): line changes within 3 s of the last 0 of 61 (was 28 of 121); 45 of 61 rode to their next line, 12 were placed after 12 s; 0 physics errors.

**Arrival further along (2026-11-12, ours).** The placed riders had ridden onto their next line part-way along (on the path, inside the lane, at segment 4 or 5) and never came within the lost radius of its start node, so they were placed after 12 s although they were riding it (run 13:22: 15 placed of 61). A rider the follower has on the path at or past the chain node now counts as arrived. Run 13:36: 48 of 61 reached their next line, 10 placed (was 15), 0 chains within 3 s of the last, 0 physics errors. The 10 left had chained to a line whose start was 25 to 40 m away (the nearest allowed start, as retail, b1017) and did not get there in 12 s.

### Player pinned through the countdown (2026-11-12)

**Retail.** setup_round pins every competitor (PinAI), run_round unpins them and end_round pins them again until the cleanup (b877). For the local player, `AI.PinAI` / `AI.UnpinAI` (8284ADC8 / 8284AF20) post `cMsgPinPlayer` (0x7949DAC1, flag 1 / 0) instead of setting the AI skater's bit; the PlayerUI handler (82899C90) forwards {player id, flag} as record type 7, which sets or clears the same skater bit (+0x770 0x04000000, research b116 §3). While it is set the skater's controller skips its tick input (b121, b78), and the actor's physics setup (82593640) copies the bit every tick into the physics packet's force-brake byte (+0x2A2C, our `force_braking_10796`), which brakes a skater riding on 3+ wheels once it is nearly stopped: a skater placed on a sloped start slot stays there. Readers of the bit (recomp scan, `.local/tools/find-field-bit-readers.ps1 -Offset 1904 -Shift 6`): the AI path controllers, 82593640, 8259FC28 and the actor state hash 82593BA8. Races pin the player in setup_code and again at the finish, and unpin at GO (b982).

**Change.** `Contests::player_pinned` (setup_round through the countdown, and from end_round on) and a race before GO / after the finish feed one `input::player_pinned`. While it is true the published pad actions are neutral (a human player cannot push off early), the player's physics profile requests the force brake (`GamePhysics::set_pinned` -> `AnimationProfile::force_braking`, which existed but was never set), and the autopilot holds (`Autopilot::hold`). Mods still override the actions on top of the pin (`modding::override_actions`), so a mod can drive or free the player.

**Files.** `crates/skate-game/src/input.rs`, `physics.rs`, `autopilot.rs`, `contest_host.rs`.

**Verification.** Desktop run: run 1 started 18:40:06.977, the autopilot pushed off at 18:40:06.993 having moved 0.000 m during the hold. Human pin (dev aid `SKATE_TEST_PRESS=a` pulses push and logs the skater's movement while pinned; `.local/tools/desktop-contest-run.ps1 -Press a`), street_dwtn_01 before the force brake: rounds 1 / 2 moved 0.081 / 0.064 m while pinned and 9.2 / 8.3 m in the 3 s after GO; round 3 (a downhill start slot) rolled 10.3 m during the countdown. With the force brake wired (diagnostic once a second while pinned): rounds 1 / 2 settle below 0.1 m/s on 4 wheels and the brake bit is on; round 3 is still 0.98 m/s on 2 wheels 16 ticks after the arrival, reaches 7.3 m/s, the brake never engages and it rolls 10.3 m. Round 3's slot 0 is the retail locator child 0 (`82910EB0` copies child[slot] as is, b989), facing down a slope of about 20 degrees (1.55 m drop over 4.1 m); the teleport's ground fit (`82598428`) keeps the locator's rotation and only drops the position. The brake rule (state ticks > 5, speed < 0.1, Ground state, 3+ wheels) cannot catch a skater there, so as ported retail would roll too. OPEN: confirm in retail / the recomp whether the player rolls at that start.

### Autopilot push and brake (2026-11-12, ours)

**Problem.** The test autopilot pushed and then braked straight away.

**Cause.** Its push aimed at the recorded speed here (or a jump's takeoff speed) while its brake fires above 1.25x the slowest recorded speed in the next 60 frames: it pushed 6.4 -> 8.5 m/s at 7.0 recorded and braked 0.6 s later for 5.4 ahead.

**Change.** `autopilot_brain::push_speed`: the push aims no faster than that slowest speed ahead unless a jump needs more; the brake's margin absorbs a push's overshoot. Test `push_aims_no_faster_than_the_slower_stretch_ahead_unless_a_jump_needs_it`.

**Verification.** Brakes within 2 s of a push: 6 of 38 (was 11 of 21).

**Repeated brakes (2026-11-12, ours).** That run had 52 brakes (all the autopilot's; NPC skaters keep retail's `sub_8246B810` rule), 18 of them a repeat at the same spot under 3 s after the last: a brake released at 1.25x the speed ahead, the downhill sped the skater up again and it braked again (node 39: 2.4 to 2.6 m/s for 1.7 ahead, every 1.5 s). `BrakeRules::release_factor` (1.0): a running brake goes on down to the speed ahead itself.

**New lines in a contest (2026-11-12, ours).** The autopilot rode the same few lines back and forth at one spot (round 3: lines 14 and 15 five times in a row). In a contest it now picks its next line like a contest rider (`contest_lines`: lines it has not ridden this round first; the ridden-line lists live while the contest runs). Run 13:46 (`.local/tools/autopilot-line-revisits.ps1`): round 3 12 distinct lines, 0 revisits (was 5 / 8); round 2 7 / 0; round 1 3 revisits from mid-line switches for a jump; 0 physics errors. Test `a_running_brake_holds_down_to_the_speed_ahead`. Desktop autopilot run street_dwtn_01 (5 min, 3 rounds): 40 brakes, 9 repeats (was 52 / 18); 0 physics errors.

**Open.** Mod reach: the rule is on for every contest; a per-contest switch (Lua API 2) is not there yet.

### Films and follow the leader: the shared machine (2026-11-12, groundwork)

**Retail.** Films (ChallengeType 7, 26 rows), anywhere films (0x27, 10) and follow the leader (0x17, 7) run the state graph `objectives_shared`; photos (0x26, 0x25) run `photo_skate2` = it plus a photo state and shot picker (research b875). Follow the leader's own branches: the distance meter at the countdown, the leader reaching `FTLEndVolume` opens a 10 s window (the leader is pinned), the window running out ends the run Abandoned, a wipeout does nothing (`AllowPlayerBail`), the objective's distance failure (`Leader.GetDistanceToNearestAISkater() >= 100` on ftl_univ_02) ends it (b1006).

**Change.** `crates/skate-core/src/challenges/film_run.rs`: the graph as an engine-independent machine in the own the spot / tutorial runner style (deferred state changes, enter on flush): 18 states (initial .. complete), the per-type rule table (`Rules::retail`), `ChallengeResultSelector` (films repair and go on unless every objective is complete or the film timer ran out; follow the leader ends unless a boundary it has was left [inferred, b875 §5]), the timers (countdown delay 1.5 s, PrefilmTime, the film timer with its low-time warning, out of bounds 5 s, owned pending 0.5 s, wipeout 1.5 s, objective failed 1.5 s, AI restart 1 s / 0.2 s, the FTL window 10 s, check_ai poll 0.25 s), the result mapping (Win -> Owned, Kill -> Killed, Lose -> Abandoned). Every row value and graph constant is in `Params` with the family defaults (`Params::retail`), so a mod row can change them.

Follow the leader (next section), films and anywhere films are hosted by `ftl_host.rs`; photos run on the retail `photo_skate2` graph (`challenge_graph_films.rs`). This machine leaves out SimulPlay and the photo states.

**Verification.** Tests `follow_the_leader_wins_when_the_owned_objective_completes_and_waits_half_a_second_for_a_kill`, `follow_the_leader_ends_abandoned_when_the_ten_second_window_runs_out_and_a_bail_changes_nothing`, `follow_the_leader_too_far_behind_fails_the_objective_and_ends_the_run`, `a_film_runs_out_of_time_and_a_wipeout_rearms_instead_of_ending`, `leaving_a_films_boundary_counts_down_and_coming_back_cancels_it`, `a_kill_beats_a_pending_owned_and_the_retail_values_are_data`.

### Follow the leader in play (2026-11-12)

**Retail.** Follow the leader runs the shared machine above with Kind Follow (b1006): the player starts on slot 0 of the start locator and the leader (competitor 1) on slot 1. Both are held through the countdown, then the leader rides its recorded line. The owned objective completes when the player enters the end volume. The objective's inline failure (`FailureObjectives`, checked after the with-events rows) ends the run when the leader gets too far ahead (`Leader.GetDistanceToNearestAISkater() >= FTLMaxFollowDistance`: 40 / 50 / 100 m by row). When the leader's body reaches the end volume, it is pinned and a 10 s window opens. While it rides, the follower band (b969) changes its speed from 0 at 5 m to plus or minus 12.5 % at 15 m from the player.

**Change.**
- `tools/asset_pipeline/challenges.py`: `follow()` exports `follow_the_leaders` (6 rows: start with slots, end volume, max follow distance, row params, competitors, owned / killed objective rows). Objective rows now also carry `failures_inline` (condition + failure text).
- `crates/skate-core/src/challenges/api.rs`: Leader API (`GetDistanceToNearestAISkater`, `GetDistanceToSkater(n)`, `Add/RemoveFollowIndicator`) on `SkaterFacts::competitor_distances`.
- `crates/skate-core/src/challenges/race_ai.rs`: `FollowerBand` + `follower_band` (data, a mod can change or switch it off).
- `crates/skate-game/src/challenge_objectives.rs`: inline failures load after the with-events rows of their objective (row index past them, `ObjectiveData::inline_failure`).
- `crates/skate-game/src/ftl_host.rs`: the host. It handles start via `SKATE_FTL=<id>`, the leader on the contest rider code (`contest_ai_host.rs`, now with a per-rider speed scale), distances, the leader's end-volume entry by its body, the player pin, the 10 s window on the timer HUD, the failure central message, the end dialog and the career result.

**Killed it group (2026-11-13).** No retail follow the leader row has a killed it list: the export (`ObjectivesKilledIt`, inherited through the family) is empty on all 6 rows, none of the 126 killable challenges in `progression.json` is a follow the leader, and every FTL killed reward is 0. The graph still builds a killed group from the list like the films (make_objectives, b875), so `ftl_host.rs` now runs a row's killed list as its own group next to the owned one: its completion ends the run with Kill (the shared machine cancels a pending owned), its failures and hint rows work as the owned ones, and the end dialog shows killed. A mod row can add one. Test `a_killed_it_list_runs_as_its_own_group_and_completes_on_its_own`.

**Sign-up (2026-11-13).** The sign-up prompt (b849 / b851) is the same for every challenge kind: the SignUpManager lists every challenge whose sign-up sphere (Location, GlobalActivateRadius) holds the player. It was fed own the spot rows only. Each follow the leader row's export already had its locator and radius (3 m on all 6 rows), so the prompt now takes `Offer`s (id, title, type, sphere) from own the spot rows and follow the leader rows alike, with the same order, overlay state (1 for a non own the spot), pick popup, mod / career gate and poster (without own the spot's objective titles, which 8264D130 adds for type 9 only). A `ChallengeSignUp` for a follow the leader row starts it in `ftl_host.rs` when no challenge or tutorial runs, so the career's first challenge (ftl_univ_02 on University, b976) starts too. `SKATE_FTL` stays as a test aid.

Races and contests (demos too) join the same prompt. `challenges.py` exported their radius but not their Location; a shared `sign_up_location` now exports it for races, contests and follow the leader (the district's locators, else the challenge hull's). Fresh export: 10 / 10 races, 24 / 26 contests (street_dtwn_01 borrows another contest's locators, vert_skp5_01 has no map) and 6 / 6 follow the leader rows have one; contests and follow the leader rows are otherwise identical to the previous export. `challenges::SignUpFields` (flattened into the race, contest and follow the leader rows) builds each row's `Offer`; `race_host.rs` and `contest_host.rs` start a signed-up row when no challenge, tutorial or run of their own is going, like `ftl_host.rs`. The prompt is hidden while any challenge, tutorial, race, contest or follow the leader runs. Installs need Refresh Game Files for the race and contest locations (follow the leader had them already). Tests `a_race_or_contest_row_offers_its_sphere_on_its_own_map_only`, `rows_with_a_sign_up_sphere_on_this_map_are_offered_to_the_prompt`. Desktop run 2026-11-13 09:14 (University, `SKATE_VERIFY_CHALLENGE=ftl_univ_02`, no `SKATE_FTL`): the skater placed at the locator, the prompt listed ftl_univ_02, the press signed up, `ftl_host` started the run 4 ms later, the countdown released the player 1.5 s after, the follow indicator went on and the leader rode off with the player behind (verify shot).

The band's sign (2026-12-10, recomp 8246F300) [code]: offset = player - leader, dot with the leader's facing (82468FC0); `vcmpgtfp128.` 0 > dot sets cr6 all-true, and that bit negates the ramp, so the player behind the leader slows it and the player ahead speeds it up, as ours does (`race_ai::follower_band`). **Not yet (NOT RETAIL YET, logged).** Discovery by the follow the leader boundary.

**Verification.** Tests `leader_calls_read_competitor_distances_and_push_the_indicator`, `inline_failures_fire_after_the_with_events_rows`, `the_follower_band_ramps_from_five_to_fifteen_meters_and_slows_a_leader_the_player_trails`, `rows_become_follow_params_with_the_end_volume_and_their_competitors`, plus the film_run tests above.

### Contest announcer (2026-12-17)

**Problem.** No challenge named the announcer character, so the announcer channel found no line in any contest (word 0 stayed 0: no record matches), and the wrong trick type warning had no voice.

**Root cause / evidence** (research `.local/research/b1095-contest-announcer.md`, checked against the disc data). [code] `sub_82488330` binds the audio system's +1036 from the running challenge's row: its RefSpec 0xD7BB2B160CAF8ED6 leads to the challenge's `challenge_local_data` row (class 0x46A56ADDF284C381, key = the id's hash), field 0x4F16BE5B61BCC625 (type `Sk8::Audio::eSk8Characters`); no running challenge = 104 (nobody). [data] street_dwtn_01 = 36, vert_univ_04 = 4, race_dwtn_01 = 15, demo_indu_01 = 35 (read from the disc vaults by main). Only models 35 / 36 have an announcer id, so contests speak and races do not. [data] Event 24684 = `307_TypeWrong`, 24724 = `483_GloryRun` (the install's announcer events).

**Change.** `challenges.py` writes `announcer` on every challenge row (104 without a row); `contest_host::sync_announcer` sets `LivingWorldAudio::announcer` while a contest runs and clears it after; the wrong type warning sends `AnnouncerSpeechEvent` 24684 with the modifier bit (`type_wrong_words`). A mod still names its own announcer through `sdk.world_audio.announcer` (the engine's wins while a contest runs).

**Glory run (483).** setup_code's UpdateScore closure (@415-503 and @504-731, read 2026-12-17): the scorer moves up one place at a time past a competitor with a strictly lower round score; passing into first place sets TookTheLead, and so do the round's first points (PointsScoredInThisRound, reset per round). With TookTheLead, teams off, not a Photo challenge and the round's RunType SoloRun or SoloRunCycle, the closure plays `PlayAnnouncerSpeech(483)` (`483_GloryRun`, event 24724, word 0 only) after the NPC lead lines; any competitor. Ours: `took_the_lead` and the 483 send in the score loop. [inferred] eRunType values by the enum's string order (b877: SoloRun 1, SoloRunCycle 2; the disc uses 1 in 5 rounds); a scorer tied with the leader before the score counts as not leading; only scored lines feed it (the SoloRun AI rolls at setup do not).

**New lead message.** In a contest's other rounds (not SoloRun / SoloRunCycle) the same closure shows `ShowModifiedCentralMessage(C.CentralMessageHALIDNewLeadYou)` for the player, else `C.CentralMessageHALIDNewLead` in White with the competitor's name (@611-631). Ours: `new_lead_message` (the name id is looked up as text, `CentralMessage::localize_args`); the export reads both ids through the framework chain (`lead_messages`). [data] Only two framework rows carry them (0x4F6CAF7A806B0522: ID_CONTEST_CENTRALMESSAGE_NEWLEADYOU / ID_CONTEST_MODCENTRALMESSAGE_NEWLEAD; 0x53D47C6811758DEF: ID_SKATE_NEWLEADERYOU / ID_SKATE_NEWLEADER), and no disc challenge's parameter chain reaches either (main walked all 312 local rows 2026-12-17; contests run street/vert -> contests -> default), so on the disc the contests export none and show nothing; a row that sets them (a mod) shows them. Not checked: what retail draws for a nil id.

**Lead lines.** Each round row carries tSpeechInfo {u32 character, u16 script line, u16} for AudioNewLeader (411, `411_new_lead`), AudioLeadLate (413, `413_Leadlate`) and AudioLeadEarly (line 0 on every disc row), plus AudioNewLeaderPoints / AudioNewLeaderTime / AudioLeadLateTime / AudioLeadEarlyTime ([data] read 2026-12-17; research b1096). UpdateScore (@504-731, read): teams on, PlayNPCSpeechUsingAttribute(AudioNewLeader) when a team passes the other; solo runs, AudioNewLeader about the leader, then AudioLeadLate when the player leads with less than AudioLeadLateTime left, then 483; other rounds, AudioLeadEarly within AudioLeadEarlyTime seconds of the round start, else a NewLeaderTimerID of AudioNewLeaderTime seconds, then the same late line. run_round.timerexpired (@249-297, read): at the timer, AudioNewLeader about the rank 1 competitor when it leads rank 2 by at least AudioNewLeaderPoints. PlayNPCSpeechUsingAttributeAndSkaterIndex passes the skater's character as the line's pro (82843A08, b1096). Ours: the export's round `speech`; `lead_lines` / `new_leader_on_expiry` and the timer in contest_host.rs; the line names its announcer event by script id (`411` -> `411_new_lead`), the pro is the competitor's voice (player 0). [inferred] The line's own character is not sent: the challenge's announcer speaks it (equal on every disc contest: lines 35 / 36 vs announcer 35 / 36, checked by the export 2026-12-17); team ranks before the first score; ties ranked by competitor order.

**Round lines.** Each round row also carries AudioRoundStart (403 `403_start`), AudioRoundStartHistory (481 / 482 / 436 on a few rows), AudioRoundEnd (424 `424_time_up`), AudioRoundEndWarning (408 `408_time`) with AudioRoundEndWarningTime, and AudioOutOfBoundsWarning (415 `415_oob`) with AudioOutOfBoundsWarningTime ([data] b1096). Retail (contest_shared, read 2026-12-18): countdown.stateenter @103-116 plays AudioRoundStart with the round number as the modifier (sub_824AA378 event 0x6000: word 7 = 1 << (n - 1) [code, Ghidra]); @117-180 records the earlier round's winner (RoundStandings[1].CIndex, or with teams the player when the player's team won every round so far) and from round 2 plays AudioRoundStartHistory when every recorded winner is the player. run_round.stateenter @110-129 starts AudioRoundEndTimerID at RoundTime - 3 s and AudioRoundEndWarningTimerID at RoundTime - AudioRoundEndWarningTime; timerexpired @188-228 plays AudioRoundEnd (before the AlmostOver music) and AudioRoundEndWarning. triggerexitcollision @13-44 starts OOBTimerID (AudioOutOfBoundsWarningTime) when the player leaves RoundBoundary and the round has the line; triggerentercollision @44-54 removes it; timerexpired @229-248 plays AudioOutOfBoundsWarning. setup_round keeps RoundStandings into the countdown and rebuilds it only for solo run rounds (sorted by the AI's random scores, @846-932), so before a solo round the recorded winner is that round's top AI. Ours: `round_start_lines`, `round_winner`, `next_leader` (the standings' first place changes only on a strictly higher score [inferred: equal to UpdateScore's one place at a time]), the end line on the core's audio end timer (MusicTrigger 6), the warning and out of bounds timers in the host. Fixed with it: the lead lines and the glory run read the next round's row (`rounds.get(round)` with the 1-based round), so the last round had none.

**Results lines.** Round rows also carry AudioResultsScreen (425 on 36 rows, 498 `498_TeamResults` on 28, 442 on 1), AudioResultsScreenWin / Lose (1238 / 1239 on one round, character 4), AudioRunComplete (417 on 10) and AudioEliminated (none) ([data], export 2026-12-18). Retail results_screen.stateenter @776-831 (SinglePlayer): with ContestElimination and the player eliminated, AudioEliminated; otherwise AudioResultsScreen with the round number as the modifier, then AudioResultsScreenWin when RoundStandings[1].CIndex is the player, else AudioResultsScreenLose. Ours: `results_lines` on the core's RoundResults, the win by the tracked standings leader. Path end: triggerentercollision @197-264 plays AudioRunComplete when the player (CIndex == LocalPlayerIndex) enters the round's PathEndVolume while ScoringEnabled, and @353-366 ends a TimedRunSingle round for the player. Ours: the export writes `path_end_volume` (shape from the round's hull, as the boundary); the host plays AudioRunComplete and sends the core's PathEnd when the player enters it during the run (ScoringEnabled read as the run_round state [inferred]). On the disc only two rounds have a PathEndVolume ([data], export 2026-12-18): vert_univ_04 (TimedRunSingle, spot volume 010: the round ends there) and street_indu_02 round 2 (normal run, its own boundary: nothing happens there). None of the 10 rounds with AudioRunComplete has one, so retail never says 417 with the disc data, and neither do we. Not ported because no disc round reaches them: the solo run path end (@265-311: stop the round timer, pin the AI, ID_CHALLENGE_SOLORUN_NEWBEST or ID_CHALLENGE_SOLORUN_COMPLETE, a 2 s pause timer) and the TimedRunMulti / SoloRunCycle start locator cycling (@205-238, @312-352). Desktop runs 2026-12-18 (street_dwtn_01, autopilot, 3 min; sessions desktop-contest-street_dwtn_01-20261218-135351 / -135920, the second with world_speech debug logging): 408 and 424 played at their times, the round 2 start played 403 with word 7 = 2 and, after the player won round 1 (3053 to 1856), 481; 415 played on leaving the boundary. Not heard, both from starting the contest at map load: the round 1 403 (requested 9 s before the announcer bank loaded; requests without a loaded bank are dropped) and the round 1 425 (refused NotFollow(24645): the gate counts a never-played 442 as played at clock 0, and the speech clock started under 90 s before the results; retail's clock runs from the game's start, doc 15). Not ported: AudioEliminated (no elimination contest on the disc), event 498's word 31.

**NOT RETAIL YET.** Event 411's word 11 (b1096) is filled since 2026-12-19: 824AA378's 0x6004 (24580 `411_new_lead`) and 0x6032 (24626 `413_Leadlate`) branches take word 2 and word 11 from the same aud_characteristics row, word 11 = `SPCH3Type_ip_id_Ann` (`90B7031571716686`, i32; on the disc 0 for 100 models, 1 for one, 2 for 11), exported as `ped_models[..].announcer_ip` and written by `world_speech.rs` for those two events when the request names a pro (what the word selects among the takes: not read); the other families (films 30 / 40, tutorials 31, photos, races) do not name their character (none of them has an announcer id on the disc, so nothing audible changes); event 0x6000 also requests character 0x27 line 400 (`Speech_Play(sys, 0x27, 400, 0, 0)` in 824AA378, re-read 2026-12-19: a hard-coded character, the same argument the 0x6004 branch fills with the event's character for its 401 line); line 400 is the taunt family (`400_<character>_..._taunt`), and no speech bank on the disc has a clip for character 39 (announcer, maincast, livingworld and nis checked 2026-12-19: taunts exist for 1-29 and 89-96), so the request finds nothing to play and is not ported; the out of bounds effect is ported since 2026-12-20 (see "Out-of-bounds static" below); the competitor timer at AudioOutOfBoundsWarningTime + 3 s (triggerexitcollision @17-26; timerexpired @478-501 then AI.RepositionAI(id, StartLocation, id, false, 0) for that competitor, the player included [what RepositionAI does for the player is not read]) is not ported (the ReturnToChallengeArea message is: the host shows CentralMessageHALIDReturnToChallengeArea when the player leaves RoundBoundary, @31-34, the text from the contest row or the framework default); AudioEliminationContest (no disc row sets it) is not ported; the binding's hop from its arg 2 to word 17 (vt+0x3C target) is not read (b1095 part 2: the word is proven at 824AA148).

**Verification.** Test `the_wrong_type_line_carries_the_variants_modifier_bit_in_word_17`. Export: 174 rows carry `announcer` (contests 35 / 36, vert_univ_04 4, races 104 but race_dwtn_01 15), 18 s. Desktop run of street_dwtn_01 (autopilot, 2 min, 2026-12-17): `SKATE_CONTEST announcer Some(36)`, then `AUDIO_WORLD announcer speech on: 405 clips, 63 events`; no wrong type warning came up in the run, so line 307 is not heard yet. Lead lines: tests `lead_lines_follow_update_score_and_the_new_leader_timer`, `the_new_lead_message_names_the_rider_or_tells_the_player`, `passing_into_first_place_or_the_rounds_first_points_take_the_lead` (contest tests 15 passed); desktop run of street_dwtn_01 (autopilot, 2 min, 2026-12-17 23:49, log `.local/session-logs/desktop-contest-street_dwtn_01-20261217-234902`): the new leader timer fired 4 times and the announcer played `411_36_Newlead_Dill`, `_Dyrd` and `_Smith` for the matching riders; the first request (4 s after the announcer loaded) has no played line, not checked why. Not seen in a run: 413 (the player never led), the solo 411 / 483 and the team line.

### Out-of-bounds static (2026-12-20)

**Retail.** Leaving the challenge area fills the screen with static that grows over 5 seconds; then the player is put back inside the area (the user's retail play). contest_shared run_round.timerexpired @233-239 starts it with Effects.StartEffect(eChallengeEffect.OOB, 5.0) when OOBTimerID runs out [code]; triggerentercollision @38-43 drops it with ResetEffect(OOB) for the local player [code]. The own-the-lot activities start it on leaving the boundary and move the player back to the Location when their 5 s out-of-bounds timer ends (`activity_run.rs`, b1088). Native side: Fade_Start mode 0 ramps cMsgOutOfBoundaryAmount 0 to 1 over the time and a full-screen post pass draws it (research b1099; the picture: "The look" below).

**Ours.** `crates/skate-game/src/oob_static.rs`: `OobStatic` ramps 0 to 1 over the given seconds and ends with the ramp, `reset` drops it at once; a full-screen post pass on the gameplay camera (`oob_static.wgsl`) draws retail's noise at that amount, under the HUD ("Draw order" below). Activities: `Command::OutOfBoundsEffect(on)` starts it with the activity's `out_of_bounds_time` or resets it (`activity_host.rs`). Contests: when OOBTimerID runs out the static starts for 5 s (`OOB_EFFECT_SECONDS`), re-entering the boundary or the round stopping resets it (`contest_host.rs`). The player goes back to the round's start slot 0 once, on the run's `Command::Reposition` (`contest_run.rs`, the competitor's out of bounds timer at AudioOutOfBoundsWarningTime + 3 s from the exit, armed on every RoundBoundary exit, triggerexitcollision @11-26; fired by timerexpired @481-500; removed on re-entry, triggerentercollision @13-29). With the disc rows' AudioOutOfBoundsWarningTime 1 that is 4 s after the exit, 3 s into the 5 s static (the static starts at 1 s and ends at 6 s); the host holds it until the static ends ("Put-back timing" below). Test `a_competitor_out_of_bounds_too_long_goes_back_to_the_start` (one Reposition at 4 s, nothing more to past the static's end).

**Put-back timing (settled 2026-12-27).** In the graph the competitor's Reposition (outOfBoundsTimerID, AudioOutOfBoundsWarningTime + 3 s, triggerexitcollision@25; timerexpired@500 AI.RepositionAI) comes 3 s into the static (OOBTimerID at the warning time, timerexpired@239 StartEffect(OOB, 5.0)); run_round has no effectfinished handler. In retail play the player is seen going back only once the static is full (the user's account), so `contest_host` keeps a Reposition that arrives during the static (`oob_put_back`) and teleports the player when the static ends; with no static running it teleports at once; coming back inside or the round's end drops it. Not checked: whether RepositionAI's teleport transition (run_round has a teleporttransitionfinished handler; 8284A950, transition length not read) is what delays the visible move in retail.

**The look (2026-12-30, research b1227 part 3).** Retail's shader is `postfx_basictex_fisheye_noisePS` ([shader] disassembled from `shaders_final.big`; that technique 0x404923F8 runs this program is [inferred]: of the four post shaders extracted only this one has the noise constants).
- Texture (827ED7E8) [code]: 64 x 64, four channels, each channel of each texel 255 when a random byte is above 128, else 0.
- Phases (827EDE58) [code, image constants]: every call adds 0.045 to phase 1 and 0.06 to phase 2, wrapping at 4; a phase crossfades one channel into the next (channel floor(p) at 1 - fract(p), the next at fract(p)). The scroll is four new random numbers in [0, 1) per call.
- Pixel [shader]: n1 = noise(uv x (10, 5.625) + scroll.xy) . weights 1, n2 = noise(uv x (11, 6.625) + scroll.zw) . weights 2, speck = saturate(2 (n1 + n2) - 2), color = scene x vignette x (1 - s) + speck x s, with s = min(1, amount). So mostly black with bright specks, black and white only once the ramp is full.

Ours: the texture is built once at startup with the session marker's generator (`session_marker/noise.rs`, the same shader's noise); the shader does the rest from one small uniform (no texture upload per frame). `StaticLook` (a resource) holds every value with retail's as the default: texture size, threshold, steps per second, phase steps, tilings, gain, offset; changing it takes effect at once (the texture is rebuilt only when its size or threshold changes). The pattern steps on the game clock while the static shows, so its speed does not depend on the frame rate.
- Step rate: retail steps once per rendered frame, by fixed amounts with no time in them [code: 827FF7D0 (frame render) -> 827F53B0 -> 827F50B0 -> 827EE180 -> 827EDE58]. At the shipped game's 30 fps that is 30 steps per second, our rule for retail's per-frame behavior. The session marker's effect steps the same noise at 60 per second; no source for that rate was found, and it is left as it is.
- [inferred] Linear filtering of the noise (as the marker's effect; retail's sampler state is not read).
- The mix is retail's, in display values: the pass reads the finished picture, encodes it to sRGB, mixes and decodes it again (the view's texture holds linear values). Since 2026-12-30; before that a UI layer blended linear values over everything, and a bright speck over a mid gray scene came out too dark.
- While the world is paused the static is hidden, as in retail: 827EDE58 uses strength 0 when PauseMan's world bit (1) is paused [code: `skate3_recomp.38.cpp:11591-11617`, bit test 82562148]. Ours takes the pause menu (the paused game clock), `ThePauseMan` and a mod's pause.

**Settled from the code (2026-12-30).** Line numbers are `skate3_recomp.38.cpp`.
- Lens warp and vignette: neutral in ordinary play, so there is nothing to port. PostFx_SetTintConstants 827F2828 sets f_Fisheye_Warp to (0, 1, 0, 0) unless the post flags (+0xD5C) carry 0x20 [code :22529-22551; value b1077]. 827F4D28 gives the static flags 286 (0x11E) | 0x80, without 0x20; only the modes 4414 and 6462 carry it, and the static's amount is in neither's conditions [code :28304-28325, :28328-28395, :28438-28471, :28495-28511]. With that warp the frame is sampled at its own position, and the gradient at u = 1, v = 0 (offset x 0 as captured, b1077), whose texel is white and whose address mode is clamp [data: the dumped texture and its fetch constant], so the shade is 1. If one of those modes is on while the static runs (an ICE scene uses the lens), retail draws the static over the warped, shaded frame, and so does ours: the lens pass runs first.
- Second strength source, +0xC44: always 0 as far as the code shows. The one float store at that offset in the whole image is 827EB510's initialization to 0.0 [code :6138-6142, constant 82165A10]; 827EDE58 and 827F4D28 only read it. Not ruled out: a write through a pointer to another base.
- Blend space: display values. The noise program has no encode or decode around `scene x (1 - s) + speck x s` [shader], and its scene input `f_video_screen_texture` is bound from the same slot (+232, then +664) as the main pass's `f_screen_texture` [code :8825-8833, :8022-8032], where the scene is square root encoded (doc 55); the main pass ends in the color cube, whose output is display values. That +232 holds the main pass's output by then is [inferred]. Not read: the format of the target it writes (+228).
- Still open: the noise sampler's filter.

**Draw order (2026-12-30).** Retail's frame function 827FF7D0 runs the post effects (827F53B0 -> 827F50B0 -> 827EE180) before Screen_Render2D (825D9168) [code], so the static covers the 3D picture and the HUD stays clean on top. Ours, in the gameplay camera's `Core3d` graph: Tonemapping, the retail tone pass (`ExposureLabel`), the scene lens and the menu blur (no order between those two), `EndMainPassPostProcessing`, the static, `UiPass`, Upscaling. The camera draws into the scene image, and the output camera shows that image with the HUD and menus over it (`graphics_menu.rs`).
- Only the gameplay camera carries `StaticView`: video screens, skater photos and mod captures have cameras of their own and never show the static. Replay photos and Save to PC read the scene image, so a frame saved while the static runs has it in the picture.
- While the static is hidden the pass returns before it touches the picture, and nothing is uploaded.
- The pass draws at the internal resolution (the overlay's scale setting), like the rest of the picture.

**Mods.** `sdk.world.set_tuning("oob_static", patch)`; unset fields keep retail's value, the first mod to set a field wins, and a stopped mod's patch is dropped. Read back with `world_tuning:oob_static`.

| Field | Default | Range |
|---|---|---|
| `enabled` | true | false hides the static; the timers and the put-back stay |
| `texture_size` | 64 | 1..512 texels |
| `threshold` | 128 | 0..255, a random byte above it is white |
| `steps_per_second` | 30 | 0..240 |
| `phase_steps` | {0.045, 0.06} | each 0..4 |
| `tilings` | {{10, 5.625}, {11, 6.625}} | each 0..256 |
| `gain`, `offset` | 2, -2 | each -16..16 |

`StaticLook`'s defaults are constants, so no base copy is kept. At most 16 pattern steps run per frame, so a high `steps_per_second` runs slower at a low frame rate.

**Where retail puts the contest player back (checked 2026-12-23).** Leaving RoundBoundary (run_round.triggerexitcollision @13-44) starts two timers, the competitor's outOfBoundsTimerID at AudioOutOfBoundsWarningTime + 3 s for every competitor, and (local player, rounds with AudioOutOfBoundsWarning) OOBTimerID at AudioOutOfBoundsWarningTime. OOBTimerID (timerexpired @229-248) starts the effect (5 s) and the warning speech only; run_round has no effectfinished handler, and the native cMsgEffectFinished handler 825ED368 acts on mode 1 (FadeIn) for the sign-up screen only. The competitor timer (@478-501) calls AI.RepositionAI(id, CurRound.StartLocation, id, false, 0) for that competitor, the player included (id 0 = slot 0, as ours). So the code repositions 3 s into the 5 s static (ours holds that reposition until the static ends, see "Put-back timing" above); RepositionAI (8284A950) calls Teleport_TeleportPlayer on the teleport manager (+0x184) with the id, the location, the slot, false and time 0, a teleport transition (the run scripts wait for TeleportTransitionFinished after it, b1003 / b1005); how long that transition takes for the player is not read. guess_Boundary_UpdateTrigger 8256A0F0 is the world boundary (a radius check, guess_Checkpoint_SelectManual, guess_Teleport_RequestA), not the contest volume. The contest timer before the static only runs on rounds that carry AudioOutOfBoundsWarning (as the script's triggerexitcollision does).

**Verification.** Tests `the_static_grows_over_its_time_then_goes_away`, `a_reset_drops_the_static_at_once`, `the_noise_texture_has_retails_distribution_and_is_repeatable`, `the_phases_follow_the_clock_and_crossfade_neighboring_channels`, `the_scroll_changes_every_step_and_not_between_steps`, `the_static_shader_validates`, `the_static_hides_while_paused_or_switched_off`, `the_static_mixes_display_values`, `the_pass_draws_only_while_the_static_shows`, `only_the_gameplay_camera_gets_the_static`, `the_pass_runs_after_the_picture_and_before_the_ui`; the tuning domain: `oob_static_patches_retails_look_and_resets_on_disable` (skate-game), `patches_parse_validate_and_reject_unknown_fields` (skate-mods). Not seen in game yet.

### The scene of the first sign-up (2026-12-30)

[code] The SignupPresentationManager (vtable 822FF46C) plays the row's `tChallengePresentationEvent` list (field
0x96A46E5F831631C6) at the sign-up when the challenge was not seen yet, and marks it seen (8255CCB0, 8255CAA8). The sign-up
waits in state 4 until every listener reports done (82D531A0 polls 82675910); only then does the challenge start. 13 own
the lot rows and two contests have such a list. `vert_univ_01` and `street_univ_01` share one mark, `contest_intro`: the
scene plays before the first of them only.

Ours: own the lot plays it from the activity's `show_nis` (`activity_host.rs`), the contests in `contest_host.rs`
(`sign_up_scene`), before their intro. The setup writes `sign_up_events` and `sign_up_seen`: Refresh Game Files. Without
them the challenge starts at once, as before. Not seen in game.

### Replays of films and photos (2026-12-30)

[data: `objectives_shared` and `photo_skate2` bytecode] A run starts from StoredCompletionType (make_objectives@22-44): the
goals picked in the "own it or kill it" question (GetDesiredReplayType), else the saved result. With `Abandoned` it is a
first attempt. Else it is a replay:

| | First attempt | Replay |
|---|---|---|
| Listed on the HUD (prefilm_display.hudloaded) | own it goals | kill it goals, own it goals when the row has none |
| Ends the run (allobjectivecomplete@77-98) | either group | kill it goals; own it goals only when the row has no kill it goals |
| A failed goal loses (objectivefailed@38-66) | own it goals only | kill it goals only; own it goals when the row has no kill it goals |
| Leaving the photo boundary (leftobjectivescoringboundary@54-73) | own it goals | kill it goals only |

Of 65 rows, 40 have kill it goals (20 of 33 films, 20 of 32 photos). Ours: `Params.stored` / `killed_group` (`film_run.rs`), set
in `ftl_host.rs` from `challenge_map::stored_result`; the graph run gets the same value. Before this a failed kill it goal
also lost a first attempt. Tests: `a_replay_is_judged_on_its_killed_it_goals`,
`retail_graph_judges_a_replay_on_its_killed_it_goals` (on the disc's own script). Not seen in game.

### Films in play (2026-11-13)

**Retail.** Spot films (ChallengeType 7, 22 rows on the three maps) run the same `objectives_shared` graph as follow the leader, with no competitors (b999). Offline there is **no film timer**: the graph adds the TotalFilmTime timer only in simul play (countdown.timerexpired@19-27), so a single player film has no time limit; the low-time speech still plays at TotalFilmTime minus FilmTimerLowLimit (175 s). A wipeout fails every objective, and 1.5 s later the objectives start over and the player goes back to the start; leaving the boundary for OutOfBoundsTime (5 s) also sends the player back to the start and the film goes on. The run ends Owned when every objective of the owned group completes (0.5 s owned pending), Killed when the killed group completes. Anywhere films (type 39, 10 rows) run the same graph but start where the player is (b1003).

**Change.**
- `film_run.rs`: the film timer runs only with `Params::simul_play` (default false, a mod can switch the timed variant on); the low-time speech runs whenever the row sets FilmTimerLowLimit (anywhere films set none: no warning). The out-of-bounds handler reads the selector before it sets the out-of-bounds flag (timerexpired@0-3), so a film repositions once; the flag left set repositions again at the selector's next call, as in retail.
- `challenges.py`: `follow()` exports films and anywhere films too (`films` in challenges.json: the start, boundary, owned / killed objective rows, sign-up spot and the row values, FilmTimerLowLimit as Int16; no start or hull needed for anywhere films; AllowPlayerBail defaults to true only for follow the leader). 32 rows: 22 spot films complete; left out for no hull: film_dwtn_cplaza_01, film_ind_01, film_skpk_univ_01, film_univ_09.
- `ftl_host.rs` hosts every objectives_shared row: the kind from the row's family, the film values over the family defaults, no leader and no AI wait for films, sign-up through the same prompt, `SKATE_FILM=<id>` as a test start. `SKATE_FTL` and `SKATE_FILM` switch the challenges opt-in on for that run, like `SKATE_CONTEST` / `SKATE_RACE` (they did not: a laptop film run with the opt-in off never started, 2026-11-13). `ResetObjectives` while running (a film's wipeout, objective failure or session marker) starts the objectives over at once; at a restart the countdown activates them. Leaving the boundary shows the retail "Return to Challenge Area!" text. A second reposition while the player is already on the way to the start is the same move.
- The objectives (2026-11-13 afternoon). The objective list on the HUD: each row's title is its tObjectiveDefinition words 3 and 4 (b947), shown only when DisplayInHUD, with its state (active, complete, failed) from the owned group. `challenges.py` exports the volumes the objective rows test (`objective_volumes`, shape from the hull) and the host arms them at the start; before, the map had none of them, so no objective could see the player in its spot. The films' flow mode 0 activates every objective at the start (b934), not only the first. Both groups use the tutorials' feed (`ObjectiveFeed`: skater facts, the frame's messages, one evaluation per 60 Hz tick).
- The test autopilot keeps to the recorded lines through the objective volumes, first the ones that do a trick inside one (mine, not retail; a test aid).

**Verification.** Tests `an_offline_film_has_no_time_limit_but_keeps_the_low_time_speech`, `a_film_in_simul_play_runs_out_of_time_and_a_wipeout_rearms_instead_of_ending`, `leaving_a_films_boundary_counts_down_and_coming_back_cancels_it` (one reposition), `a_film_row_runs_on_the_same_host_without_a_leader_or_a_film_clock`, `a_films_objectives_all_start_active_not_only_the_first`, `the_objective_hud_lists_the_shown_objectives_with_their_titles_and_states`, and `film_univ_02_grind_objectives_complete_from_the_exported_rows` (data-gated, SKATE_TEST_ASSETS: the exported rows and volumes; a clean line that grinds in the planter volume completes objective 2 and its HUD row, the 1st stairs' rail objective 0, a grind elsewhere or a bail nothing). Desktop runs film_univ_02 on University with the test autopilot (2026-11-13 11:00 and 11:09, 3 min each): both objective groups loaded from data, the player placed at the start, no film clock, the run live for 3 minutes; the autopilot rode out of the boundary 6 times and each time "Return to Challenge Area!" showed and 5 s later the player was back at the start. Desktop runs 14:30 and 14:52 (5 min each): the HUD lists "Grind down the 1st Stairs", "Trick Down the 2nd Stairs", "Grind the Planter", all active; the autopilot rides through the gap and grind volumes but never lands a grind or trick in them, so no objective completes in those runs. Not play-tested yet.

**Anywhere films' objectives (2026-11-20, b961 §1, b1050).** Their objective rows resolve only in `data/db/skatercollections`; `challenges.py` now reads that vault last, as the lowest-priority bank, so every challenge bank's own rows win. Checked on the disc (export alone, 4.5 s): the ten `film_anyw_*` rows get 1 to 7 owned objectives each (before: none) and their highlight definitions; the only other change in challenges.json is the race gates' ribbon color key, now named `default` instead of `Hash_D7EDBD362D7D2152` (the same row: hash64("default"); the game resolves both). Needs a Refresh Game Files; not played yet.

**Central texts (2026-11-21)** [data: objectives_shared and hom_challenge constants, the handlers' calls]: every central message the graphs show is a row field, `C.CentralMessageHALID<ReturnToChallengeArea | ChallengeFailed>` in the first slot and `C.ModifiedCentralMessageHALID<LineTimerExpired | OutOfBounds | ScoredLow | TimeUp>` in the second; the Hall of Meat shows its ScoredLow through ShowCentralMessage in red (eMessageColour.Red = 1, b847). The export writes them per row (`central_messages`), `ftl_host` / `hom_host` show them (an export without them logs the message). Needs a Refresh Game Files.

**Unique tricks list (2026-12-10, b875 / b882 §5 / b1056)** [code + data]: while a film tracks unique tricks, the countdown clears the ABD list (HUD2.ABDHUDClearList) and shows the ABDHUD component (`hud2/hudabd`, now converted by `prepare_hud.py`); restart hides it. Each accepted completion commits the trick, and ABDHUDRefreshFilmTrickList (82852730) writes the list: each trick's scoring_trick label (record +0, field 843613E915014627, through 8245F120) with count 0, at most 5 entries (82659600), and sets the dirty flag +0x930, on which the component sends SetState 4 (UpdateList, 826675E0). The movie's natives ABD_GetNumTricksInList / ABD_GetTrickHalNames (labels then counts, 82662E68) read it. Not ported: SetABDGestureVisible / ShowTrickDisplayContext (the gesture panel, states 100 / 101) and the S.K.A.T.E set / copy slots (empty answers). Tests: `a_tracking_film_commits_the_unique_trick_on_each_accepted_completion`, `the_abd_list_keeps_the_first_five_labels_with_zero_counts`, `the_abd_movie_lists_the_unique_tricks` (ignored, the converted movie).

**Ported since.** The highlight reel's scene cameras (see "Highlight reel" below) and the API b961 §2 named (spin degrees, trick groups, unique tricks, ResetAllObjectives, manual distance and others; `skate-core/src/challenges/api.rs`).

<a id="photos-in-play"></a>

### Photos in play (2026-11-22; research b875 §1b, b857, b894)

**Retail** [data: photo_skate2 diffed against objectives_shared, b875]. Spot photos (ChallengeType 0x26, 22 rows on the three maps) and anywhere photos (0x25, 10 rows) run `photo_skate2`: the objectives_shared graph with `challenge_cleanup` replaced and a `display_photo` state in place of killed_it / highlight_reel. Its rule flags differ from the films': a photo never fails on a wipeout, a failed objective or the boundary (the result selector repairs and resumes until every objective is done); a wipeout re-arms the objectives 1.5 s later without a reposition and without the film's wipeout line; a failed objective re-arms after 1.5 s (ObjectiveFailedTimerID); leaving the PhotoChallengeBoundary (`leftobjectivescoringboundary`) fails the objectives with the selector deciding; each completed objective clears the reel before it adds its highlight (one shot kept). `display_photo` holds the player, waits the owned it / killed it banner time (or the failed text's delay, then end options), hides the HUD, pauses the simulation and plays the photo NIS built from the objective's highlight (`photo_generic_mid` at the row's camera spot); the NIS's challenge notify opens the shot picker (FrontEnd.OpenPhotoSelection with the NIS's frame count), its end resumes the simulation and goes to the end options. The anywhere types start where the player stands (SetSessionMarker), a restart goes back there. Photo framing is not judged by the graph: completion comes from the objective rows (volumes, tricks, IsSequenceNewlyCompletePoints).

**Change.**
- `challenges.py`: `photos` and `anywhere_photos` rows go through the film row reader into a `photos` section (32 rows on the disc: 22 spot photos with start, boundary and objectives; 10 anywhere photos with no start). `photo_ind_01` is left out (no hull), as `film_ind_01`.
- `film_run.rs`: `Kind::Photo` / `Kind::AnywherePhoto` with the rule flags and family defaults above, the replaced cleanup, `State::DisplayPhoto`, `Event::LeftScoringBoundary` / `NisChallengeNotify`, `Command::OpenPhotoSelection`.
- `ftl_host.rs`: photo rows load next to the films and start the same ways (the sign-up prompt at the row's sphere, the career, `SKATE_FILM=<id>`); the reel's end reaches the photo's pick point; a mode 3 objective volume's exit (the scoring boundary) posts LeftScoringBoundary. Rows without a start (the anywhere films and photos) now load: the run starts where the player stands and a restart teleports back there.
- Shot picker (2026-11-24): the photo NIS stays up at its end (`Replay::reel_keep_still` / `reel_still`: no time runs, the replay reads no input) and OpenPhotoSelection opens `skate_core::challenges::photo_select::PhotoSelect` over it (`photo_picker.rs`): shot 0 first, LT / RT step the shots with wraparound (`Replay::show_photo_shot` moves the picture to the n-th FREEZE_CMD 4 point, 82829C70), LB / RB saturation, d-pad up / down brightness, left / right contrast, X depth of field (cycles), Y reset (each edit back to its 0.0 entry, 82617BD8), A takes (the take glow and fake outro states, the take sound, then the store countdown of 400 update units and the finish: the NIS closes and niscomplete runs) [code 82617458 / 82617FE8 / 82618290 / 82618428; buttons from input.cfg's Apt keys and the menu table key order, matching the retail PS3 recording 2026-11-16 23:30..24:00, which shows "Pick a photo" over shots 1..8, Square Depth of Field, L Rotate camera, R Zoom camera, L1 / R1 Saturation, d-pad Brightness / Contrast, Cross Select, then a loading screen and the end options]. Data: the export's `photo_edits` (skatercollections 5CFA2765DFA23B43: brightness -0.2..0.2 by 0.05, contrast -0.5..1.0, saturation -1..1 by 0.25, depth of field 0..0.2), each photo row's `photo_layout` (local param 52FC1A3F4D7EF1D8, a reference into the magazine layout class 60510D20032AEBE9, e.g. `magazine_twopage_sbm`; MagazinePromo opens only when it resolves) and `photo_slot` (bank field A4473FA9B19FAEC9: photo_dwtn_01 1, photo_anyw_01 30; 0 = not saved). Tests `photo_select` (4), `a_photo_nis_stays_up_at_its_end_and_shows_the_picked_shot`, export `test_photo_edits_read_the_four_float_tables` / `test_photo_layout_names_the_referenced_layout_row`. Test aid `SKATE_PHOTO_PICK=<shot>`. The edits on the picture (research b1063): both message subscribers (82821810 / 828325B8, built in Presentation_Ctor) keep the values in a ScenePhotoCustomizer (vtable 823128F0; Reset 82837780 zeroes all); the ICE environment handlers add them to the photo take's own color lanes, which photo_generic_mid / photo_anywhere switch on (BRIGHTNESS / CONTRAST / SATURATE / RAWFOCUS_OVERRIDE = 1, data dump in `the_photo_scenes_freeze_on_their_shots`): near and far add rgb = take + brightness (82678F88, checked), contrast = take + contrast (82679D70), saturation = take + saturation with the near value for both bands (8267A250), NIS blur = clamp(take BLUR_INTENSITY + depth of field, 0, 1) x 3 (826765C0), view angle = take angle + lens degrees (82676D48). Ours: every reel clip now applies its NIS take's color lanes while it plays (`ice_camera::take_colours`: the lanes whose override switch is on, first key, dequantized with the ranges `sub_82903840` registers through `guess_IceLiteElementDesc_InitFloat` 82C8E7C0 as default / min / max: brightness 0 in -1..1, contrast 1 in 0..50, midpoint 0.5 in 0..1, saturation 0 in -1..10; the photo takes' raw 127 / 1311 / 23 decode to 0 / 1.0 / 0, research b1064; `colour_matrix::with_take_colour`, saturation as 1 + s in our band [inferred]), and `colour_matrix::with_photo_edits` adds the picker's brightness / contrast / saturation on top while the NIS is held, and the lens: the picker update (82617100) reads the zoom axis past the 0.2 dead zone and adds axis x -0.2 per update within +-10 degrees (`photo_picker::lens_step`), added to the held shot's field of view; the avatar move: past the dead zone on either left stick axis, both add axis x -0.4 per update (82098E30) within +-30 degrees (8282A250), and `guess_NIS_GetSkaterAttachXformTuned` (82673560) answers the take's AVATAR positions: AVATAR 0 the plain local player, 1 / 2 the NIS camera, 4 a scene object, 6 the local player turned about the take's eye by the photo yaw (about up) and pitch (about the axis across the eye-to-skater line), 7+ scene actors [code]. photo_anywhere places its eye from AVATAR 0 and looks at AVATAR 6, so the stick turns the camera in place (`photo_picker::avatar_step`, `ReelShot::camera_turned`; tests `the_left_stick_turns_the_avatar_both_axes_once_either_is_past_the_dead_zone`, `the_photo_avatar_move_turns_the_camera_in_place_like_photo_anywhere`; the stick choice is from the prompt "L Rotate camera" [inferred]). The held NIS and every reel clip hide the instant replay screen and the engine's fallback replay panel (the feed's active flag and `update_ui`; desktop runs photopick4 / photopick5 showed them over the picker, user report 2026-11-24). The photo comes from the placed photographer (the user's account of retail, 2026-11-24; code): PresMgr_BuildHandlers hands the photographer's locator interface (M+8, vtable 822FFAD4: +4 HasUserPlacedPhotographer 82568048, +8 position 82568410, +0xC direction 82568418) to the highlight manager (82BCD438, PresMgr +0x174), and its clip player 82BCE0D8 asks it for every clip: while one is placed, the clip plays `photo_anywhere_located` (string 820D4860) at the photographer's spot and facing instead of the definition's scene. That take places its eye 1 m above the spot (SPACE 3) and looks at the turned player (SPACE 2, AVATAR 6); the plain `photo_anywhere` (eye a fixed offset from the player) only plays without a placed photographer. Ours: `ReelState::photographer` (set from AnywherePhotographer each update), `next_clip` swaps the scene and place; test `a_placed_photographer_plays_the_clip_as_photo_anywhere_located_from_its_spot`. Desktop runs photopick4..6 framed a wall before this (the fixed offset at a ledge); the AVOID_STATIC / AVOID_DYNAMIC switches of photo_anywhere go to an interface (`[830840F8]`, vtable 823065C0, take reader 828F2B58) whose TU3 slots +0x10 / +0x14 avoid nothing. The picker's movie (2026-11-24): `challenge/photoselect` (template PhotoSelect) is exported with the menu movies (`tools/prepare_menu_movies.py`; needs Refresh Game Files) and the menu stage opens it while the picker is open (`retail_menu_stage`, `PHOTO_SELECT`), shows it after load and passes the picker's movie states (shot index, -1 / -2 arrows, -3 / -10 the take). It asks HUDComponents.PhotoSelect_GetNumPhotos / PhotoSelect_IsSelectionAvail (registered in 8265B870), Mission.GetChallengePhotoLayout (826186D8: base 0 when the display flag [83083C60]+0x12040 is set, taken as widescreen [inferred], else 3; +1 single-page / +2 two-page layout; the layout's family: `guess_Mission_HasPhotoLayout` 8264EB48 counts a layout only when it descends from `magazine` (collection 1E000CCE7B09B435; `default` and `billboard` do not), `guess_Mission_IsPhotoLayoutKind` 8264ECE8 gives kind 0 magazine_singlepage_fullpage, 1 _thrasher, 2 _sbm, 3 / 4 magazine_twopage (+ the display flag), 5 / 6 billboard; kinds 0..2 single page, 3+ two pages; the export walks the layout row's ancestry (`challenges.py` `layout_ancestry`: photo_dwtn_01 two pages, photo_univ_08 single page, the anywhere photos and photo_dwtn_07 / univ_08 / univ_09 none) [code + data, research b1064]) and Game.IsOnlineMode (`photo_picker::natives`); its kPhotoLayout_* constants come from an imported library (not in the exe). Test `retail_photo_select_draws` (data-gated: 45 draws). Career photo (2026-11-24, research b952 port spec): the store (82618290) of a row with a career slot (bank field A4473FA9B19FAEC9, exported as `photo_slot`: the spot photos 1..18, the anywhere photos 30..39; photo_univ_07 0 = no save) captures the held picture's world image (no UI, the replay's SceneTarget screenshot) to `settings/profiles/local/career-photos/<slot>.png` and records slot -> file, challenge, time in `index.json` (`photo_picker::career_photo_path`, `Replay::career_capture`); the finish waits 3 frames for the capture (retail finishes from the memcard request's callback). Desktop run photopick8 (photo_anyw_11, slot 32): 32.png 1280x800, the held shot from the placed photographer. Test `a_career_photo_goes_under_its_slot_and_slot_zero_stores_nothing`. The dev install got the new row fields with `.local/tools/patch-challenge-fields.py` (backup challenges.json.fields-backup). Since ported (2026-11-24): the depth of field blur (doc 43 [NIS depth of field](43-career.md#nis-depth-of-field)), MagazinePromo, the career photos on billboards ([billboards](#billboards)). The magazine page's photo effect layers (decoded 2026-12-03, research b1074: the photo_effects layout rows carry PhotoEffectLayer arrays, and `guess_PhotoEffects_ComposeLayers` 827E2020 composes the captured photo with them for both the MagazinePromo page and the saved career photo: op 1 crop, 2 a texture by name such as `magazine_photo_<id>`, 3 a filled rect, 5 the team logo, 6 / 7 runtime name texts, 8 output size). Ported 2026-12-03: the export writes each photo row's layers (`challenges.py` `photo_effects`, the nearest row in the layout's ancestry), the menu export takes the layer textures from fedynamic.big (`data/fe/source/images/magazine/`), and `skate_core::challenges::photo_effects::compose` (via `photo_compose.rs`) composes the captured photo for the MagazinePromo page and the saved career photo; textures load by asset name through the menu set, so a mod's named image replaces them. Text and logo layers (2026-12-03 evening, [code] 827E2020 / 827E41C0 / 827C7418 / 827CA878 / 827CA9B0): op 5 draws the career team's logo; op 6 is the team name (TeamBrandPresentation +0x3000, set by cMsgPresTeamBrandName from Team_SendName 827C7330); op 7 is the photo's skater (+0x3024, cMsgPresTeamBrandTeammate posted by the picker's init 82616EC0 with the challenge's byte 0AF3: 0 the profile name, 1 to 5 that teammate's name); the layer's font value picks futuraheavy (2 futuraoverprint, 3 debug), align 3 ends the text at x, 2 centers it [inferred from the printer names], else it starts at x, and the +0x34 float is a rotation in degrees (x 0.0174533). Ours draws ops 5 to 7 with the menu set's native font atlas (glyph placement as the APT text; text height = the layer rect's height [inferred]); exports before this date named ops 6 / 7 player_name / team_name and lack the skater byte (read as the player). Text layers turn by their +0x34 degrees about their origin [inferred: pivot and direction]. Image layers do not turn [code, 2026-12-10]: the texture and team logo ops (827E2F68 / 827E3070) draw only over the layer rect and never read +0x34, so the logo row's -1.5 is unused and the logo is drawn straight, as ours. Still NOT RETAIL YET: op 4's own text (its source is not decoded; no disc row uses op 4). LoadCareerPhoto in the career graphs waits for the billboard photo's load since 2026-12-11
(doc 43). Before (until 2026-11-24): no shot picker, the photo NIS's shot was taken as picked and the NIS ended at once. Research b1060 (2026-11-23) decoded the picker: FrontEnd.OpenPhotoSelection(n) (828544E0) sets the PhotoSelect screen's (FE 2) frame count +0x5C, selection-available +0x58 (n > 1), current frame +0x54 = 0, resets the photo edits and pushes FE 2; the player steps the photo NIS's shots with wraparound (cMsgNISPhotoSelect), adjusts brightness / contrast / saturation / depth of field from Attrib tables, moves the avatar and lens with the sticks, and takes the photo, which (with the row's photo layout) opens MagazinePromo, then stores a CAREERPHOTO memcard request keyed by the row's slot field and posts cMsgNISComplete (the graph's niscomplete) with FE 4 end options. The shots (2026-11-24, research b1061): NIS.GetPhotoNISCount (`NISMan_GetPhotoNISCount` 8285F220) loads the current NIS's camera take at time 0 and counts its points whose ICE element 0x8F (FREEZE_CMD) is 4: `photo_generic_mid` / `_wide` 8 shots (1.34 s to the take's end at 5.0 s, each with FREEZE_TIME 10), `photo_anywhere` 7; the `_seq` scenes and the rail tutorial's use command 5 and count 0 [data, test `the_photo_scenes_freeze_on_their_shots`]. Ours: `ice_camera::freeze_points` / `photo_shots` read them; each reel clip takes its scene take's freeze points (`replay::ReelTake`) and `replay::step_reel_cursor` holds the replay at each command 1 / 3 / 4 point for FREEZE_TIME / 30 s (a hold at the take's end keeps the clip running until it is over), logging each photo shot (`REPLAY_REEL photo shot n`); the film host counts the last clip's shots at OpenPhotoSelection (`ReelState::photo_shots`, NIS.GetPhotoNISCount). Tests `the_photo_scenes_freeze_on_their_shots` (data-gated), `a_reel_clip_holds_at_each_freeze_point_and_counts_its_photo_shots`. NOT RETAIL YET: command 5's skater check and its hold, cMsgNISFEEvent to the front end. While a take plays, `NISTake_SendPointEvents` (8267ECC0) hands every point it passes to `NIS_ApplyFreezeCmd` (8267F168) with its FREEZE_CMD and FREEZE_TIME: 1 / 3 hold the NIS clock for FREEZE_TIME / 30 s (float 8232BA4C = 1/30), 2 stops it, 4 (a photo shot) holds it the same way while the NIS runs and posts cMsgNISFEEvent 11 to the front end, 5 (a sequence shot) posts cMsgNISFEEvent 0x2F after a check on the skater. So each of the 8 shots of photo_generic_mid freezes the replay for 1/3 s. `guess_NISMan_SeekPhotoShot` (82829C70) finds the n-th FREEZE_CMD 4 point's key time (the picker's show-shot-n), `NISMan_GetPhotoSequenceCount` (82829AB0) counts the 5s [code]. OPEN: what the front end does with event 11 / 0x2F, the NIS clock object's vt +0xBC / +0xC0 (rate 0, then resume after the time, inferred). Not ported yet: the picker steps the photo NIS's shots; it comes with the photo NIS (`challenge/photoselect` goes into tools/prepare_menu_movies.py's list next to challenge_signup). The anywhere types have no sign-up sphere; retail signs them up from the Challenge Map (b911), which does not list challenges yet (research b1054 has the folder rules), so today only `SKATE_FILM=<id>` or a mod starts them.

**Fixed on the way (2026-11-22).** Every map change crashed with a main-thread stack overflow (`__chkstk` in the map transition's commit, both today's builds; map switches passed on 2026-11-16): the prepared world (115 KB) and the resources it carries were copied through a frame larger than the 1 MB main stack. The loader thread now returns it boxed (`map_transition.rs`). Desktop run DownTown -> University: committed, GAME_VERIFY_OK.

**Challenge Map Sign Up in play (2026-11-22, run map8).** The user's career on DownTown: Challenge Map, Challenges tab (Getting Started, Training), Sign Up on `ftl_univ_02`: University loads, the player arrives at its sign-up spot, the follow the leader starts with its leader `reda_ftl`.

**Verification.** Tests `a_photo_shows_its_shot_lets_the_player_pick_and_then_offers_continue`, `a_photo_rearms_after_a_bail_or_a_failed_objective_and_fails_outside_its_scoring_boundary` (machine), `a_photo_row_runs_on_the_film_host_and_ends_after_its_photo_nis`, `a_film_row_runs_on_the_same_host_without_a_leader_or_a_film_clock` (an anywhere row loads without a start). Not run in game yet.

<a id="in-sequence"></a>

### When a line is "in sequence" (2026-11-24; research b1069, b1070)

**Problem.** The photo shoot `photo_dwtn_05` (a hip to hip transfer) did not count a transfer done in play. Its first volume sits on the takeoff ramp face, on the ground, and a volume counts only while IsInSequence is true.

**Retail [code].** Every frame 82DA37B0 (Score_ScoreModule_Publish) sets IsInSequence from the current score collector's "still going" check (vtable slot 5), called with last frame's value; bail mode or blackboard +0x3941 force it off. On the frame it turns off, the sequence is finished and SequenceCompleted turns on. The checks per collector:
- Air (82DA98C8): on after 5 air frames or ScoringTrick bit 24, then stays on.
- Grind (823281CC) and Handplant (8232812C): always on (a shared return-true stub, 8281DD70). Other (8232821C, bail / other states): always off (8274CA90).
- Offboard (82DAC1F8): a valid trick record.
- Ground (82DAB2A8): starts on a ground part score above 0, ScoringTrick bit 24 (the takeoff animation) or a valid trick record, even with nothing running. A running sequence also holds while:
  - a revert flag (bits 28 / 29) is up;
  - the pump acceleration is above 0.1 (Ground +0x10C, copied from Pumping +0x30 by 82DB6EC0);
  - the deck's up axis has a world y below 0.65 (SkateboardReckoning +0x50, a steep transition or wall);
  - the first 3 frames in the collector pass (8 under a gate);
  - fewer than 3 wheels are down (gated by Ground +0x3B1, Sequence +0x80 and counter +0x3A4).

**Cause.** Ours started a ground sequence only when a trick part began, so the pop on the ramp face (ScoringTrick bit 24) did not start one. The sequence started 5 frames into the air, after the skater had left the first volume.

**Change** (`crates/skate-game/src/scoring_runtime.rs`):
- On the ground, bit 24 starts a sequence. Grind keeps one running.
- A running ground sequence holds on a revert flag, while pumping, and while the deck is steep.
- The thresholds are `SequenceHolds` (retail 0.1 and 0.65 as defaults).
- `Frame` carries the pump acceleration.

**Wheel and update holds (2026-12-03; research b1075).** 82DAB2A8 also holds a running ground sequence on fewer than 3 wheels down and during the Ground collector's first 3 updates (+0x3A0). With fewer than 3 wheels down and a completed trick in the sequence (Sequence +0x80, which `TrickState_CompleteCarrier` 82DA5F98 bumps per completed trick), the wheel hold is dropped and the update hold widens to 8 updates instead. `Score_ScoreModule_Publish` 82DA37B0 finishes the sequence on the first update with no hold.
- `SequenceHolds` wheels 3 / updates 3 / updates_after_trick 8 / manual_exits 7 are 82DAB2A8's own compares (wheel count < 3, +0x3A0 < 3 / < 8, +0x3A4 <= 6; b1070, b1105) kept as mod-overridable defaults. Ours: `Frame.wheels` (PhysOut Collision +0), the update count is `collector_ticks`; the sequence now banks on the first update without a hold (the 3 idle frames were a stand-in).
- The +0x3B1 gate [trace, b1104, 2026-12-23, per-skater SCOREIN hook]: the player's bit 30 is set in free skate (standing, pushing, rolling and grinding alike) and clear from the contest's load through its round; contest AI riders switch it on and off in spans of several seconds. With it set, a completed trick does not drop the wheel hold. Ours: `Runtime::score_gate`, cleared by `contest_host` while a contest runs.
- Races (recomp run b1105_race_gate, 2026-12-24, team race Deadly Ditch) [trace]: the player's word goes from 0x44800002 to 0x04800002 when the race loads (about 21 s after sign-up, before the intro) and stays clear through the race; the race AI collectors stay 0x44000002 (set). Ours: `contest_host.rs` `score_gate` clears it while a contest or race runs.
- Manuals as connectors (2026-12-30) [code, data]: the gate is the actor slot byte +0x74, written by `ChallengeManager.SetManualsAreConnectors(on, skater)` (828443F8) and copied into bit 30 every update (8275F430, lbz +116 / rlwimi). While it is set a manual keeps a line going. Contests: setup_round sets it false for every competitor (@538), run_round's first spot volume sets it true (triggerentercollision @128-132, not in Best_Line) and leaving the last one false (triggerexitcollision @107-111). That is the riders' on and off spans in the b1104 trace. Ours: `score_gate` reads each competitor's `Gates::in_spot_volumes`, the player's and the riders' (`NpcSim::set_manuals_connect`). A round that starts inside a volume counts its entry on the first tick.
- The other kinds take the challenge row's `SetManualAndWalkAsConnector` (8256C918; skipped for street and vert contests; no field = unchanged), and with it off a volume list 0A67561520C85C04 that switches it on inside.
  - Data (db.big, read 2026-12-30): the Bool is on the bank row (`challenge_global_data`, inherited through its family), the volume list on the challenge's local data row (class 46A56ADDF284C381). The Bool is off in 15 own the spots, every photo, 7 films and the activity `otl_indu_02_tag_02`. Of those, `ots_indu_01` to `_05` list 1 volume each, `film_dwtn_03` 4 and `otl_indu_02_tag_02` 10; the others list none, so a manual never connects there. The framework families hold one empty entry, which names no volume.
  - Export: `manuals_connect` (left out when the row has no value) and, when it is off, `connector_volumes` in the shape format of the contests' `spot_volume_shapes`. All 19 listed volumes resolve in their challenge's hull.
  - Ours: `manual_connector.rs`. `sync` takes the running challenge's row from the hosts' run state, so the start sets it and every end (complete, fail, abort, map change, the opt-in switched off) puts it back on. `score_gate` tests the player's hips, as in the contests. Contests and races do not read the row. An export without the fields leaves the flag on.
  - Mods: `manuals_connect` and `connector_volumes` (boxes) in the definition of `sdk.challenges.add`; missing = on.
  - NOT RETAIL YET: retail writes the flag for all 7 skater slots and counts the volumes per skater; ours sets the player only. A TrickForTime race also switches it inside its gates (race_shared run_heat); no race on the disc has that type (RaceType 0 on every row), so ours keeps it off for the whole race.
- The +0x3A4 counter that ends the gated wheel hold at 7 is `manual_exits` in `scoring_runtime.rs`.

**Verification.** Test `takeoff_on_the_ground_starts_a_sequence_and_plain_rolling_does_not` covers:
- plain rolling starts no sequence;
- the takeoff starts one, which holds through the air and banks after the landing;
- the pump, steep-deck and two-wheel holds keep it running, and it banks once they end;
- `ground_holds_follow_82dab2a8` checks the retail thresholds.

All 22 scoring tests and 33 challenge tests pass. Not checked in game yet.

<a id="billboards"></a>

### Career photos on billboards (2026-11-24; research b1068, b1072)

**Retail [code + data].**
- Each district presentation arena (`cPres_*.xsf`, arena processor 0xAB329A6A) can hold a binding section, type 0x00EB0028: a 16-byte header {count, offset} and 32-byte records {placement a, placement b, texture asset id, brand tier row key}.
- TeamBrandPresentation_BindRecords (827C9A30) hands every record to BindAsset (827C9BE8). When the tier row is unlocked, the switch on its kind picks the image; kind 2 (challenge photo) reads the row's `Challenge` reference (RefSpec: class hash, then the row key hash) and loads that challenge's career photo slot.
- cMsgPresTeamBrandRefresh (827CA900), posted after a photo is stored, rebinds them.
- Industrial has 5 photo bindings: TMBillboard_01..05 for tiers 0100..0104. Their challenge references hash to photo_anyw_01 / 11 / 21 / 31 / 41, exactly b1068's table. The districts carry 1,500 (DownTown), 897 (University) and 660 (Industrial) bindings in all; most are logo and team photo tiers.

**Change.**
- Setup: `tools/asset_pipeline/team_brand.py` writes `<Map>.teambrand` beside each district map (install.py, after the trigger volumes; in the maps group's version inputs). `map_volumes.stream_arenas` now takes the stream table and file prefix.
- `career_summary::tier_rows` reads the tier's `Challenge` reference (`TierRow::challenge`).
- `retail_render`: the material table records each retail texture's page, layer and page shape (`texture_layers`, keyed by the map's `0x<id>` texture name). The world build spawns it as `team_brand::MapTextureLayers` with the map's entities.
- `team_brand.rs`: on map load, and once a second for new photo files, an unlocked kind 2 tier's texture gets the career photo of its challenge's slot (`settings/profiles/local/career-photos/<slot>.png`). The photo is resampled to the page, rows flipped as the map writer stores textures, mip chain built, then written into those layers (`layered_upload::replace_layer`, which waits for the page's own upload). A locked tier or a missing photo keeps the ad. Log `SKATE_TEAMBRAND`.
- Test aids: `SKATE_TEAMBRAND_TEST=1` (every photo tier counts as unlocked; a missing photo draws a numbered checker with a white top band), `SKATE_SPAWN_AT=x,y,z[,heading]` (board start for screenshot runs).
- Moddable: bindings, tier rows and slots are data; a mod map's `.teambrand` and a mod's tier rows reach it the same way.

**Not ported yet.** Logo (kind 1), team photo (kind 4), team poster (kind 8) and named image (0x10) tiers. Records a / b are not decoded. Park and DLC archives export bindings the same way but were not checked. The celebration NIS `billboard_N` after the five photo graphs is not run.

**Verification.**
- Python `test_team_brand` (2 tests).
- skate-game `an_unlocked_photo_tier_binds_its_challenges_slot_and_the_rest_keep_the_ad`, `the_photo_fills_the_page_layer_bottom_row_first_with_its_mips`, and the data-gated `photo_bindings_name_textures_the_installed_map_draws`: all 13 bound Industrial textures are in the map; TMBillboard_01 is one quad at (-775, 21, -291).
- Desktop runs (Industrial, test knobs): all five photo billboards written (`SKATE_TEAMBRAND texture 0x2c70170a000700bc shows career photo 32`), and the slot 32 checker shows on the building at the anyw_11 spot. The install's settings were restored and hash-checked.

<a id="one-ups"></a>

### 1-Ups (2026-11-22; research b1055, b877 B1, b879)

**Retail** [data: the `1up` graph, 21 states / 47 handlers; rows from the challenge banks and the 1-Up / turn-based framework rows]. The player and a pro take turns; the pro goes first (ProGoesFirst on every row). A run lasts TimeLimit (20 s; 22 s on 1up_sksc_01) or ends 3 s after a bail; its score is the sum of the runner's clean landed lines (CumulativeScoring; the `1up_sequence_anywhere` objective, trigger byte 1, mode 5, re-armed after each line). The first run of a round that scores sets the round's best; a later run that ends strictly above it takes the lead ("1-upped" shows the moment the total crosses it); a run that does not beat the leader gets a letter and sits out the rest of the round; a zero run before anyone set a score gets no letter. The round ends with fewer than two runners left, and its leader starts the next one. Three letters eliminate a competitor; the standings are fewer letters, then the best single line. **Owned when the player is first; otherwise Abandoned: the graph never sets Killed.** The pro rides its challenge lines (`ch_<id>`); after every run (the pro's own too) and 5 s before the player's time runs out, its level follows the run's score through the row's thresholds (Easy / Hard / Extreme reachable; score multipliers 0.95 / 1.05 / 1.15), starting at Hard. The career needs 1up_sksc_01 (in `skate_school_all`), 1up_dwtn_01, 1up_dwtn_05 and 1up_univ_01 (`pros_all`).

**Change.**
- `challenges.py` `one_up()`: the `one_ups` section (14 rows on the disc, 4 with a pro): the local params over the framework rows, the per-round start and wait locators resolved in the row's hull (`_<id>`), the pro, TimeLimit, CumulativeScoring, ProGoesFirst, AllowPlayerBail, the four thresholds and five multipliers, the intro events and the central texts.
- `one_up_run.rs` (skate-core): the graph as a state machine (turn order, letters, leader, round and challenge end, standings, RefreshAIDifficulty, the result) with the graph's timers as overridable defaults; the host answers the presentation with events. Speech cues are emitted with their event ids.
- `one_up_host.rs`: the run's turns (the runner to the round's start spot, everyone else to the wait spot), the pro on the contest rider code, the player's and the pro's clean lines that began during the run, the player's bail, the HUD (timer, DPO, leaderboard), the banners with the row's text ids, the results and Continue / Retry in the end dialog, the career result. Starts from the sign-up sphere, the Challenge Map, the career, or `SKATE_ONEUP=<id>`.
- Fixed on the way: a finished contest never reached the career (contest_host sent no ChallengeResult), so street and vert contests could not pay or progress it.
- Intro NIS (2026-11-23): Command::Intro starts the row's IntroPresentationEvents (the pro's `NN_ProChallenge_<Pro>` NIS, exported as `intro`) as a presentation group and nis_overview waits for its finish; a row without events, or a scene the NIS player does not have, goes on at once. Films do the same for their intro (`StartPresentation`). Shared helper `challenge_objectives::start_presentation`.
- ThrowDown letters (2026-11-23, research b1058): HUD2.ShowSkateMessage sets the ThrowDownMessageHUD component (template 44, `hud2/hudthrowmes`, central data `throwdownmessage`); its update 826692F8 sends a 1-Up letter as SetState(letters + 5) on the movie and plays `1up_1` / `1up_u` / `1up_p` with `_user` for the local runner, `_challenger` otherwise (S.K.A.T.E: SetState(letters)). `hud_challenge::Component::ThrowDown` / `ThrowDownHud`; the movie is in prepare_hud's list (Refresh Game Files adds it). Tests `one_up_letters_send_their_state_and_retail_sound` (the six sound ids), `the_throwdown_movie_takes_one_up_letters` (installed movie). Desktop runs oneup4..7 (2026-11-23, `1up_dwtn_05`, no input): the intro NIS `04_ProChallenge_ChrisCole` plays its 14.67 s and the run waits for it; the player takes letters 1, 2, 3; the movie draws (`HUD_CHALLENGE ThrowDown draws 0 -> 2`) and the red letter slides in at the bottom center 1.35 s after it (shot oneup7); at 1.9 s it is gone again in game. That is the movie's own timing [data, hudthrowmes]: SetState 6..8 runs `mHolder.gotoAndPlay("1up")` (holder frames 131..261, 16 ms a frame) and `mHolder.m1up.gotoAndPlay("1" / "2" / "3")`; holder frame 159 calls `screen.PlayNextLetter`; from frame 250 the holder (depth 48) shrinks from 0.90 to 0.30, moves toward the leaderboard (to 258, 121) and fades from 255 to 2 by frame 260. So the letter starts leaving 1.89 s after the state and is gone at 2.06 s; the movie test that still drew it after 2 s sampled before the fade ended.
- Camera on the runner (2026-11-23, b1055 setup_run FadeOutDelay): Online.SwitchCamera(runner) sits in the handler that places the runner, so each `Place` sets `camera::CameraWatch` to the pro's living world id on its turn and clears it on the player's; the gameplay view then shows the pro's own simulated camera (`NpcSim::camera_frame`, each simulated skater steps its own CameraRuntime); the run's end (cleanup_challenge) switches back. A pro on the replay tier (not simulated) leaves the player's camera. The watched competitor is resolved to its id every frame (`ai.place` spawns the pro in the same handler). Desktop runs oneup9 / oneup10 (2026-11-23): `camera follows Skater 1` for Chris Cole's turn, back to the player on hers; the shot shows the pro mid-trick. His camera first framed him closer than the player's: a simulated skater's CameraRuntime kept the default aspect (0x3FE38E39 = 16:9) and the default Low angle with no shot tunings, while the window was 1280x800 (1.6). Now `npc_sim::simulate` gives every simulated skater's camera the viewer's angle and tunings (`camera::angle::apply`, shared with the player's `sync_runtime`) and the player camera's aspect before its step.
- Leaderboard layout (2026-11-23): LeaderboardHUDInit(Name, ThrowDown, ...) now sets the movie's `eLeaderBoardHUD_1up` (1, b882) instead of RankNameScore, each competitor's letters as its int [inferred: the C++ map from menu type ThrowDown to the 1up layout is not read]. Desktop run oneup11 (2026-11-23): each row shows the movie's 1UP letters with the earned ones lit (the player's "1" after her first letter) and a color square in place of the rank.
- The waiting pro (2026-11-24, research b1061): setup_run moves every competitor with `RepositionAI(id, spot, slot, false, 0.0)`, so SpawnOffboard (argument 7) is false and retail places the pro on his board, at once (fade 0.0). PinAI on an AI sets actor +0x770 bit 26; of its ten readers none steps a skater off. `AIController_Update` 824701F8 sets the off-board toggle mode from the placed node's flag bit 3 during the placement hold, pinned or not (ours always asks for on board there), but no 1-Up wait spot's nearest line node has that bit (the spots sit 2 to 24 m from the lines). Research b1066 (2026-11-24) closed the other leads [code]: with fade 0.0 the teleport places at once and both teleport paths place with on_board = !SpawnOffboard; the pin is cleared each update only for ambient AI (kind 0), so the pro stays pinned and the lost test (the NavMesh walk-back) never fires; the AI off-board inputs come only from AIOffBoard_Toggle, whose mode the path tick writes only unpinned; the 1up graph calls nothing else on the waiting pro; pinned at rest only sets a brake-to-rest flag (82DB4048, processed +2476 bit 24), whose use by the action graph is open. Ours (2026-11-24): SPEC, the user's account of retail, not ported code: the waiting pro presses the off-board toggle once after `ChallengeTuning::wait_step_off_seconds` (default 1.0 s, a mod's `challenges` tuning `wait_step_off_seconds`, 0..30) at rest on his board (`PopulationState::wait_step_off`, set by the turn's placement, cleared when he is released or the riders go; `npc_sim` pinned branch, log `steps off while it waits (spec)`); released, the path tick's toggle mode 2 puts him back on, as retail's code does. To settle it: a recomp trace of the AI off-board input slots (830BEACC / 830C0350) and the pro's physical state during a 1-Up wait.
- Turn fades (2026-12-10) [code]: the graph's Effects.StartEffect(FadeOut / FadeIn, seconds) is LuaBind_StartEffect 82D5B7B8 -> Fade_Start 82D5BEB0 on the Lua controller's fade object (mode = the rounded first argument); ResetEffect 82D5B860 -> Fade_Cancel. The 1-Up host runs its own fade object (`presentation_fade::Fade`, 60 Hz) and answers FadeOutDone / FadeInDone on its finish messages, so the turn swap waits the fade's time (0.5 s out, the teleport, 0.5 s in) instead of jumping at once. [inferred: FadeIn / FadeOut = modes 1 / 2 from the names (the Lua constants are not read); whether the controller's fade object is the presentation's]. The picture does not change yet: who draws the fade alpha is open (b904).
- Highlight reel (2026-12-10) [code + data]: each landed line of the player that beats HighlightBestSequenceScore (0 at setup_challenge and every setup_round) replaces the player's highlight: AddHighlightUsingDefinition(group, C.HighlightDefinition, false, end = the last frame written, start = 300 frames back). On a win, highlight_reel adds the last 180 frames when there is none, then plays the reel (`ftl_host::ReelState`, as Hall of Meat); restartchallenge removes every highlight. The export now carries the row's HighlightDefinition (own row, then the framework rows, then the bank row; every disc 1-Up: scene highlight_generic_left, from the framework). The dev install got the 14 rows' `highlight` merged (backup `challenges.json.one_ups-backup`); other installs get it at their next Refresh Game Files.
- Pro speech (2026-12-10, research b1086) [code + data]: PlaySkaterSpeech(NPCSpeechID, event, param) (82843C58) maps the skater index to its character (82D54658: the characters_marquee record's eSk8Characters at +0xC, exported as the profile's `voice`) and posts cMsgPlayMissionSpeech {character, event, param} (8248B0D8; handler 8248B178 -> Speech_Play). The script event becomes its main-cast event through the 8224F1B8 table (`menu-tables.json` `cast_lines`, read into `SpeechLines::cast` and looked up by `Presenter::cast_line`; until 2026-12-25 a committed copy) and plays on the pro's main-cast voice through the presentation cast queue. param is a one-hot mask `1 << (param - 1)` in the word its event requests (268: w[11]; 271 / 274 / 275: w[12]; 280: w[13]; `main_cast::set_param`, checked in the recomp of 824AC050). Open: the object at the owner's +0xC is identified by its vtable slot and behavior, its store is not read; the gate 82487ED0 (states 3 / 7) is not ported.
- The turn fades post their amount like the presentation's (2026-12-30, `Presenter::set_graph_fade`), so the grade and the
  audio follow them. Test `a_turn_fade_answers_after_its_time`.
- NOT RETAIL YET (logged): the score bias multiplies the pro's lines (retail multiplies each part's points in 82DAC620, b1227, the same total up to rounding); the preferred line skill (only 1up_sksc_01 has lines of several skills).

**Verification.** skate-core `one_up_run` tests (turn order and the first score, a 1-up and a letter, elimination and Owned, a loss with no reel and Abandoned, no letter before a score, the difficulty rule, the time limit and the bail); skate-game `a_row_becomes_its_params_and_rows_without_a_pro_are_not_run`, `the_career_one_ups_load_from_the_export` (data-gated). Desktop run `1up_dwtn_05` (oneup1, 2026-11-22): Chris Cole rides first from round 1's start (one line, 100 x 1.05, then a bail ends his run 3 s later), the score is set, his level drops to Easy, the player is placed at the start and he at the wait spot, the "is leading" banner, the player's turn with the 20 s timer. Full run (oneup3, no player input): three rounds, Chris Cole sets 76, 2,840 and 1,265; the player takes a letter each round and is eliminated; "wins", results [(pro, 1st, 0 letters), (player, 2nd, 3 letters)], the end dialog with won=false. A player line that began before the run is not counted (mode 5 arms at a sequence begin). Fixed on the way: `--verify` runs gave up at 45 s whatever SKATE_VERIFY_AT asked for; the limit now follows the capture time.

<a id="objective-calls-2026-11-22"></a>

### Objective calls for films, photos and lessons (2026-11-22; research b894, b840)

**Problem.** A row whose objectives call an unported function does not start. On the disc export, 42 rows called 26 unported functions: 17 photos, 14 films, 9 Hall of Meat rows and the lessons `tut_sksc_02` (GetSpeed) and `tut_sksc_07` (GetRawRightStickXValue, print).

**Change** (`api.rs`, `objectives.rs`, `challenge_objectives.rs`), each as b894 decodes it:
- ObjectiveAir.GetCurrentDegreesOfSpin (82C662E0): the live half turns of this air x 180. GetDegreesOfSpin (82C66278): the last clean air's spin while the objective is active (obj+0x470, written at AirCompleted, 82C74738).
- Stance.IsFakie (82C63CB0): riding fakie now. Input.IsLeft / RightBumperHeld (82C63550 / 82C63628), IsLeft / RightStickHeld (82C639E0 / 82C63B48: the stick's deflection against the argument), GetRawRightStickXValue (82C63700).
- ObjectivePoints.GetSequencePoints (82C64FE0): the last clean line's score while active, 0 from the next line's begin. GetFinishedSequenceScore (82C65060): the line that ended clean this frame. AwardSequencePointsImmediately (82C653D0): after the evaluation the calling objective gains the running line's score once.
- ObjectiveHOM.GetNumDMOsHit was answered already but missing from the ported list; Lua `print` is a no-op.
- [inferred] ObjectiveLocomotion.GetSpeed: the center of mass speed (m/s); Manual.ManualDistance: ours integrates that speed while the manual is held (retail reads sk.P+0x3C, whose writer is not read, b894 open 1).
- ObjectiveInfo.NumUniqueTrickDone (2026-11-23, research b953, b1056): see "Unique tricks" below.
- AnywherePhoto.HasUserPlacedPhotographer / GetDistanceToPhotographer (2026-11-23, research b1057): see "Anywhere photographer" below.
- Hall of Meat calls (2026-11-23, research b1059): ObjectiveHOM.GetBoneState (82C68560: the bone's damage level, -1 none, 0..5; ours the last closed bail's `levels` [inferred: retail reads the record live]; an index outside the 25 bones reads -1), DidPushOffThisFrame / GetPushOffScore (82C68F60 / 82C68FF0: pose output +605 / +588; our port never clears +605, so a push-off is reported when it is set and the score changed since the last evaluation [inferred]). The exporter now resolves ObjectiveHOM.EBoneIndex (25), EDamageLevel (6), EWipeoutBodyTweakIndex (4) and Pedestrian.ePedestrianState (2) (`objective_lua.py` ENUMS); before, those rows' bone and body tweak checks errored. Install patched in place (backup `challenges.json.enums-backup`). 20 of the 23 Hall of Meat rows now call only ported functions (checked by unit tests only, per the Hall of Meat rule).
- WorldScripting.CreateGuid / GetSharedVars and Pedestrian.GetState (hom_dwtn_09_sp, hom_indu_02; research b1205, checked the two guid strings in the export and our code claims): CreateGuid (82C64F98) parses its signed decimal string into a uint64 (the instance guids 0x2C7017060022199B / 0x2C7017060025041C); GetSharedVars (82D03FF0 / 82D03240) gives nil for an unknown guid, else a fresh copy of the instance's shared vars table (retail serializes the world script's table into the caller's state, so the objective never writes back; an instance no command ran on gives an empty table); GetState (828A9B18) gives 1 (Pedestrian.ePedestrianState KnockDown) for a world script spawned ped that is down, else 0 (Idle). Ours: `api::WorldSnapshot` (per guid the vars copied from the runner's handler param 3 table, `world_scripts::shared_vars`; per spawn handle the ped state), taken once a frame by `world_script_runtime` (`WorldScriptSnapshot`) and fed to the Hall of Meat objectives (`hom_host`); the objective language gained a handle value and keyed tables (`predicate::Value::{Handle, Record}`). The three match by full name (`api::PORTED_FULL`; DMOs.CreateGuid is another native). Tests `hom_peds_count_knocked_down_world_script_peds_from_the_shared_vars_copy`, `shared_vars_copy_handles_lists_and_fields`. [inferred: GetState's two brain bits = our knock-down running (down or getting up); param 3 = the SharedVarsTable global, b1205 did not read the handler dispatch call site; the snapshot is one frame behind the scripts.] Hall of Meat is checked by unit tests and the user's own play only. Gesture.IsGesturing (hom_indu_03, 2026-11-24): retail reads skater record +0xBC != 37 (37 = no gesture; its writer is not found); ours answers whether a gesture plays (the gesture publication to MotionGraph +0xCE4, 8258FB30, `SkaterFacts::gesturing`) [inferred: the same gesture state], so the row starts. Its condition is a gesture while wiping out; whether ours lets a gesture play during a bail is for the user's play (Hall of Meat is never run by scripts). Test `is_gesturing_reads_the_skaters_gesture`.

**Verification.** Test `the_spin_stance_input_and_line_score_calls_read_the_live_facts_and_records`; skate-core challenge tests 116 passed. 2026-11-23: `the_bone_push_off_and_photographer_calls_read_their_facts`, Python `test_hall_of_meat_enums_resolve`; skate-core challenge tests 126 passed.

<a id="anywhere-photographer"></a>

#### Anywhere photographer (2026-11-23; research b1057)

**Retail.** The 10 anywhere photos (ChallengeType 0x25) first ask the player to place the photographer (objective 1: AnywherePhoto.HasUserPlacedPhotographer), then judge the trick against the distance to that spot (objective 2 of 9 rows: both bumpers held and 0.5 m <= GetDistanceToPhotographer <= 100 m; photo_anyw_11: a `multi_trick` line while the hint's TooCloseToCamera, under 1.0 m, is false). In single player the photographer is not a character: a manager on the presentation manager (+0x204) holds active, placed, position and direction. The start of an anywhere photo arms it unplaced (825680D8), its end clears it (825681F8). The LB phone's photographer option (826682B0, input 0x40, shown only while armed) places it at the player's root translation with the transform's row 2 as direction, adds the `anywhere_photo` indicator (a `photographer` ribbon icon 1 m above) and closes the phone; it can be placed again any time. HasUserPlacedPhotographer (82568040) reads placed; GetDistanceToPhotographer (82568300) is -1.0 unless armed and placed, else the 3D distance from the player's root, 0 without a player.

**Change.**
- skate-core `challenges/photographer.rs`: `Photographer` (start for type 0x25 only, end, place, distance); `api.rs` answers both calls from `SkaterFacts::photographer_placed` / `photographer_distance`.
- skate-game `ftl_host`: `AnywherePhotographer` (armed while an anywhere photo runs, cleared when it ends; `place_requested` served at the player's root, log `SKATE_FTL <id> photographer placed`), the feed's `photographer` distance; `visual_indicators::ChallengeIndicators` draws the `anywhere_photo` row (a readable row name now also finds a row the export keeps under its hash).
- Mods: `sdk.challenges.place_photographer()` (command `challenge_place_photographer`; refused when no anywhere photo runs). Test knob `SKATE_PHOTOGRAPHER=place` places it at the run's start.
- The phone places it with LB held + B [data + code]: the phone list movie `hudphonelist` gives row 2 the `B_hud` button (`mButton2`), and its text is ID_PHONELIST_PLACE_PHOTOGRAPHER when GetPhoneListCanShowPhotographerOption holds, ID_PHONELIST_EDIT_PARK in a skate park, else ID_PHONELIST_OBJECTDROPPER. 826682B0's option 0x40 branch runs exactly those three (place the photographer, the park edit popups, the object dropper message), so 0x40 is that row. Ours: `ControllerInput::phone_b_pressed` (LB record 8 held, B record 13 pressed), taken once per pad batch by the phone (`session_marker::update`) while the photographer is armed; `ftl_host` serves the request.
- After placing, the phone closes (82668998: the movie goes to state 0 and the phone to its minimized state 2) and reopens only on the next LB press; option 0x8 in the open state is the LB release, 0x4 in state 2 the next press [inferred from the branch structure]. Ours: `SessionMarker::phone_closed` hides the phone until LB is released; pressing B again on the reopened phone re-places it, as retail allows.
- The phone's row 2 has two faces in our overlay (`tools/extract_session_marker.py`, mesh roles `dropper` / `photographer`): Place Photographer (ID_PHONELIST_PLACE_PHOTOGRAPHER, full opacity) while the photographer is armed (GetPhoneListCanShowPhotographerOption 82661128 in single player), else the dimmed Object Dropper. Overlays from before this change have no photographer face and keep showing the dropper row. Test knob `SKATE_PHONE_TEST=open` holds the phone open for screenshot runs.
- The session marker keeps working while the closed phone has LB still held [code + data]: PlayerUI_UpdateSessionMarker 82898FC8 places on input query 0x2A and returns on 0x2B and reads no phone state; its only caller, PlayerUI_TransformPacket 82898920 (an input transformer vtable slot, 82315928 / 8231598C), gates it only on the marker object (+0x14) and its byte argument. `input.cfg` defines `SessionMarkerSet = LBumper.held && DPadD.pressed` and `SessionMarkerUse = LBumper.held && DPadU.held`, so LB held + D-pad Down still places and LB held + D-pad Up still returns with the phone closed. Ours does the same (`session_marker::update` uses the pad, not `phone_closed`). Traced: the action registration 82697740 gives id 42 the name at 821E6728 "SessionMarkerSet" and id 43 the name at 821E673C "SessionMarkerUse", the ids 82898FC8 queries. Its caller's flags come from 826D7A88, which calls the input proxy's slot +0xC (PlayerUI at SimController +0x10, set up in 826D7070) with (not paused by 830CFE24 flag 1 and +0x1B, `ui`); `ui` = the front-end state manager's slot +0x10 holds and its screen stack is empty, game state 830670CC == 5, no fade showing (830CFE14 +0x130), and in party play no player in state 1. The phone is a HUD component, not on that screen stack, so none of these read it.
- The photo shot's camera at the placed spot (82568410 / 82568418 hand out position and direction): read by the highlight clip player 82BCE0D8 through the locator interface (b1057 section 5, b1064), which plays `photo_anywhere_located` at the photographer's position and direction; ported in `ftl_host` (PHOTOGRAPHER_SCENE, test `a_placed_photographer_plays_the_clip_as_photo_anywhere_located_from_its_spot`).

**Verification.** skate-core `only_an_anywhere_photo_arms_it_and_placing_measures_from_the_spot` (challenge tests 125 passed); skate-game `rows_resolve_by_name_or_hash_either_way` (host, modding and indicator tests 129 + 13 passed). Desktop run photo1 (2026-11-23, DownTown, `SKATE_FILM=photo_anyw_11 SKATE_PHOTOGRAPHER=place`): the row starts (it could not before), the photographer is armed and placed at the start spot, objective 1 completes at once, the blue camera-on-a-tripod ribbon icon hangs over the spot and the objective HUD shows "Place the camera" done, "Do any trick" next.

<a id="unique-tricks"></a>

#### Unique tricks (2026-11-23; research b953, b1056)

**Retail.** Three films count different tricks of one kind: film_dwtn_03 unique flip tricks, film_indu_03 and film_univ_01 unique grinds (their conditions compare ObjectiveInfo.NumUniqueTrickDone with a target). The challenge's local data names the trick group (`TrackUniqueTrickGroup`, a `challenge_trick_group` reference); MakeObjectivesFromGroup (82C60CC0) gives every group of the run that group's key (+0x78). On a clean line (82C6DB50, before the evaluation pass) the group's candidate becomes the line's first trick of that group not counted yet, while fewer than 32 are counted. NumUniqueTrickDone (82C69DE8) is the counted tricks plus the candidate. The candidate is counted for good only when an objective completes: the objectives_shared and photo_skate2 graphs call Objectives.AddLastUniqueTrickToList (82C61900) in their objectivecomplete handler while IsTrackingUniqueTrick, then refresh the trick list HUD. ResetAllObjectives empties the counted list and keeps the candidate.

**Change.**
- `challenges.py`: film and photo rows carry `track_unique_trick_group` (16 hex digits; the 3 films on the disc).
- skate-core `objectives.rs`: `Group::unique` (`UniqueTricks`: members, counted, candidate, this line's tricks), the pick on a clean SequenceComplete, the ResetAll rule, `Context::unique_tricks`; `api.rs` answers NumUniqueTrickDone; `film_run.rs` `Params::track_unique` and `Command::AddLastUniqueTrick` in the accepted objectivecomplete.
- skate-game: `challenge_objectives::trick_groups` (the install's trick groups, read once and shared); `ftl_host::load_groups` takes them and sets each group's tracked members; the host runs AddLastUniqueTrick on the completing group (log `SKATE_FTL <id> unique tricks <n>`).
- Fixed on the way: film, photo and Hall of Meat runs got an empty trick group table, so DidSpecificTrickGroup / BeganTrickGroup / GetNumTricksDoneInTrickGroup never matched in them (film_dwtn_03's flip trick checks among them). They now get the install's groups, as the tutorials did.
- The trick list HUD (ABDHUD, HUD2.ABDHUDRefreshFilmTrickList 82852730) was ported later: `ftl_host.rs` AddLastUniqueTrick refreshes `hud.abd` with the group's labels, `hud_challenge.rs` draws them on `hudabd` (checked in code 2026-12-17; not seen in game).

**Verification.** skate-core `unique_tricks_pick_count_commit_and_reset`, `a_tracking_film_commits_the_unique_trick_on_each_accepted_completion` (challenge tests 124 passed); skate-game `the_tracked_unique_trick_group_reaches_every_group` (host tests 31 passed). Export probe on the disc: the three films with fliptricks (48f54d06b96f9a9c) / grinds (0ae5c05d32117e6c). The install's challenges.json got the field (backup `challenges.json.unique-backup`). Not run in game yet.

<a id="highlight-reel"></a>

### Highlight reel (2026-11-20; research b1050, b933)

**Retail.**
- No filmer camera [code b1050 §0]: the films' graph never switches the camera; the player keeps the follow camera. The only camera input a row has is eChallengeCameraOverride (field 4AF3B2B0313D4F2B, `default` 2, `races` 0), which 82530318 maps into the camera system (+0x3C4); what it changes is open.
- Highlights [code]: an objective that completes with a `HighlightDefinition` adds one (AddHighlightUsingDefinition 82BCCEB0 -> 82BCDAA8): replay frames from the sequence's first frame minus `pre` seconds to the completion plus `post` seconds (x 60.0, 821FF080), on the tier's scene (the definition's halves +0x10 owned, +0x50 killed: scene name, located byte, world position, direction). The replay tracker protects 4 ranges; a full list drops the oldest when the call asks for it.
- The reel [code, b933 for the graph side]: KilledIt's replay wait pauses the simulation and enters HighlightReel, which drops the other tier's highlights (single player; the dummy highlight from the first objective's definition when none is left is SimulPlay only, highlight_reel.stateenter@26-72 / @99-144, corrected 2026-11-21), plays the "begin replay" speech and PlayHighlightReel (82BCDDE8): each highlight plays as an NIS replay scene over its frames (82BCE0D8, NIS manager vt+0x14), each cMsgNISComplete starts the next (82BCDFC0), after the last cMsgHighlightReelComplete; an empty list completes at once. Then EndOptions.
- Data [data]: films use `Replay_Film_Generic_Low|Med|High` (located), `highlight_film`, `highlight_film_killed`, `highlight_generic_front`; anywhere films `film_generic` / `highlight_generic`; pre 3.0 s on most rows. Every scene is in the exported scene table.

**Change.**
- `skate_core::challenges::highlights` (`Highlights`, `HighlightDefinition`, `Rules` with the retail 4 slots and 60 frames a second as mod-replaceable defaults): `add` (window math, overrides above 0, drop oldest), `clear`, `reel` (keep the tier). The tier (OwnedHighlightIDs / KilledItHighlightIDs, by the completed objective's group) is kept apart from the scene half (Lua arg 3) since 2026-11-21.
- `film_run.rs`: ObjectiveComplete emits `AddHighlight { killed }`, the HighlightReel enter `PrepareReel { killed }` before PlayHighlightReel.
- `challenges.py` `highlight_definition`: each objective row exports `highlight` {pre, post, owned, killed: {scene, located, position, direction}} (needs Refresh Game Files).
- `ftl_host.rs` (films and follow the leader): ObjectiveComplete now reaches the machine (before, the host only logged it, so the per-objective speech never played either); the replay time each sequence began; the highlights in replay frames; the reel plays each clip on the instant replay (`Replay::play_reel_clip`: the window's start to its end, no input, no replay screen), the next when one ends, then HighlightReelComplete.

**Camera and skip (2026-11-20).** Each clip shows its NIS scene's ICE camera take (`ftl_host` loads every scene's takes from `scene_000.bin` / `ice_000.bin` on the first reel; `replay::ReelShot`), fitted to the clip's window as retail fits a take to its clip, and placed around the replayed skater by the take's SPACE (828F36B0): 2 at the skater's position, 0 in the skater's frame, 3 in the highlight's located place (the definition's world position and direction), any other in scene space [code b1027 / doc 31 "Trick Guide track point"; the avatar index is not resolved: the replayed skater is taken for every avatar, inferred]. The disc's reel scenes [data]: `film_generic` one 3 s take in SPACE 2, `highlight_generic` three takes (SPACE 2, 0, 0) with no cut list, so the reel uses them clip by clip in turn [inferred], `Replay_Film_Generic_*` SPACE 3. A scene without a take keeps the recorded game camera. A skips (the NIS skip, 825EFF98: A on the first press), and a skipped scene ends the whole reel: 82BCDFC0 posts cMsgHighlightReelComplete at once when cMsgNISComplete says skipped, else starts the next highlight [code]. Tests `a_reel_shot_places_its_take_around_the_replayed_skater`, skate-data `the_replay_scenes_carry_their_camera_takes` (data-gated).

#### Trailing highlight camera

2026-12-30, read in the recomp code (828F36B0; constants 0.1 and 0.9 read from the image). A take with PLAYER_SPACE_BUNGEE in SPACE 0
does not sit on the skater: the camera keeps one anchor (position and forward), starts it on the skater, and each call moves it
by `0.1 + 0.9 x take progress` of the gap. The eye calls first and the look second, so each frame moves it twice. Early in the
clip the camera trails, at the end it is locked on. On the disc this is `highlight_generic` takes 1 and 2. The flag is also set
on SPACE 2 takes, where it does nothing. For every AVATAR but 0, SPACE 0 uses the skater's heading only, level (82672EF8).

Ours (`replay::ReelShot::trail`) runs the calls again from the clip's start at 30 per second on the recorded skater and blends between
two frames, so it looks the same at any frame rate and after a seek. Tests `a_bungee_take_trails_the_skater_and_catches_up_by_its_end`,
`the_replay_scenes_carry_their_camera_takes` (data-gated).

PLAYER_SPACE_LAG, on the same two takes, does nothing: the offset it filters comes from 82674F60, a fixed zero vector. NOT RETAIL
YET: which of a scene's takes retail plays is not read; ours takes them in turn.

**On screen (2026-11-20, research b1052 + this pass).** Retail opens no HUD movie, banner, letterbox, loading screen or skip prompt for the reel [code]; the KilledIt replay wait already hid the banners and paused the simulation. Each clip is entered through visual transition kind 6 (8285EC08; eTransitionType REPLAYNISLOADSCREEN), which 82795410 / 82795720 make a BloomToWhite effect: 82795A70 writes its progress X into field +0x18 of both screen fade blocks (E+0x7D90 override, E+0x7DB0 base, picked by 827E0E10) and into AudioSystem +0x4B8 [code]. Order [code, 8281EF88]: X rises 0 to 1 over 1.0 s (8231A844) on the view before the clip; the NIS load waits for the full white (state 5), streams the area (state 6), then starts playback and the reverse transition together (state 7: 82795498 with direction 2, X back to 0 over 1.0 s; 828208F0 posts cMsgNISTransitionOutComplete). Image [code + data, b100 / b679]: X above 0.001 turns the visualFX pass on (827F4D28) and raises `f_bloomColor.w` by 2X (827F5450 / 827F3D20 -> 827EF1F0, constant 2.0 at 82060C50); visualfxPS then does `col += w (luma (0.3, 0.5, 0.2) x bloomColor.rgb - col)` before the color matrices, with bloomColor.rgb = the `post_fx/bloom` record color (0, 0.5, 1) + 1. The saturate after the grade turns bright areas white and leaves the darks a cool tint. Sound [code + data]: SFXObj_Bloom (slot 0 object 9, key 0x40000090; update 824ED840) takes the larger of the presentation bloom and X: input 0 = level x 32767, and the moments class `fade_to_white` (bank `fade_to_white.abk`) is held while it is at least 1, posted with 824AF280's record (level x 100). The screen fade input of SFXObj_Bloom is B+0x30C0 / +0x30C4 = the presentation fade (cMsgFadeAmount, b904; the packet decode 827AB790 runs on B+0x10), counted only while the audio mode (AudioSystem +0x1D4, set by the ICE scene start 8282A8F8 / ICELITE 8282BE58 through vt+0x50 82482C50) is 0, so not during a scene. Ours: `replay::ReelPhase` (In / Out; `play_reel_clip` leaves the game on screen and audible while the white rises, as the replay presentation is pushed only at load state 7 (8281EF88 -> G+0x70 vt+0x14), and enters the replay at the peak), `Replay::reel_bloom`, `ColourGrade` row 9 + `retail_tone.wgsl`, `game_audio::native::Bloom`, setup exports `fade_to_white.abk`. Tests `a_reel_clip_blooms_to_white_starts_at_the_peak_plays_under_the_clear_and_a_skips_it`, `the_reel_transition_lifts_the_bloom_weight`, `the_bloom_object_holds_fade_to_white_while_the_transition_runs`, `stock_colour_matrix_records_load` (the bloom color).

**Skip (2026-11-20).** A counts only once the NIS load is back to state 0 (82820068 `guess_NISPlayer_CheckClipDone`: `+0xBC == 0`; state 8 returns to 0 one update after playback starts), so A is ignored while the white rises; the reel scenes' kinds (0x17020100 film / Replay_Film, 0x00020100 Replay_Generic) are not 0x0C / 0x0F / 0x12, so the 2.0 s minimum does not apply. A skip ends the reel while the reverse transition keeps running on its own clock (the transition object E+0x7A58 is not the NIS's): `tick_reel_transition`. Test `a_reel_clip_blooms_to_white_starts_at_the_peak_plays_under_the_clear_and_a_skips_it`.

**Paused simulation (2026-11-20, research b1053).** Retail's PauseSimulation (LuaBind 828409C8, the KilledIt replay wait) pushes pause mode 5 on ThePauseMan (830CFE24, created by 8263FAB8; not an input map parser) [code]. The manager answers "paused" for a bit when its requests word (+0x104, all bits set at creation) and the top mode's mask (+0x100 = 821D98D8[mode]) both have it (82562148); mode 5's mask 0xFFFFFFE1 has bit 0, so GameSession_StepSimulation (8285C928) steps no world while it holds, and bits 1..4 (online score / sim, replay editor) run on. The audio manager is not a pause manager client, so the game keeps sounding on the frozen state. Ours: `skate_core::pause_man::PauseMan` (the mode stack, retail's mask table and query) as the resource `pause_man::ThePauseMan`; the film host pushes / pops mode 5 on PauseSimulation, each reel clip's replay NIS enter pushes 12 then 8 and its completion pops them (8285EC08 / 8285F720), the NIS player pushes 12 while a scene plays, and a run that ends pops its modes (OURS). While the world bit is paused the skater's simulation sets and the living world stop (`live`, `world_live`); `observe` keeps publishing the frozen state to the audio host each fixed step, and the replay records nothing new (no new pose). Tests `a_paused_simulation_stops_the_skater_and_the_world`, skate-core `the_top_mode_decides_and_a_pop_removes_every_entry`. **Mods (ours).** `sdk.world.pause_simulation(on)` (capability `world_pause`) holds a pause of the world step per mod, kept apart from retail's modes so it never pops a film's mode 5 and released when the mod stops (`ThePauseMan::mods`; test `a_mod_pause_holds_by_owner_and_does_not_touch_the_retail_modes`). The `challenges` world tuning domain sets the reel: `reel_enabled` (false completes it at once), `reel_slots` (1..16, retail 4) and `reel_transition_seconds` (0..5 each way, retail 1.0; 0 = no transition) (`ftl_host::ChallengeTuning`; test `challenge_tuning_and_a_mod_pause_follow_the_owner`).

What the world step covers (82859E70) [code]: game input, the physics world (islands, solvers, contacts, the player stages), the DMO props, every skater's manager phases, the living world update and managers, the AI spawner and the world script objects; presentation, camera, HUD, NIS, front end and audio run outside it. Ours freezes the same set: the skater's input / controls / physics sets (props step inside physics), the living world and the mods' fixed step (`on_fixed_update`, sdk/ENGINE_API.md). cMsgNISMgrICEMode (handler 8285FAD8: on pushes 12 then 8, off pops both) has no sender in the shipped game: no code builds it outside its own poster / Lua constructor, and no script or data file on the disc names it; a script hook only.

**Own the spot and Hall of Meat (2026-11-21).** Retail [data: the state graphs `own_the_spot` (b838) and `hom_challenge` (disassembled this pass); code 82BCCEB0 for the arguments]: own the spot adds one highlight when the line completes, `AddHighlightUsingDefinition(group, the first owned objective's HighlightDefinition, true, last frame written, SequenceBeginTime, false, -1, 2.0, 0.25)`, and plays the group after the treatment wait; its restart removes them. Lua arg 3 true picks the definition's +0x50 scene half (82BCCEB0: `def + 0x50` when true, else `+0x10`), arg 4 is the end frame, arg 5 the start, args 8 / 9 override pre / post when above 0. Hall of Meat (single player): the wipeout keeps the bail's first frame (HighlightStart); a bail that beats the best score while the run is not complete replaces the highlight, and so does completing the objectives (C.HighlightDefinition, false, last frame written, HighlightStart); the highlight state adds one over the last 180 frames when none exists, then plays the group. Ours: `ftl_host::ReelState` is shared (`track_sequence`, `add` in replay seconds, `play`, `play_prepared` for the films' PrepareReel, `step`, `stop`); `ots.rs` emits `AddHighlight` (completion) and `RemoveAllHighlights` (restart); `challenges.rs` and `hom_host.rs` host the commands, step the reel each frame and stop it when the run ends; the export adds the challenge's `highlight` to Hall of Meat rows (`challenges.py` `follow`, own local row, else its framework parent, else the bank chain). Needs a Refresh Game Files (challenges) for the definitions; without them the reel completes at once with a log line. Test `owning_it_completes_as_owned_after_the_reel` (the AddHighlight).

**The films' call (2026-11-21)** [data: objectives_shared `objectivecomplete`@345-551]: every AddHighlightUsingDefinition the graph makes passes drop-oldest false (arg 6 false, or absent), so a full group adds nothing; ours now does the same. Without the objective's AllowAutoHighlightTiming (`useAutoTime`) the call is (group, definition, KilledIt, completion frame, SequenceBeginTime). C.KilledIt is written only by setup (`KilledIt = false`@53) in objectives_shared and photo_skate2, and the exe has no other writer (its strings `KilledIt` are an enum entry of eDPOIcon 8284F5F8 and two HUD name tables) [data + code, inferred: no writer found], so arg 3 is false: every film highlight takes the +0x10 half (ours took the group's half before 2026-11-21).

**AllowAutoHighlightTiming (2026-11-21)** [data @345-511]: photos add the +0x50 half with 2.0 / 0.25 when KilledIt, else the +0x10 half with 0.25 / 0.25; other films add a kill-it highlight (+0x50, 2.5 / 0.5) when KilledIt and HighlightKillOnlyInMasterObjective with the master objective, or HighlightKillItObjectiveNum equal to the highlights added so far, or the last objective that needs a highlight; else the normal one (+0x10, pre 0.5 / post 0.5). With KilledIt always false only the photo 0.25 / 0.25 and the film 0.5 / 0.5 calls are reached. Ours: the export writes each objective's `auto_highlight_timing` (`challenges.py`), and `ftl_host` adds such an objective's highlight with 0.5 / 0.5 (photos are not run as films: photo_skate2 is not ported). Needs a Refresh Game Files.

**Verification.** Tests `highlights` (window math and overrides, 4 slots and drop-oldest, `the_reel_keeps_its_tier_and_adds_no_dummy_in_single_player`), `a_completed_objective_adds_its_highlight_and_the_reel_keeps_the_results_tier` (film_run), `a_highlight_reel_clip_plays_its_window_without_the_replay_screen` (replay), `test_a_highlight_definition_reads_both_halves` (export). Not checked in game yet (needs a Refresh Game Files for the export field).

## The distance meter

**Problem.** Follow the leader showed no distance to the leader: the meter movie was not exported and the host only logged it.

**Root cause / evidence (Ghidra, TU3; research b1006 item 8, b882 section 4).**
- The meter is FE template 45 `DistanceMeter` = `hud2/huddistance` (template table 0x8302F1A8). The movie is a copy of the timer movie (states 1 show, 2 hide, 3 `UpdateTimerHUD`) and reads `HUDComponents.DistanceMeter_GetData` (8265C978): [text +0x3C, flag +0x5C] of the HUD element `distance` (vtable 0x8230622C, built in 82659A10, flag starts at 1).
- `SetupDistanceHUDData(name, max, current)` (82850320) writes the group component's current (+0xC) and max (+0x10). The element's tick (826648D0) refreshes every 5th HUD tick (826647E8): flag 0 (red) when max >= 0 and current / max > 0.6 (0x821EE79C), else 1; text = `ID_COMMON_DISTANCE_PRECISION_ONE` ("{0:distance.1}") with the current value, then SetState 3.
- The `distance` text type (824FE848, registered by 824FDFC0): one decimal and `ID_COMMON_METRIC_DISTANCE` ("m"), or under Game Settings > Units imperial the value times 3.0 and `ID_COMMON_METRIC_NEW_FEET` ("ft"), the same formatter as the career stats.

**Change.**
- `tools/prepare_hud.py`: exports `hud2/huddistance` -> `private/hud/runtime/huddistance.json` (needs Refresh Game Files; without it the component is skipped and logged).
  Fixed 2026-11-16: `tools/install_prepared_hud.py` OPTIONAL_MOVIES lacked `huddistance.json`, so setup exported the
  movie but never installed it (laptop suite 2026-11-16, `test_optional_movies_match_prepare_hud`). Installs need a
  Refresh Game Files (dev: `.local/poc-tests/hud-reexport.py`).
- `crates/skate-core/src/challenges/distance_meter.rs` (new): `flag`, `DistanceMeter` (setup, a 5-tick refresh at 60 Hz HUD ticks, any frame rate) and `MeterTuning` (retail values as data).
- `crates/skate-core/src/career_stats.rs`: `distance_text` shared by the stats and the meter.
- `crates/skate-game/src/hud_challenge.rs`: `Component::DistanceMeter`, `ChallengeHudState::distance` (serializable: shown meters, units, flag) and the `DistanceMeter_GetData` binding.
- `crates/skate-game/src/ftl_host.rs`: at the countdown's ShowHud(DistanceMeter) sets the meter up with the row's `max_follow_distance` and the distance to leader 1, then feeds it every frame; hidden at the end like the other components.
- `crates/skate-game/src/retail_menus.rs`: `imperial()` (also used by the Stats panel).

**OURS.** A row without a max gets -1 (never red); the HUD tick rate is taken as the FE cadence (60 Hz, doc 31). Mods change `MeterTuning` through the `challenges` world tuning domain (`meter_red_fraction` 0..1, `meter_refresh_ticks` 1..60; ours, 2026-11-20).

**Verification.** `red_above_sixty_percent_of_the_max`, `refreshes_every_fifth_tick_at_any_frame_rate` (skate-core), `the_distance_meter_shows_the_distance_and_turns_red` (the retail movie, ignored without the converted HUD). Not play-tested.

## The follow trail behind the leader

**Problem.** `Leader.AddFollowIndicator(1)` (the objective's first evaluation) was only logged: no trail showed the player which skater to follow.

**Root cause / evidence (Ghidra, TU3; research b1006, b966, b566).**
- `AddFollowIndicator(i)` (82C6CC00) calls `VisualIndicatorMgr_Add(mgr, i, 0)` (82D4F470): it removes any entry for `i`, then pushes `{id i, kind 0, active 1}` to the manager's actor list at +0x1548. `RemoveFollowIndicator(i)` (82D4F500) takes it out again. [code]
- That is the list the companion trail reads: `82D4FAD0` copies the active entries of +0x1548, `82D5D710` collects up to 4 over the groups, and the render side (`827AEC80`) draws each one as the ribbon trail behind that skater's board. Kind 1 (a called companion) uses style `trail_follow`; kind 0, the follow indicator, uses `trail_skatewith` (key 0x112D826AA8AD3C57). [code + data, b566 §2]

**Change.**
- `crates/skate-core/src/challenges/api.rs`: `FlowCommand::FollowIndicator { competitor, on }` carries the competitor number.
- `crates/skate-game/src/challenge_objectives.rs`: the calls are kept in order (`follow_indicator: Vec<(u32, bool)>`).
- `crates/skate-game/src/ftl_host.rs`: the followed competitors (an add removes the old entry first, as retail), published each frame as their living-world serials; cleared when the run ends.
- `crates/skate-game/src/visual_indicators.rs`: `FollowIndicators` (a resource a mod or another host can fill), drawn with the companion trail in the `trail_skatewith` style, companions first, 4 trails at most.

**Verification.** `leader_calls_read_competitor_distances_and_push_the_indicator` (the competitor number), `trail_style_found_by_its_hash` (both styles), plus the existing trail tests. Desktop run ftl_univ_02 (2026-11-12 22:41): `trail for skater #1 (trail_skatewith)` logged at the objective's first evaluation, the blue ribbon behind the leader in the screenshots.

## The leader's speech

**Problem.** The four hint rows of a follow the leader objective (`ftl_univ_02_0_0` .. `_0_3`) were evaluated but their presentation was dropped: no "keep up" / "you're right on me" lines from the leader and no start tip (b1006 §3).

**Retail / evidence (Ghidra, TU3).**
- The rows: `_0_0` every `Delay` = 60 evaluations asks `SpeechNoWait("Reda", 309)` when the leader is 15 m or more ahead (`FallBehindDistance`), `_0_1` id 308 between 3 and 15 m, `_0_2` id 310 within 3 m (`PassingDistance`), `_0_3` once at the start the tutorial callout `ID_CHALLENGE_TUT_SCHOOL_HINT_01` for 10 s. They share the objective's vars (`_0_0` counts all three timers) [data].
- `Speech_Play` (824A4EE8): ids of 5000 and up are NIS lines (nis.big); lower ids are cast / announcer / camera-man lines. For a cast character it goes to `guess_Speech_RequestCategoryLine` (824AC050): the id's main-cast event from the 73-row table at `8224F1B8` ([event, id]: 308 -> 7, 309 -> 8, 310 -> 9), asked of the active skater with that character (its bank and its near / far), else with the character's attrib words and flag 2 [code].
- `maincastspeech.big` holds the lines as events 7 / 8 / 9 (`308_follow_chat`, `309_follow_behind`, `310_follow_pass`) in each leader's voice (voice 30 = Reda, the same index as the speaker table) [data].

**Change.**
- `crates/skate-game/src/ftl_host.rs`: a hint row starts its presentation group on the shared presenter (as the tutorials, 82C755B8), and the objectives evaluate once per 60 Hz challenge tick instead of once per frame (at 260 fps the 60-evaluation `Delay` passed every 0.25 s). The tick rate is [inferred]: retail's evaluation rate is still open (b1006 §7).
- `crates/skate-game/src/presentation_run.rs`: `Speech` / `SpeechNoWait` with an id under 5000 map it through `SpeechLines::cast` (the `8224F1B8` table from `menu-tables.json` `cast_lines`; 2026-12-25: replaces the committed copy `CAST_SPEECH_EVENTS`) and queue a `CastSpeech` instead of looking for a NIS file; the event does not wait on it.
- `crates/skate-game/src/game_audio/world_speech.rs`: a presentation's cast line is said by the skater in the world with that voice (the leader), through the main cast like its other lines (its distance sets near / far).

**No skater of that voice in the world** (824AC050's other path): the request carries the character's own cast words and flag 2 (far) and plays on a PlayerSpeech instance with no world position (`cast_speaker`). OURS: the block's word order is the pros' (`cast_block`); 824AC050's own order (161E7AD7 / 14FD437D / AF7F / 6F2933E9 / D6EA428C) is not cross-checked.

**Tutorials too** (`crates/skate-game/src/tutorial_run.rs`): their objectives also evaluate once per 60 Hz tick now. A frame's edge facts (sequence completed, on / off board, air completed) and trick lists wait for the next evaluation and are spent on its first tick, so a frame without a tick loses none and a frame with two counts none twice. Verify run 2026-11-13 07:24 (tut_sksc_01): intro, hint row 3, the run as before.

**Verification.** `cast_speech_ids_map_to_main_cast_events`, `a_cast_speech_event_goes_to_the_main_cast`. Desktop run 2026-11-13 06:31 (ftl_univ_02, test autopilot, muted): the start tip shown, the hint rows firing about once a second, `309_30_follow_behind` playing on the main cast from the leader. Not listened to yet.

## The autopilot follows the leader (ours, a test aid)

**Problem.** In a follow the leader run the player autopilot rode its own chain of the challenge's lines: at a line end it took a far line start and walked there on foot, away from the leader (desktop run 22:41). Once it took the leader's lines it rode up beside the leader and passed it, then fell back.

**Change.** Not retail: retail has no autopilot.
- `crates/skate-game/src/ftl_host.rs`: the first leader's lines are recorded in the order it takes them (`leader_path`); `Autopilot::follow` is the line the leader took after the one the brain is on (`follow_line`), so after a bail the brain keeps to the path instead of walking to where the leader is now (run 23:06 walked 45 m to the leader's current line). A speed cap goes to the possessed brain (`follow_cap`): none 8 m or more behind the leader (`FOLLOW_GAP`), the leader's smoothed speed easing down to 75 % of it with no gap, 60 % once ahead, never under 4 m/s (`FOLLOW_MIN_SPEED`: a leader still at its start does not stop it).
- `crates/skate-game/src/autopilot.rs`: with `follow` set the brain starts on that line and gets it as its line filter (`NpcLineFilter`), so a line end takes only that line.
- `crates/skate-game/src/living_world/npc_sim.rs`: `NpcSim::speed_cap` caps the autopilot's push target and its brake target, never below the next jump's takeoff speed.

**Verification.** `the_autopilot_keeps_a_gap_and_never_passes_the_leader`, `the_autopilot_takes_the_leaders_lines_in_order`. Desktop runs: 22:51 (follow, no cap) rode the leader's lines on its board and owned the challenge after 88 s; 23:17 (path order, cap) took 0b, 02, 03, 07, 08, 09, 0a in order on its board, one 4 m step back onto line 03, one bail at 75 s; the 2 min limit ended it before the finish.
## Hall of Meat: the machine (2026-11-13)

**Problem.** Hall of Meat challenges (ChallengeType 0x1F, 25 career rows) had no run: no state machine, so a row could not start, score its best bail or end.

**Retail (research b1005, re-read with Lua 5.1 polarity; b876, b967, b998).** The career rows run the `hom_challenge` graph (parent objectives_multiplayer < objectives), not `hall_of_meat` (the online battles graph). Setup pins the player, routes the HUD to the challenge's Hall of Meat group (`HUD2.SetHOMHudGroup(Name)`, back to "main" at cleanup), shows the minimap and hides the trick display; the start is the reset marker, then a 1.5 s delay and the 3 s countdown. While running: every bail of an unfinished single player run ends with a teleport to the start (wipeout@46-77, wipeoutover@131-180) unless a session marker was used during the bail (usemarker@15-34); the best bail is kept (`Trick.GetHOMScore`, strictly greater) and becomes the highlight while unfinished. The owned group completing starts a 0.5 s pending window before Owned; the killed group completing wins Killed at once, also inside that window. A replay of an owned or killed row with a killed group shows only the killed group (ShowKilledItObj). Scoring low on the owned group ends the run as a loss with the red ScoredLow message; on the killed group it only prints. A timed row (TimeLimit, unless DisableTimeLimitForSinglePlayer offline) pins the player at time up and sends a bailing skater to the start, then ends 1 s later; untimed rows count up with no clock. Leaving the boundary repositions after OutOfBoundsTime and the run goes on. The owned / killed banner shows for its display time (3.1 / 3.3 s), then the challenge ends, plays the highlight reel and opens Continue / Retry.

**Change.** `crates/skate-core/src/challenges/hom_run.rs` (new): `HomRun` with the states, events and commands of hom_challenge in single player, the per-competitor values in `Competitor` (multiplayer: one per skater, the authority owns timers, results and teleports). `Params` holds the row values and the graph constants as overridable defaults; `restart_on_wipeout` is a switch a mod can turn off (retail on).

- The objective API for the Hall of Meat rows (b967 §5 step 1): `Wipeout.IsWipeoutOver` (82C64890: in the bail with the pose output's over flag +599, or the wipeout's auto-reset started: +0x44 teleport countdown / +0x45 reset request, our state flags 68 / 69, b1026; `challenge_objectives::wipeout_over`, 2026-12-10) and `Reset.ResetAllObjectives` (82C6F430: every objective fully reset to inactive, then the activate pass by the flow, 2026-12-11 laptop round 20; `FlowCommand::ResetAll`). The shared objective feed sends `Wipeout` when the bail opens and `WipeoutOver` when it closes (the wipeout state's edges), so activation mode 4 rows (10 of the 25) arm on a bail and re-arm for the next. b967 counts 5 rows that need nothing more.
- The pose a bail closes in (b967 §5 step 2): at bail close the record's pose (P+0x3540 = the pose the last air tick matched, else none; 0x82DADC48, b880 §1.5) is latched into `Challenges::last_bail_pose` by `career_stats_host.rs`, and `ObjectiveHOM.DidSpecificBodyTweakThisFrame(i)` (82C68880) compares `i` with it. [inferred: the M+0x8B9 flag that gates the pose is read as "a pose is matched now"; when retail evaluates the rows against the close is not traced]

- The bail score (b967 §5 step 3, b880 §1): `hall_of_meat.rs` `Graph` (0x82481E10: ends held, linear between knots, a zero-width segment gives its upper y) and `HomScoring`, the twelve `scoring_wipeouts/default` graphs loaded by field hash at setup (`physics/settings.rs`; retail values from the disc, a mod can replace any). `BailRecord::score` (`career_stats.rs`) = damage (each bone's BoneSet points at its current level) + bonus: body tweak graphs (judo kicks, swan dive time, barrel / cannonball rolls) + pose points, rotation (graph of the most rotation; every stock graph only rises, so this equals retail's running max), bail start speed (latched on the first tick), each air's time and fall graphed on its own with the open air counted, time in bail, push-off strength summed per tick. Computed once at bail close in `career_stats_host.rs` (logged `HALL_OF_MEAT bail closed`) into `Challenges::last_bail_score`; `ObjectiveHOM.GetScore` reads it. Ped / vehicle points (2026-12-10) [code + data]: each new distinct ped or vehicle (max 8 each; the scorers 0x82DAF948 / 0x82DAFBC0) adds the points 0x82DAFAB0 gives its scoring type, and the sum (`BailScore::hits`) joins the total. The type is the entity's `livingworld_entities` row's RefSpec (E356ED00ABF1D7F0, exported as `scoring` in `living_world/tables.json`, read into `PopulationState::scoring`) to a `scoring_entities` row (class 0xF4C9F7FF78B8F653 = hash64 "scoring_entities", in the stock collections) and that row's EEntityType, parents included; no RefSpec or row = -1. The points are `scoring_wipeouts/default` EntityCollisionAttribData {type, points} pairs (disc: only type 11, security_guard, 500) and the default 1000 (`HomScoring::entities` / `entity_types`, read with the physics settings; a mod's collections can replace them). Disc check: 137 entity rows carry a RefSpec; only security_nsz02 resolves to the guard. Ped hits now count once per ped (its serial), not once per body part. Prop points (2026-12-10) [code + schema + data]: each new prop in the active DMO slots adds the points 0x82DAFE38 gives its type: the `livingworld_dynamicobject_characteristics` record (class 0xCCB7C06868EB1C87) layout +0x100 (Int32 86C688789D40C9D5) when >= 0, else the `scoring_wipeouts/default` EntityDMOCollisionAttribData pair for its category, layout +0x104 (02208F7DBD745DE4); a prop without a record takes the default. Disc: pairs (0, 0), (1, 500), (2, 1000), (3, 1500), default 1000; shopping carts override 10000; 120 of 230 records are category 0 (no points, and so no judo kick). Read into `DmoType::hom` with the prop types and `HomScoring::props`; a mod's collections can change both. NOT RETAIL YET: the alternate rotation graph while skater mode 2 / 7 (M+0x8B5).

- The export (`challenges.py`, `hall_of_meats` in challenges.json): the rows of the family hall_of_meats (not the online hall_of_meats_battles) through the same row reader as films (start, slots, sign-up spot, boundary, owned / killed groups, the volumes the objectives test, row values) plus TimeLimit, DisableTimeLimitForSinglePlayer and DisableHOM. The single player rows (hom_*_sp) have no hull of their own: they use the hull of their row without the suffix. A disc export (`.local/tools/challenge-section-export.py`, 2026-11-13) gives 23 of the 26 rows: DownTown 9, University 7, Industrial 7; TimeLimit 180 s on most, single player count-up on 15. Left out, logged: hom_ind_01 (the one-objective row of the hall_of_meat_sp flow manager, b876 B2), hom_indu_05 (its start locator is hom_indu_04's, no hull), hom_univ_08_sp (its start locator names hom_univ_09, which no hull has).

- In play (`hom_host.rs`): the exported rows run on `HomRun` (sign-up at the row's spot, or `SKATE_HOM=<id>` for tests); the bail opening is `Wipeout`, its close (`Challenges::bails_closed`) is `WipeoutOver` with the score; the boundary, session markers, the shared objective feed, the objective HUD rows, the end options and the career result as the other hosts. The run lives in the `FollowTheLeader` resource, so the sign-up offers, the player pin and the idle check cover it. More ObjectiveHOM getters read the last closed bail (b880 §3): GetWipeoutDuration, GetNumVehiclesHit, GetNumPedestriansHit, GetNumBonesAtDamageLevel, GetNumBonesGTOEDamageLevel. With them 14 of the 23 exported rows load (the rest call GetNumDMOsHit, GetBoneState, DidPushOffThisFrame, push-off scores, pedestrian state or stick inputs). Props hit (2026-11-15, b598 / b599): every prop keeps the actors whose volumes touched it (sticky, retail's touched mask item+0x1098 set by the DMO collision callback 0x82C54618; no clear was found in retail, ours starts empty when the body is built), and each bail tick takes the skater's DMO slots (0x82760ED0 / 0x82761100: props within 8 m, 0x82099250, nearest 0x20, whose box sphere, half diagonal + 1 m pad at 0x8231A844, holds the skater, max 8; checked the pad address in the recomp: lis -32206 + addi -22460; b598 had it 4 bytes early); the active ones (touched by this skater) go into `BailRecord::objects` (distinct, max 8) for row 35 and `GetNumDMOsHit` (`hall_of_meat::DmoQuery` on `Challenges`, a mod may change it). DMO points are loaded (EntityDMOCollisionAttribData by the prop type's category, `physics/settings.rs` `entity_points`, `prop_dynamics.rs` `dmo_type_hom`; b1079 row 1764), the slot query takes the nearest of up to 0x20 candidates (`dmo_slots`, 0x82760ED0 / 0x82761100, b598). GetNumDMOsHitOfType stays logged: the disc's challenges call only GetNumDMOsHit (4 rows, checked in the export 2026-12-29). Car hits: the tracker ran in no fixed order with traffic's `apply_vehicle_hits`, which drains `skater.vehicle_hits`, so a bail could miss its car hit (research b1021); `track` now runs before it. hom_indu_01's cars are the ordinary traffic: the row spawns none, and its LivingWorldManagement (0x3F inherited from hall_of_meats, applied at challenge start by 82561198 -> 825612C0, restored at the end by 82561250) keeps all six living world switches on (b1021; the bits' meanings and the export of other rows' masks are open). Laptop runs 2026-11-13 (pr68-hom1-rerun): hom_indu_07 and hom_indu_01 start with their groups, time limit and boundary, count down, show the objective, score each bail (for example 7726 = damage 2000 + rotation 832 + start speed 4894) and send the player back to the start 5 s after each bail; no objective completed (hom_indu_07 asks for a 50000 point bail, hom_indu_01 a vehicle hit, which the test autopilot never made). The objective text's argument (research b1020): the rows carry it (tObjectiveDefinition word 4: hom_indu_07 "50000" / "90000"; the HUD showed `{0:points}` because the host dropped it); retail formats the title once in the objective constructor (82C726E8 through the typed formatter 8290C9A0), `points` = the int with thousands separators (824FEA28). Ours: `ObjectiveRow::title_arg` and the `Objective_GetObjectiveTitle` native format it with `format_typed` + `fe_language::retail_typed` (laptop pr68-hom3 2026-11-13: build ok, 26 tests pass; not seen in game yet). NOT RETAIL YET: the homscoring HUD, the highlight reel, the DPO bar, entity hit points, the replay rule (the stored result is not read, so the shown group is always the owned one).

**Verification.** `hom_run_tests.rs`: 13 tests (setup to the run through the countdown, bail teleport and the marker cancel, the best bail, the mod switch, owned after the pending window, killed inside it, the replay rule, scored low on each group, time up with a bailing skater, single player without a limit, the boundary, retry, abandon, the DPO bar); `a_wipeout_objective_arms_on_the_bail_and_reads_wipeout_over`, `reset_all_objectives_resets_then_reactivates_by_the_flow`, `a_body_tweak_objective_reads_the_pose_the_bail_closed_in`, `a_graph_holds_its_ends_and_interpolates_between_knots`, `the_bail_score_is_damage_plus_the_graphed_bonus_parts`, `an_air_still_open_at_close_scores_and_each_air_is_graphed_on_its_own`, `stock_hall_of_meat_tuning_loads` (data-gated: the disc's graphs, one judo kick = 10000), `hall_of_meat_record_getters_read_the_last_closed_bail`, `a_hall_of_meat_row_becomes_its_run_values`.

**Not yet (NOT RETAIL YET).** The host is ported (above, `hom_host.rs`). Online branches (ghost restart, players-finished DPO, coop score) are not ported.

## Challenge Map objectives

- Problem: the Challenge Map's challenge card answered GetChallengeNumObjectives with 0 and every objective title with
  `#OBJECTIVE NOT VALID!` (parity audit b1119).
- Retail rule (research b947 section 1, checked 2026-12-24 in the pseudocode of 8264B838 / 8264B900 / 8264C9C8 /
  8264CD98 / 8264D130 / 8264C908) [code]: the list is ObjectivesOwned or ObjectivesKilledIt; each group's Objectives
  count when DisplayInHUD is true or absent; title i is the i-th visible one. Own the spot (type 9) titles are
  ID_OBJECTIVE_BEAT_SCORE with the first group's PointRequirement (below 1: not valid). A death race (type 0x13) has
  one owned title ID_OBJECTIVE_DEATH_RACE_OWN (`#%s`) and a killed one ID_OBJECTIVE_DEATH_RACE_KILL plus the time
  (`#%s %s`) only when the row has field 0x59D3D4996319A190 (name unknown, float seconds). Others use the objective's
  title id and argument. No valid title gives `#OBJECTIVE NOT VALID!`.
- Change: setup writes `objective_titles` (owned / killed lists of id, arg, seconds) on every challenge row
  (`tools/asset_pipeline/challenges.py` objective_titles; races also export `death_race_time`). The game loads the
  table once (`crates/skate-game/src/objective_titles.rs`) and the map host answers both natives from the
  highlighted challenge (`challenge_map_host.rs`). The table is data: a mod's challenges.json rows carry their own.
- NOT RETAIL YET: the death race time uses the race rows' duration format; the flags value 1 8264D130 passes to the
  formatter is not decoded. The owned-only fallback for activities follows the export's activity objectives; the
  online list 0xD6345DFCB23DB55E is not exported (offline only). The sign-up poster still builds its own list.
- Tutorial rows export their objectives as one flat list, as the disc has them: none of the 21 tutorial rows (or the
  rows they inherit from) carries ObjectivesOwned / ObjectivesKilledIt, only `Objectives` (research b1202 [data]).
  Their owned titles come from that list, as the front end falls back to the row's own `Objectives` when
  ObjectivesOwned is empty (825D3C90 / 825D3C38, b947 [code]); killed has no fallback. NOT RETAIL YET: tut_school_01's
  two `#` titles are passed as they are (how retail shows them is not checked).
- Verification: exporter test test_objective_titles_follow_the_front_end_rules; game test
  objective_titles::tests::titles_format_like_8264d130.

## Challenge speech fields through Speech_Play (2026-12-25)

- Problem: the film / photo / follow / activity graphs' speech hooks (`film_run::Command::Speech`, the activity's
  `Command::QuitSpeech`) were only logged: the export had none of the rows' speech fields and these runs did not name
  the challenge character the filmer gate reads (doc 11 "The filmer channel and Speech_Play router").
- Retail [code, prior b1096 / b1131 section 3]: the graph calls ChallengeSpeech.PlayNPCSpeechUsingAttribute(C.<field>)
  (82843860) -> Speech_Play `824A4EE8` with the field's `Sk8::Challenge::tSpeechInfo` (u32 character, u16 script id,
  u16 0). Which field each hook passes: b875 section 2 (countdown, challenge_running, highlight_reel, end_options,
  hudcontinue, abandonchallenge).
- Export [data]: `challenges.py` `speech_lines` writes `speech` on every films / photos / follow_the_leaders / Hall of
  Meat / freeskate_activities row: every field of type tSpeechInfo, the local row and its local / framework parents
  first, then the bank row chain (the same order as the other row values), as `{name: {character, id}}`; id 0 (no line)
  is left out, also when it overrides a parent's line. 37 field names are known by hash64 match against the parameter
  class's tSpeechInfo fields (`SPEECH_NAMES`); the rest stay `Hash_<16 hex>` (among them b1131's four unresolved film
  fields 681DDE8CCEAC357C, 623959719AFF582D, 701931776A0643A6, D8D76B15F453BE2C, and the bank fields 7FDD51505C384C8E,
  C1DAC73C643641E5). Activities now also export `announcer` (the local row's field 4F16BE5B61BCC625, 104 without one).
- Game [code]: `film_run::Speech::field()` names each hook's field; `ftl_host.rs` (films, photos, follow the leader)
  and `activity_host.rs` (QuitSpeech -> AudioPlayerQuitChallenge) call `play_row_speech`, which sends the row's
  (character, id) through `game_audio::speech_play` with param 0; a field the row lacks plays nothing (logged
  `SKATE_SPEECH`). `ftl_host::sync_announcer` names the running row's `announcer` as the challenge character (audio
  system +1036; the exported film rows carry 40); it and `contest_host::sync_announcer` now write only when their own
  choice changes, so neither clears the other's.
- Mods: the fields are row data in challenges.json like the other row values; the script id -> event table has its
  own mod rows (doc 11).
- Hooks wired (the runner already had them): start (Setup -> AudioPhotographerSetupPlayerSpeech), retry
  (AudioPlayerRestartChallenge), win (end options AudioPlayerWonChallenge, AudioPlayerSucceedChallenge on owned /
  killed), lose (AudioPlayerFailedChallenge, AudioPlayerFailedAttemptOneObj, AudioPlayerBailed, AudioLoseTimerExpired,
  AudioPlayerNotEnoughPoint, AudioWipeout, AudioLineTimerExpired, AudioReinforcePlayerOnObjectiveOnFail), replay
  (AudioBeginReplay), time warning (AudioTimeLimitLowSpeech), left (AudioPlayerLeftChallenge), objective
  (AudioPlayerCompleteAnObjective), quit (AudioPlayerQuitChallenge).
- Character override [code, b1151 section 3]: PlayNPCSpeechUsingOverrideAttribute (828438C8, also 82843A80) runs
  828437D0 first: when the row's `AudioCharacterOverride` is set, is not 104 and the line's character is 39
  ("Unknown"), the override replaces 39. PlayNPCSpeechUsingAttribute (82843860) does not. A 39 that reaches Speech_Play
  for 701 / 705 / 801 posts nothing (neither of its 39 tables holds them, b1151 section 6).
- Which hook uses which call [data: objectives_shared and photo_skate2 handler bytecode, the ChallengeSpeech method
  and the `C.<field>` it passes, read with `.local/research/tools/sg_summary.py`]: end_options.stateenter calls the
  plain PlayNPCSpeechUsingAttribute for AudioPlayerWonChallenge, AudioPlayerBailed, AudioLoseTimerExpired,
  AudioPlayerFailedAttemptOneObj and AudioPlayerFailedChallenge. Every other hook of our runners is the Override call:
  abandonchallenge and hudcontinue (AudioPlayerQuitChallenge), teleporttransitionfinished (Setup, Restart),
  highlight_reel.stateenter (AudioBeginReplay), photo_skate2 display_photo.stateenter and the timerexpired /
  allobjectivecomplete handlers (AudioPlayerSucceedChallenge), timerexpired (AudioLoseTimerExpired,
  AudioTimeLimitLowSpeech, AudioPlayerNotEnoughPoint), linetimerexpired, objectivecomplete, objectivefailed,
  triggerexitcollision, wipeout. The activities' abandonchallenge (freeskate_ol and its four leaves) is Override too. No
  hook is unknown. AudioLoseTimerExpired is Override in timerexpired and plain in end_options, so the runner has two
  hooks for it (`Speech::LoseTimerExpired`, `Speech::EndLoseTimerExpired`).
- Export [data]: `challenges.py` `character_override` writes `audio_character_override` (field 74DE76CC1D5056B0,
  `Sk8::Audio::eSk8Characters`, u32) with the same source order as `speech`; 104 is kept (it overrides a parent's
  value), a row without it has no key. On the disc's local / framework vaults (base db.big, DLC not counted): 22 rows
  set 40, 13 set 31, 12 set 38, 10 set 37, 3 set 104, 15 name other characters; the shared films row 47EEA5E668BBA761
  sets 40.
- Game [code]: `Speech::call()` gives Override / Plain per hook (graph structure, so code, not data); `play_row_speech`
  takes the hook and swaps 39 for `audio_character_override` on Override calls when it is set and not 104. Mods reach
  it through the row data: a mod row sets `audio_character_override` (or 104 to cancel a parent's value) and the
  characters of its speech fields.
- Open: FilmReplayStartingSpeech, AudioPlayerWonChallengeLimitedTime (b875 computes PlayerWonChallengeUnderWarning;
  its use was not read), AudioPhotoPickAShot and the four hashed film fields have no hook in our runners
  (objectives_friend's call sites, b1131 section 3, are not ported; photo_skate2 nischallengenotify calls
  AudioPhotoPickAShot through the Override call). The 705 extra word (the graph passes (-1, 2.0) / (-1, 1.0) to
  AudioPlayerSucceedChallenge) is sent as 0. Several lines of the shared `films` parameter row name character 39 (for
  example AudioPlayerQuitChallenge (39, 801)) [data: the install's challenge_graphs export, row 47EEA5E668BBA761]:
  on the Override hooks they now play as 40 after a refresh; on the end_options hooks they stay 39 and post nothing,
  as in retail. A 39 with an id that is in Speech_Play's living-world / main-cast tables (a random nearby skater's
  line, b1151 section 3) now takes one: doc 11 "The filmer channel and Speech_Play router", 2026-12-25 "Other characters
  and 39". The photo rows' challenge characters (`announcer`) are 104, 37, 38, 30
  and 26 [data: the install's challenges.json]: the gate opens
  only for 40, 30, 31 or mode 55, and `sys+892` mode 55 is not modeled. The order of `sync_announcer` (before the hosts'
  update) and the world speech frame is not fixed, so whether a quit line on abandon still sees the challenge
  character is not checked.
- Other characters (2026-12-25, b1151) [code + data]: a row line of any character but 40 / 35 / 36 now goes through
  Speech_Play's living-world or main-cast table by the character's `aud_characteristics` word 0, and 39 first takes a
  live NPC skater (doc 11 "The filmer channel and Speech_Play router"). The photo characters 26 / 30 / 37 / 38 have
  word 0 = 0 [data: the install's skater collections], so they take the main-cast table; their film / photo ids that
  are in neither table (701 / 705 / 801 and the other 7xx ids, b1151 section 6) still post nothing, as in retail.
  The main-cast table of the presentations, 1-Ups and race pass lines (`presentation_run`) is now the same setup
  table (`cast_lines`) instead of a committed copy.
- Fingerprint: the change to `challenges.py` changes the `maps` asset group (versions.fingerprints against the
  committed tree); the customizer fingerprint and cache versions are unchanged. The next start offers Refresh Game
  Files; older installs have no `speech` (silent) and no activity `announcer`. The `audio_character_override` export
  changes `maps` again (checked against 34207547's tools; customizer fingerprint and cache versions unchanged); an
  install without it keeps 39 on every hook.
- Verification: exporter tests test_speech_lines_name_known_fields_keep_hashes_and_let_the_row_win and
  test_character_override_takes_the_first_source_and_keeps_104; core test film_run
  tests::every_speech_hook_names_its_own_row_field (also the Override / Plain split); game tests
  ftl_host::tests::a_rows_speech_fields_go_through_speech_play_and_name_the_challenge_character and
  ftl_host::tests::the_override_calls_swap_character_39_for_the_rows_audio_character_override (39 + 40 on Quit plays
  as the cameraman, the plain Failed call keeps 39, 104 and no override keep 39).

## Challenge courses: export (2026-12-26)

Problem: contest and challenge courses (ramps, rails, prop sets) live in missions.big as hulls that retail loads with the
challenge or per contest round, on top of the district. We exported none of them, so courses were missing.

Retail (research b1160, b1162): a hull folder `missions/<hull>/` holds `<hull>_pres` / `_sim` / `_tex` tables plus
`cPres_Global.xsf` and `cSim_Global.xsf` [data]. The challenge loads its `RequiredChallengeHull` list, else its own row
name (82DD52F0) [code]; contest_shared Lua loads each round's `RequiredChallengeHulls` with
`LoadAdditionalChallengeHull` (82DD30A0) at round start and unloads them at round end [data: compiled Lua strings].
A hull keys its textures by the material's binary id, which is the material's string id with bit 63 set
(`0x0000673003e3870a` names texture `0x8000673003e3870a`); in Maloof Money Cup, the one district checked, both ids are
the same [data, b1162]. Which retail function looks the texture up was not traced [inferred from the data].

Change: `tools/asset_pipeline/challenge_hulls.py` converts each hull with a mesh to `assets/private/hulls/<hull>.skate`
(render, collision, rails) with the map converter, keying textures through `key_textures`. The challenge export writes
`hulls` into challenges.json: `files` (the converted hulls) and `by_challenge` (each challenge's hull list, existing
files only); each contest round carries its own `hulls`. Fingerprint: post_maps.

Verification: on the disc 44 of 401 hulls have a mesh; all 44 convert in 33 s, 98.6 MB, every used texture found
(before the bit 63 fix street_univ_01 lacked 32 of 35). 26 challenges list a hull; contest rounds list their prop sets
(street_indu_01: `street_indu_01_props_r1` .. `_r3`). Test: `test_challenge_hulls`.

Open: the engine loads them since the next section. Dynamic hulls (cChallengeDynamicHullManager) are not exported
as such.

<a id="challenge-courses-runtime-load"></a>

## Challenge courses: runtime load (2026-12-26)

Problem: the exported courses (previous section) sat on disk; nothing put them in the world.

Retail (research b1160, b1163): the challenge's hulls load with it (82DD52F0); contest_shared loads each round's
`RequiredChallengeHulls` with LoadAdditionalChallengeHull (82DD30A0) and unloads them with 82DD3158 at the round's end
[code, data: compiled Lua strings]. The round waits for its hulls before it places anyone [inferred from the Lua order;
the wait itself was not traced].

Change (`crates/skate-game/src/course_hulls.rs`):
- `HullCatalog` reads `hulls` from challenges.json (`files`, `by_challenge`); an older export without it loads nothing.
- Each frame the wanted list is: the running challenge's own hulls (spot challenge, contest, race, follow the leader,
  photo, film, Hall of Meat, 1-up, own the lot activity), the contest round's hulls from SetupRound through Results (`contest_host::round_hulls`), then mod requests. Only exported
  hulls count; order is stable.
- A wanted hull loads on its own thread (parse, collision, rails); the main thread renders it through the map path
  (entities tagged `MapEntity` + `CourseEntity`, so a map change retires them) and lays the physics: the static world
  is cut back to its mark and every loaded course appended in order (`BoardWorld::append_world` / `truncate`,
  `GamePhysics::append_course` / `truncate_courses`, applied once the NPC workers have handed the world back), the
  rails merged after the map's (`StaticProvider::merged`; a course rail's owner is offset by the map's rail count, so it
  resolves its own GUIDs). A hull no longer wanted is despawned and the physics re-laid without it.
- Contests hold their start teleport (and the commands after it) until the round's courses are in, at most 10 s
  (ours), then start without them with a warning. Races (`race_host.rs`, after any team intro) and follow the
  leader / photo / film runs (`ftl_host.rs`, before their first commands) hold their start the same way for their
  own hulls (`SKATE_COURSE <id>: waiting for the course before the start`). Of the exported courses only race_univ_04
  is a race; Hall of Meat, 1-up and own the lot activity runs hold too (below).
- Log: `SKATE_COURSE load|ready|unload <hull>` (ready carries triangles, rails, draws and the main-thread spawn time).
- Mods: `sdk.challenges.load_course(hull)` / `unload_course(hull)` (command `challenge_course`); requests belong to
  the mod and go when it stops. `on_event {name="course", hull, state="ready"|"failed"|"unloaded"}`.

Hall of Meat, 1-up and own the lot activity runs hold their start for their course like follow the leader, photo and
film runs (`ftl_host::hold_for_course`, 2026-12-29; on the disc 4 Hall of Meat rows and 2 activities have a course).
NOT RETAIL YET: the mods' physics ground (rapier) does not get the course yet. Dynamic hulls are not loaded.

Verification: tests `an_appended_course_is_queried_until_truncated_and_the_world_comes_back_unchanged` (skate-core),
`course_rails_merge_after_the_map_and_resolve_their_own_guids`, `the_catalog_reads_the_export_and_tolerates_an_old_one`,
`wanted_keeps_only_exported_hulls_once_in_order`, `mod_requests_belong_to_their_mod_and_go_with_it`; skate-mods 111 and
the skate-game modules (128) pass. The ignored `a_course_builds_its_collision` on street_univ_01: 26,761 triangles,
135 query meshes, 103 rails, 106 rail edges. In game (University, street_univ_01, autopilot, 2026-12-26): SKATE_COURSE
ready 0.35 s after load (26,761 triangles, 103 rails, 4 draws, 27 ms main-thread spawn); round 1 started after it, the
riders scored, the frame time stayed 3.7 ms. Which pieces in the capture are the course was not checked against a
capture without it. The race and follow the leader holds (2026-12-26) compile and the race / FTL / course / contest
modules pass (37); not run in game yet.

## Hall of Meat score HUD

**Problem.** A Hall of Meat bail was scored but nothing showed it: the `hud2/homscoring` movie had no host.

**Retail [code, TU3; b880, b1220].**

- Record: the bail tick 82DAF1D8 sets player record +0x3937 and calls 82DADC48, so the score and its parts are rewritten
  every bail tick, and once more at close (82DAE4F0, +0x3936). The HUD counts up live.
- Model writer 82774828 (runs with +0x3937 or +0x3936 set and +0xCC bit 9), what the movie's natives read:

| Native | Values in order (record offset) |
|---|---|
| HOM_GetScore 8265FE70 | total points (+0x34DC) |
| HOM_GetBonusScores 8265FF30 | points of start speed (+0x34EC), fall (+0x34BC), air time (+0x34B8), time in bail (+0x34E0), rotation (+0x34F0) |
| HOM_GetBonusData 82660028 | start speed in m/s (+0x3524), most fall in m (+0x34B0), most air in s (+0x34A4 / 60), time in bail in s (+0x3514), most rotation in degrees (+0x3528), five switches |
| HOM_GetBonusCollisionData 82660130 | new vehicles (+0x3424), new props (+0x3490), tweak counted (+0x3544), new peds (+0x33B8), skaters (always 0) |
| HOM_GetBonusCollisionScore 826601E8 | points of each new vehicle, each new prop, the tweak (+0x3500), each new ped, each skater |

- Air values cover finished airs: 82DAEBC0 adds an air's points to the sums and keeps the largest time and fall when it
  ends. The open air counts in the total only.
- Hits are this tick's: the scorers (82DAF948, 82DAFFA0) zero their new-hit count (+0x80), add each new entity's points to
  a list of at most 8 (82DAF820), and the writer reads the last that many entries. A prop worth 0 points joins the list but
  is not counted. The movie adds the counts and points up itself.
- The tweak flag (M+0x8BA) is a pulse as well: 82DAD728 clears it each air tick, then sets it when the hold reaches the
  pose's frames (with its points), or when a new pose starts while the counters are frozen (with 0 points).
- The five switches show a line that has no points. 82774828 never sets them.
- Order: the bail's first tick (+0x3926) sets the model's visible flag to +0xCC bit 9 (82774E88). The HUD manager 82C0F870
  sends SetState 1 or 2 on a change of that flag, then the component's tick 82667500 sends 3 when the model changed and the
  component shows (vtable 82305C9C: +0x34 show 82667450, +0x38 hide 82666FF0, +0x04 refresh 82667498).
- Hide (+0x3933, 82774648): 82DA3DD8 sends it once after a score module reset, when the skater is on the ground with a wheel
  down, grinding or off board.
- When it may show, +0xCC bit 9 (8275F430): in a challenge with the visuals on (82569450; 82568EE0 turns them on for
  challenge types 0x1F and 0x21, `HOM.EnableHOMVisuals(false)` turns them off), or outside challenges with Game Settings >
  Hall of Meat mode on.
- Texts: `{0:speed}` (824FE968) is the speed times 3.6 with ID_COMMON_KMPH, or times 2.25 with ID_COMMON_MPH, no decimals;
  `{0:distance}` is 824FE848; the times go through 8290EB38.
  Goal texts use it too (`fe_language::retail_typed`): "Stay within 50.0 m", or 150.0 ft with imperial units. NOT RETAIL
  YET: a placeholder without a precision (three goals, `{0:distance}`) shows 1 decimal. Retail keeps the precision its
  shared placeholder table (82F81408 sets 3 at start) got from the last text that named one; 8290DA38 never resets it.

**Ours.** `hall_of_meat::BailHud` is one tick's values and `HudFeed` carries them from the fixed step to the frame:
`BailRecord::hud` (career_stats.rs) fills them, `career_stats_host.rs` feeds `Challenges::hom_feed`, `hud_hom.rs` hosts the
movie. Ticks without a hit replace each other in the feed; each tick with a hit reaches the movie once, at any frame rate.
`hom_host.rs` says when the challenge's HUD group is up and when the row disables the visuals.

**Hall of Meat mode.** `hud_hom.rs` `sync_mode` reads Game Settings > Hall of Meat mode (off by default, settings +184) and
whether any challenge runs, for the HUD and for the capability mask of 8275F430 (`SkaterRuntime::conditioner`,
`conditioner_capabilities.rs`). The mask's bit 4 lets a broken bone reach the camera (`broken_bone_slowmo`): on in a Hall of Meat
run with the visuals on, and outside challenges with the mode on. Bail steering, poses and push-off are on without it.

**A broken bone.** When a bone's injury level goes from under 4 to 4 or more, 82DAF1D8 sets the scoring output's +200 to 1
for 30 ticks; a new break starts the 30 again. [code: `skate3_recomp.91.cpp:48440-48592`] `Injuries::breaking` ->
`ScoringOutputFields::broken_bone_200` -> the camera: one shake impulse, shake allowed while wiping out, the alternate
framing and the graph condition `IsBrokenBoneSlowMo`. Retail's name says slow motion, but the camera graph's slow motion
controller never slowed the game in the traced run (doc 21 "Camera slow motion"), so ours does not either; whether retail
slows a broken bone another way is not checked. Tests `hall_of_meat::tests::a_break_shows_for_thirty_ticks`. Not seen in game.

**Minimap.** Away from the bail's first tick (82774E88) until the HUD clears (82774648). [code] Both functions do nothing when
the screen group with id +0xD0 is not found (82C10220). [video] A bail in an ordinary challenge keeps the minimap up the
whole time. [inferred] The group is there only with the Hall of Meat HUD, so ours hides it only while that HUD is on.

**Mods.** The movie and its bitmaps can be replaced through the menu movie set; every point value comes from the scoring
table (`HomScoring`). The mode is the settings row ID_GAMESETTINGS_HOM_MODE_OPTIONS, which a mod's value layer can set.

**Not retail yet.**

- States 999 / 1000 (the red score and its sound) are not sent: they follow a list in the Hall of Meat manager (+0x254)
  whose writer is not read.

**The movie's positions.** Its constructor adds the global `Screen_EdgeOffset` (the main movie's default, 0) to every
clip's x. `HudMovie::load` sets it for all HUD movies; without it nothing draws.

**Inferred or not checked.**

- The hide rule arms at the bail's start; retail arms it at the score module reset, whose input bit (+0xAE4, 0x02000000)
  was not traced to its writer.
- Retail writes the last tick's hits again at close, which may count a hit of the very last tick twice; ours counts it once.
- The `#` before GetLocalizedTime's text.

**Verification.** Hall of Meat is checked by unit tests and the user's own play only. Tests: `hud_hom` (native order, show /
refresh / hide order, when it may show, units, and the ignored `the_disc_movie_shows_a_bail_and_hides_again` with
SKATE3_ASSET_ROOT), `hall_of_meat` (`the_feed_keeps_every_hit_and_the_newest_values`,
`the_hud_clears_once_the_skater_is_up`), `career_stats` (`the_hud_reads_finished_airs_and_this_ticks_hits`).

## Screen looks (2026-12-30)

cMsgObjectiveComplete restarts the objective success look (827A9C70; doc 55 "Success and failure looks"). Retail posts it
from the objectives manager, never from a graph [code]: the evaluation pass 82C6E4B0 when a row completes (the points
objective, group +0x48, only with a requirement at +0x4C; rows completed by a completes-group row post nothing of their
own), and 82C6F8C0 for Objectives.ForceObjectiveComplete / ForcePointsObjectiveComplete (82C61838 / 82C61888). The post
and the subscription (827A96F8) use the same bus port, and the handler looks at no player or group, so a pro's
completed row counts too.

Ours calls `screen_looks::post` where a host already mirrors that message: free skate activities, films / follow the
leader / photos, Hall of Meat and tutorials on `Event::Completed` of the objective group; own the spot when a banked
line completes the spot row (enough points or not); 1-Ups on each counted line of the runner, player or pro (its
`1up_sequence_anywhere` row, reset after each line); a demo contest (demo_indu_01) once per round when the player's score
reaches DemoTargetScore, where UpdateScore calls ForceObjectiveComplete [data: setup_code fn1 @776-808]. Street and vert
contests start none: only Best_Line rounds make line objectives and no disc round uses that variant.

Four races have an objective row, mainly for its respawn hints ("Race objectives" below). Only race_indu_01's can
complete in play, and not by finishing the race: the player has to ride through the finish volume earlier in the heat.
race_indu_03 tests the same volume, which is not in its own hull, and the race_dwtn_02 and race_univ_04 conditions are
always false. The finish's ForceObjectiveComplete is for Follow Me races only, and every disc race is RaceType 0.

cMsgChallengeSuccess (2A855F1B) and cMsgChallengeFailed (CFCC4109) have no poster in the code besides their generic
reflection posters and Lua constructors, and no exported challenge graph or world script names either, so nothing
starts those looks. A scan of every unpacked entry of the disc's .big archives (2026-12-30; the world district, proxy, create-a-character, marquee and park asset archives left out, audio\music\overlays.big not readable) finds neither id nor name, while the same scan finds cMsgObjectiveComplete in 16 challenge graphs of db.big.

## Race objectives (2026-12-30)

Problem: four career races have an objective row, and the races export dropped them. The completion condition matters
little; the rows' hints are what a player notices: they put the player back on the course after a bail or a landing in
a gap or behind a barrier, and show two tips.

Rows [data, main challenge bank, all 14 race rows]:

| race | condition | hints |
|---|---|---|
| race_dwtn_02 | always false | 2 respawns (gaps 1 and 2) |
| race_indu_01 | inside race_indu_01_spotvolume_08 | 6 respawns, 1 offline tip (jostling) |
| race_indu_03 | inside race_indu_01_spotvolume_08 | 2 respawns, one of them with the off path tip |
| race_univ_04 | always false | 1 respawn |

race_indu_02 has an empty list, the other rows none. Every row is tested on the group tick only (trigger byte 12), is
active from the start, is not shown in the HUD and has no failure rows. ObjectiveFlow is (0, 1). No race row lists the
points objective (the master row) and races have no objective groups, so there is no master row with requirement 0 here.

race_shared [data]: setup_code@474-497 makes the group when `C.Objectives.Count > 0` and turns evaluation off;
run_heat's stateenter@199-207 turns it on; run_heat's triggerentercollision@285-300 turns it off at the local player's
finish; outro_nis.hudretry@65-72 and global.restartchallenge@44-57 reset the rows; cleanup_challenge@22-29 deletes the
group. When the time runs out evaluation stays on. No state handles objectivecomplete or allobjectivecomplete, so a
completed row gives no reward, stat, speech or DPO: it starts the success look and its hints stop.

race_indu_01_spotvolume_08 is race_indu_01's last split, the finish. The finish crossing does not complete the row
[code]:
- Simulation tick 8285A3C0 calls the challenge system's update 825523E0 at 8285A4F0. It runs ActivityManager_UpdateAll
  82BD0E98, which calls slot +0x50 of every listener. For the objectives manager (vtable 82324518) that is 82C714A8:
  the group tick 82C6F998 when the group's byte +0x44 is set.
- The trigger groups update after it in the same tick (the loop at 8285A510, slot +0x2C = 82DD70E8). IsInVolume
  (82C75148) reads the groups' inside sets, so this step's tick saw the player still outside.
- The trigger message is only queued (82B938D8). GameSession_Update 826D78B0 drains before it steps (826D78E8,
  8285C968), and the Lua bridge handler runs the graph's scripts at once (82D04D48, 82D05D38). SetEvaluationStatus
  82C61500 -> 82C6CF90 clears byte +0x44 before the next group tick.

So the row completes only when the player is in that volume earlier in the heat, while other splits are still open.
race_indu_03's own hull has no such volume (it is in race_indu_01's hull only), and a race loads its own hull, so that
row never completes.

Change: `challenges.py` exports `objectives`, `objective_flow`, `objective_volumes` and `locators` per race, in the
films' and tutorials' shape. A volume that is not in the race's own hull is left out. `race_host.rs`: `RaceObjectives`
holds the group and is evaluated by the system `objectives`, which runs between the presentation tick and the point
where an untaken teleport request is dropped. A completed row posts the success look once. A hint plays its
presentation; its TeleportLocalPlayer moves the player to the exported locator, and the event ends when the move does.
The finish turns evaluation off before the crossed volume is tested, as above. RaceReset (start and retry) resets the
rows. An export from before the change has no rows and plays as before.

Mods: rows, conditions, volumes and locators are data in challenges.json; nothing is fixed in code.

Setup: `challenges.py` is in the maps fingerprint, so the rows arrive with the next Refresh Game Files.

Tests: test_challenges `test_called_volumes_are_found_in_conditions_and_hints_and_left_out_without_a_shape`; race_host
`a_race_objective_runs_only_in_the_heat_and_completes_once`, `the_finish_crossing_does_not_complete_the_row`,
`a_volume_from_another_hull_never_completes_the_row`, `a_respawn_hint_fires_in_its_barrier_until_the_row_is_complete`,
`an_older_export_has_no_race_objectives`.

Disc check (disc only, no DLC, old and new `challenges.py` side by side): every other output is equal, the 10 races are
equal without the new fields, the four rows come out with 2 / 7 / 2 / 1 hints and every respawn locator resolves.

Not checked:
- In game: none of the respawns has been seen in play yet.
- Whether retail puts the player on the board after the respawn (82D54C90's argument): ours does, as the tutorials do.
- A tip still showing when the race ends: ours clears the HUD with the race; what retail does was not read.
- race_dwtn_02's hint volume with the id 2c70170600250a02 is not in its hull; ours never sees it entered.

## World scripts (2026-12-29)

Problem: some challenges start a world script (`WorldScriptCommand(guid, "start")` in an intro event: hom_dwtn_05_sp,
hom_dwtn_09_sp, hom_indu_02 / 04 / 06 / 07 / 08). The script spawns the scene (peds at named spawn points, a parked
vehicle) and hands the challenge its handles through shared vars (`WorldScripting.GetSharedVars`). Without it those
rows cannot complete. Research b1192 (re-checked the volume guids in missions_volumes.txt:519 / 525, the stub at
`skate-core/src/presentation.rs:25` and the one-global rule at `graph_vm/chunk.rs:130`).

What retail has [data]: a second state graph system in `data/db/skatercollections`: 11 `worldscripting_definition`
rows (folders challenges > main > hall_of_meats / tutorials, scripts hom_dwtn_05, hom_dwtn_09, hom_indu_01..03,
skate_school, test), 23 `worldscripting_stategraph` rows (`<definition>/<event>` plus `default` with initial /
execute / complete), states and 28 handler rows whose Lua 5.1 chunks sit in the vault's .bin (same format as the
challenge chunks). Each chunk defines `h_<hex>`, the hash64 of its handler row path. The references are
`ClassRefSpec` arrays (items = key, 0) and the states keep their handlers in field 0x2CCC81EDC5EC2AAA. The guid a
challenge passes is a hull volume id (e.g. 0x2C7017060022199B = `hom_dwtn_09_WS_volume_1`).

Export (`tools/asset_pipeline/world_scripts.py`, step 1 of the b1192 plan): reads the disc's skatercollections
vault and writes `assets/private/world_scripts/`: `<definition>/<event>.json` + `.chunks` per graph (the
challenge graph format, through `challenge_graphs.graph` with the worldscripting classes) and `index.json` with
the graphs and the definitions (parent, graphs). Every handler's chunk must define its row's `h_` global, and every
definition's graphs must exist, else the export fails. On the disc: 11 definitions, 23 graphs, 72 handler chunks
(each graph also lists the default graph's shared initial / complete states). Tests: `test_world_scripts` (3).

VM (step 2): `Graph::load_world` (`graph_vm/runner.rs`) loads a world graph over `default`; its handlers get 5
arguments: r0 the definition provider, r1 the message (hom_dwtn_05 reads `M.EventId` and `M.TimerID`), r2 a table of
the running graph's own that its handlers share (hom_dwtn_05's stateenter stores `StartNewCarGroup` and
`kSpawnPeriod` there and its timerexpired reads them back; ours makes a new one each time a command starts the graph
and keeps it in the VM snapshot [data: the handlers' reads and writes; the lifetime is inferred]), r3 the instance's
vars, r4 nil (no disc chunk reads it). Before the 2026-12-29 refresh brought the real export, r1 and r2 were nil and
hom_dwtn_05's start failed on its first line (the data test caught it). And the helper closures a chunk's main defines besides its `h_` global
(`Chunk::handler_and_globals`) become globals before each handler call (no disc chunk defines one: the data test lists none). `table.foreach` joined the library (array
part in order, then the hash part in our key order; retail's node order is not reproduced). The game's
`GraphLibrary::load_world` reads `world_scripts/` (format `skate3rust.world-scripts`).

Places [data, b1193, read both hulls]: a definition's hull in missions.big (same name) holds its instance
(0xEB0029: volume guid, transform, box, its start / stop graphs, parameters such as hom_indu_02's `Model.Spline` =
the 0xEB0004 spline record key `0B921A4580006B1E`), the named locators the scripts place peds at (0xEB0009:
`hom_dwtn_09_spawnpoint_*`, `hom_indu_02_ws_pedgather_01..09`) and the splines (raw 0x90-byte segments, evaluator
82D01D88 not ported). Setup writes them into `world_scripts/index.json` (`instances`, `locators`, `splines`); the
disc has 3 instances (hom_dwtn_05, hom_dwtn_09, hom_indu_02), 51 locators, 2 splines. A 0xEB0004 record is a container (b1206 [data]): u16 1, u16 spline count, u32
total segments, u32 entry table (0x10), u32 segment data; one 32-byte entry per spline (key, guid, a word, its first and
last segment offsets, inclusive, a word), the splines back to back. hom_dwtn_05's record holds its four splines (36, 36,
27, 27 segments), hom_indu_02's one (2); the export splits each container into its splines and fails on entries that do
not cover the record's segments in order. Open: the second word of each graph entry; the instance's +0xA0 word; the
code that fills the spline map at mgr+0x28.

Instances (step 3): `skate-core/src/challenges/world_scripts.rs` `WorldScripts::command(guid, name)` runs the
instance's `<definition>/oncommand_<name>` graph from `initial` on the instance's own runner, so the vars table and
what the start graph spawned stay for the stop graph; `drop_owner` ends a challenge's instances. NOT RETAIL YET:
the command is matched to the graph by name (retail compares a hash in 82D03050, not read). Mod reach: instances,
locators and splines come from `index.json`; a later folder (a mod's) adds or replaces them by key (retail keeps the
first locator registered).

Commands (step 4): the presentation events WorldScriptCommand / ...AndWait (`presentation_run.rs`
`WorldScriptHandler`: arg 1 the guid as signed decimal, arg 2 the command) queue the command;
`world_script_runtime.rs` loads `world_scripts/` once and runs it. The exported intros send `start` to all three
instances (hall_of_meats 4, 8, 10 to 15). AndWait finishes when the command's graph enters the state `complete`
(`world_scripts::COMPLETE_STATE`; research b1203, verified the compare in ChangeState 82D05980 against the
hash at 830C6070 [code]): 82D03050 hands the waiter to the graph as a callback, and ChangeState calls it only on that
state, so a command whose graph never gets there (an unknown command, or hom_dwtn_05's start, which only changes to
`execute`) never finishes its AndWait. cMsgWorldScriptCommandComplete is a separate Lua message, not on this path.
No exported row uses the AndWait form (all 7 are plain WorldScriptCommand), so this only reaches mods. NOT RETAIL
YET: re-sending a command while its graph runs drops the earlier AndWait in retail (82D05250); here both finish
together. No exported row sends `stop`; at challenge end the instance is dropped without one (below; who sends stop
in retail is not read).

Bindings (step 5, research b1194, checked the spline math in 82D01D88 and the call strings in the chunks):
`skate-core/src/challenges/world_bindings.rs`. Location.GetTransform looks the name up in the exported locators;
Spline.GetTransform(key, d percent clamped at 100, forward) evaluates the cubic segment (A t^3 + B t^2 + C t + D, forward
from the derivative, rows up x forward, forward x right, forward, position); Pedestrian / Vehicle.Spawn(model, transform)
return a `uint64_tMetaTable` handle and queue a spawn request, Unspawn and Pedestrian.ShowVI queue theirs. Handler
param 0 is a table from the instance parameters (`p0.Model.Spline[1]` = the spline key handle). Transforms are opaque
(retail: an 80-byte userdata with no metatable, never read by a disc chunk). The segment's t is the distance into it
x 0.01 (820D71E8 = 0x3C23D70A, dumped 2026-12-29; 82D01D88: width 100 / n with n = (end - begin) / 144 from 828A7988,
index floor(d / width), t = (d - index x width) x 0.01, read 2026-12-29 [code]), so t runs 0 to 1/n per segment even
though the disc's segments join at t = 1; ported as read (`SPLINE_T_SCALE`); at 100 % retail's index is n (one past the
list), ours stays on the last segment. Every disc call but hom_dwtn_05's passes d = 0. A missing locator gives identity at the origin, as retail: GetTransform 828A9D80 falls back to
locsys + 0xD0E0, which the locator system's setup 829108F0 fills from the identity rows 82139A10 / 20 / 30 and a zero
fourth row (vspltisw 0), read 2026-12-29 [code] (ours keeps w = 1 in that row; the spawns read x, y, z only;
whether later code rewrites the fallback is not checked). NOT RETAIL YET: handles count up from 1 (retail: the params block pointer). Param 0's arrays (2026-12-29, research b1206): a parameter item is (u64 value, u16 type, s16 index, name), index 0xFFFF a
scalar, else its slot in an array of the same-name items that follow; 82D00E28 builds each array as a table with every
element at its own index and `Count`, 82D00D00 pushes the value by type (0 boolean, 1 number, 2 uint64, 3 string).
hom_dwtn_05's `Model.Spline` is four items (slots 1..4: 2EA1A12AF084516C, 7AD59C74A660D18D, 89175E880D82FBB6,
85FB40635F22593F). Ours: the export keeps array items as a list (`world_scripts.py`), `world_bindings::provider` builds
the same table (test `provider_builds_arrays_at_their_slots_with_a_count_and_scalars_as_fields`). 82D00D00
reads the value's high word (big-endian `lwz 0`) for types 0, 1 and 3: a boolean is word != 0, a number the word as a
signed int (`extsw` / `fcfid`), a string a pointer (null gives nil) [code, read 2026-12-29]; type 2 pushes the
whole u64. Ours ports 0, 1 and 2 (a mod's instance can carry numbers). NOT RETAIL YET: type 3 (the pointer is fixed
up at load; no disc instance has a string, so where the file keeps it is not known).

Checked (2026-12-29, data test `exported_world_scripts_load` with SKATE3_WORLD_SCRIPTS): all 23 graphs load;
hom_dwtn_09's start runs to `complete` with no errors and asks for four `female_granny_2` peds at the reporter and
cameraman locators and an `suv01` at the minivan locator (positions equal to the disc locators), plus an
`arrow_medium` / `blue` indicator on the reporter.

Placed peds: a Pedestrian.Spawn becomes a living world spawn record with `SpawnChoice::Placed { entity, owner }`
(the `livingworld_entities` row and the instance guid), built by the ped system from that entity's look; it stays out
of the census roster, its caps and its culling (`LivingWorld::spawn_placed` / `despawn_placed` / `despawn_owner`,
cleared by a world reset), and the wire format carries it for a future client. Heading = the yaw of the transform's
forward row.

GetAvailableModel (research b1197, checked the hashes, the list sizes and the constructor's zero loop in
828A5590): the `livingworld_entities` rows whose parent chain reaches "regular" (peds, 64 rows) or "vehicles" (cars,
26 rows) at any depth, kept when the model is resident; a counter steps first (wrapping after 7) and indexes an
8-entry table. The constructor zeroes the table, and every world step refills it: 828A80F8 (called by the step
82859E70) resets the counter and stores 8 draws of the world RNG (slot 2 of Simulation +12 = 8285C540 -> 82970628)
for the ped manager, then the same for the car manager (research b1199, checked the refill loop, the reset to 0,
the caller and slot 2) [code]. So calls 1 to 8 in one step take 8 separate random rows (calls 9 and 10 reuse the
draws of 1 and 2); a crowd of placed peds mixes models. Ours: `PickTable` per manager in `ScriptState`
(`world_bindings.rs`), refilled every frame by the runtime from a generator derived from the living world's session
seed (retail's world RNG starts from a fixed block and is shared with every other system, so its exact sequence is not
matched; the outcome, uniform picks, is). Lists built from the exported tables (`world_script_runtime::available`; a
model with a recipe stands in for resident). NOT RETAIL YET: rows in key order (retail: the attrib collection order,
not read).

Placed ped behavior (research b1195, checked 826AD750 / 826AD770 / 826A8B88 and Spawn's speed write): retail
keeps the census graph; Pedestrian.xml's Wander > WanderMode has a WorldScripting state (condition IsWorldScripting =
the brain's +0xCD0 bit 0x04, which Spawn sets with DisableGreet bit 0x02) whose behavior turns navigation on and sets
the goal to the spawn point at the ped's speed, and Spawn sets that speed to 0.0 (constant 82165A10). So a spawned ped
stands on its point facing the spawn heading, and every reaction (scatter, collisions, honking, zombie follow) still
applies. Ours: placed peds take the stand path after reactions (`peds.rs`, `PLACED_CATEGORY`).

NOT RETAIL YET / open: a displaced placed ped stays where the reaction left it (retail: speed 0.0, whether it drifts
back is not read); Pedestrian.MoveToLocation (no disc world script calls it) is not ported, while Spline.AttachPedestrian is (below); DisableGreet has no reader in the
graph (other readers not searched);
when the challenge ends (`Challenges.run` or the Hall of Meat run goes away) the instances owned by "challenge" are
dropped without a stop command and their placed peds removed (who sends stop in retail is not read);
Vehicle.DetachFromSpline (used only by the test graph; its native is not read) returns nil.
Pedestrian.ShowVI / Vehicle.ShowVI(handle, indicator, color, value) (peds 828A5BA0, cars 828A4EC8 the same shape; main
read 2026-12-29 [code]): the
native hashes the indicator and color names, keeps the value at record +24, names the entry from a counter and stores
its id at record +20, reads the target's transform and registers a visual indicator (82D4F0B0, the challenge
indicators' pool; it copies the 64-byte matrix into the entry, color -1 = "default"); the record's removal takes it
out (82D4F220, from 828A5D48 / 828A9218 / 828A98B0). The manager has no other call into the indicator system, so the
icon stays where the target was when shown. Ours: the runtime records each spawn's transform and puts a placement
(the `ribbon_indicator` key, the color as a `ribbon_spline_colour` row) in `visual_indicators::ScriptIndicators`,
drawn by the indicator sync like teleporter and race icons, even when the row's Enabled is 0 (`arrow_medium` is):
82D4F0B0 sets the entry's byte +88 to 1 and the draw list keeps entries whose +88 is 1 (82D4F8A8, read
2026-12-29 [code]), as race gates do; gone with the target's Unspawn or the challenge's end.
hom_indu_01 (a looping car) and hom_indu_03 (six looping peds) show `arrow_medium` `green` right after the spawn,
before the spline starts, so the spawn transform is the pose at the call. The value lifts the icon by that many
meters (828A5A90, 828A4E10; all graphs pass none, 0). Dmo.Spawn(name, transform)
/ Dmo.Unspawn(handle) (828A65F0 / 828A6918, read 2026-12-29: Spawn hashes the name and asks the DMO system for the
prop at the transform, Unspawn has it removed and frees the record [code]) place a library prop by name
(`object_dropper::place_prop`, outside the dropper's limit and list) and remove it; the challenge's end removes them
all (`world_script_runtime.rs` `apply_dmos`). The tutorials graph places pylon_dmo x2 and construction_barrier_dmo at
its three `*_DMO_*` locators. The name is a `dmo_models` row (tables.json); its model field (0x73061AB91FDAE615) is the
prop's arena id, and the dropper catalog item with that arena is the template placed (`pylon_dmo` ->
ag_DMO_glbl_Pylon, `construction_barrier_dmo` -> ab_DMO_GLBL_ConstructionBarrier [data]); a catalog item name works
too (mods). A row whose model is no dropper item is logged and skipped. No script on the disc is affected (checked
2026-12-30, 1027 exported chunks of 41 challenge graphs and 23 world script graphs, packs' challenge graphs included):
only `tutorials/oncommand_spawndmos` calls Dmo.Spawn, with the two names above, and both have an item. 225 of the 285
rows have none: 10 carry no model (`default`, `objects`, `terrain*`, `smackables`) and none of the other 215 is placed
on an exported map, so this limits mods only (a mod names one of the other 60 rows or any of the 141 catalog items).
Retail's create (826B8830 [code]) does not load a model: it returns nothing unless the factory is enabled (+0xA8 bit
0x80), the `dynamicobjects` record resolves (8254ED30), the model id is set and already in the living world model
registry (+0xF4F0, 82BFDA58; `LWDynamicObjectModel` entries made by 82BFDD08 when an asset registers), and the DMO
pool holds fewer than 49. Dmo.Spawn then keeps an empty handle, as ours does. NOT RETAIL YET: the 49 limit. Retail's
pool is one count of map props, hand props and script props; ours are separate (doc 27), so a sum over them would
refuse props where retail had already evicted one. Which models are registered on which map: not checked.
Spline.DetachVehicle / DetachPedestrian take the attach handle (hom_dwtn_05 keeps them in `splines[eventID]`) and
drop that follower and its distance events (828A7898 -> 828A7750 [code], read 2026-12-29); nothing moves the
object after that, so a car stays where it stopped and a ped keeps its last goal (`ScriptState::detach`); Spline.AttachVehicle / AttachPedestrian / Start /
AddDistanceEvent run the follower below (it moves script cars; a placed ped walks to its follower point, `ScriptPedGoals`
in `living_world/peds.rs`, and the point waits while the ped is over 2.5 m behind; its distance events
reach the instance's splinedistanceevent handler, message 0xB0B425B8 = the exported handler id). ChallengeTimer
in world scripts (only hom_dwtn_05: a 2.5 s countdown that spawns the next group of four cars and resets itself):
AddCountdownTimer / ResetCountdownTimer / RemoveCountdownTimer on the challenge timer rules (60 Hz ticks, expiry on
update N + 1, and a reset revives a countdown until the update after it expired, 82D5C5C0, b958), owned by the
instance (`ScriptState::timers`, dropped with it), expiring as timerexpired 0x69572ED6 with `TimerID`. The requests
of these handlers and of splinedistanceevent (the cars' Unspawn at the path end, the next group's spawns) are now
carried out; before, the follower step dropped them. Script cars
(`ScriptCar` in `living_world/vehicles.rs`): Vehicle.Spawn places the catalog entity's car at the transform, drawn,
heard and hit like traffic but never in the lane follower; its spline follower sets its pose each step. Its colors are
drawn like every retail car's (the one vehicle factory 82C3CB30: a draw mod the secondary count, then a draw mod the
chassis count; research b1200, checked the two draws and stores) from the record's seed (`script_car`). NOT
RETAIL YET: no smoothing between steps. A ped
on a spline walks at its mover speed as retail sets it (b1196): AttachPedestrian makes the path start its goal at
2.0 m/s, Start sets the walk speed to |speed| / 3.6 m/s and runs the point at twice the script speed, so it leads the
ped and waits whenever the ped is over 2.5 m behind (constants dumped from the image 2026-12-29: 0x82060C50 = 2.0,
0x822F88AC = 1/3.6, 0x8223869C = 2.5 [code + image]; `world_bindings.rs` `Attached::ped_speed`, `Tick::ped_goals`;
the walk speed picks the ped's speed row like any mover speed, `peds.rs`). Research b1196 (main
checked the 1/60 s step constant in 82D01588) has the port: a car on a spline is moved kinematically each update (no
lane or drive physics), Start's speed is km/h (x 1/3.6), the step is speed x 1/60 s in meters along the curve with t
0..1 per segment, StopAtEnd / Looping / Oscillate, distance events fire on crossing (payload: the event id only), and
a ped follows the spline point as its mover goal. Its spline count note (GetTransform divides by bytes / 144, Attach
by (bytes + 144) / 144) may explain the 0.01 scale; not checked. The follower itself is ported engine-free (`skate-core
challenges/spline_follow.rs`: Attach / Start / step / end modes / distance events, with unit tests); wired to the bindings
at a fixed 1/60 s step; it moves script cars and leads placed peds. StepFollower's details (research b1204; main
re-read the not-moving / held return before the +24 store and the constants 82165A10 = 0.0, 8231A844 = 1.0 [code]):
the step's secant runs from the stored position; past a segment end that is not the last (and after an Oscillate
turn) t restarts at the boundary (0.0 forward, 1.0 backward) and one more secant step spends the rest,
t = t0 + dt x (step - |old position - P(t0)|) / |P(t0 + dt) - P(t0)|, dt = t - t0 (skipped on a Looping wrap and
StopAtEnd); held or stopped it returns before the distance window moves, so fired events stay armed. The distance's
floor(x + 0.5) roundings act on whole numbers only (no change). UpdateFollowers runs once per world step (828A80F8 from
82859E70 on flags bit 0, b1204 [code]); the 60 Hz rate is doc 26b's world step trace. Ours keeps a zero-length guard
retail lacks. Like retail's bit 0, our 1/60 s accumulator takes no time while the pause manager holds the world
(`pause_man::world_steps`: PauseSim, NIS and the other world pause modes) or the menu pauses the clock. Hall of Meat rows stay unit-test only.

## The pause menu in a challenge

While a challenge runs, the pause menu is retail's mode 3 (`SinglePlayerChallenge`, vtable 82303D2C, chosen by 8261B1F0
ahead of the career, free skate and park pages) [code]. Code: `crates/skate-game/src/challenge_menu.rs`.

| Tab | Rows |
|---|---|
| Single Player | Restart Challenge, View Objectives, Quit Challenge |
| Create | Replay Editor |
| Learn | Trick Guide |
| Options | Game Settings, Sign In |

- **Restart Challenge** shows for every type but own the spot (8261F790). It asks first (popup 268, No is first). Yes
  closes the menu and posts restartchallenge (8261D600). A contest starts over from round 1, with a 0.1 s fade out.
- **View Objectives** shows for films, photos, follow the leader, Hall of Meat and the activities (field
  4C807B9C7F6C6F47). It opens [View Objectives](#view-objectives-fe-70).
- **Quit Challenge** always shows. It asks first (popup 214, No is first). Yes posts abandonchallenge (8261D530).

The tables 822059D4 and 822059F8 name the tabs and the fixed rows [data]. The exported menu tables do not carry this
page, because its first tab is built at run time; the engine adds it when they don't. NOT RETAIL YET: 8261F6B8 also
grays the three rows while the challenge's script has no current state.

Mods: the page is a menu mode like the others, so the menu calls (add, hide, move, handlers) work on it with the mode
key `SinglePlayerChallenge`. The menu facts are `challenge_restart` and `challenge_objectives`.

Tests: `challenge_menu::tests`, `the_pause_menus_restart_begins_the_contest_again`.

### View Objectives (FE 70)

Code: `crates/skate-game/src/challenge_objectives_screen.rs`. The row opens retail's own screen
(`challenge/challenge_objectives`, vtable 82302530): the challenge's title, its goals with a check or a bullet, the
board sales for owning and killing it, and Back. B plays the back sound and returns to the pause menu (8260AF60). When
the movie has loaded the screen posts state 1 (825EC800), which puts `controls/challenge_info` in mode 7 [code + data].

| Native | Answer | Retail |
|---|---|---|
| `Mission.GetTitle` | the running challenge's title | 825BBFA8 |
| `Mission.GetCurrentChallengeObjectives` | [owned goals, killed it goals, owned board sales, killed board sales]; goals = [count, text, done, ...] | 825BF358 |
| `Mission.IsCurrentChallengeKillable` | the row has a killed it group | 825BF220, 827CDA70 |
| `Mission.IsCurrentChallengeOwned`, `IsCurrentChallengeKilled` | the saved result is owned, is killed | 825BF100, 825BF190 |
| `Mission.IsCurrentChallengeOwnedReplay` | 1 when "kill it" was picked on the Challenge Map, else 0 | 825BF290 |

- The goals are the live group's, with the text the objective HUD shows (82C726E8). A goal is done in state 8.
- A row without a killed it group shows one panel. With one, both show; a killed challenge replayed from the map for
  "kill it" shows the killed it panel alone [data].
- Which goals are listed: the rule below, the same one the objective HUD uses.

Mods: a handler on `ChallengeObjectives` replaces the screen, and a mod challenge's rows and texts show like retail's.

Tests: `challenge_objectives_screen::tests` (`the_disc_movie_shows_the_goals` needs `SKATE3_ASSET_ROOT`).

### Which goals are listed

One rule (82C6D5E8) picks the goals for the objective HUD (82664CC8, at most 4 rows) and for the View Objectives page
(825BF358, each side) [code]. Code: `objectives::Listing`, `DataObjectives::listed`, `ftl_host::group_rows`.

- A goal needs DisplayInHUD and must not be the points goal (the group's master row).
- It is listed when its state is in the row's state mask, or in the linger mask while its last change still lingers.
- A real state change lingers for 60 group updates (82C73FC8 sets objective +0x4FC, 82C75D30 takes one off at the end of
  each update 82C6F998). The challenge timers, which count 60 ticks per second, sit in the same slot of their
  manager's table (+0x28), so 60 updates are taken as one second; the rate was not measured. The count stands still while the
  group is not evaluated.
- While any shown goal lingers, a row without "keep open" also hides its armed and active goals.

| Params field | Export | No row has it | Disc `default` row |
|---|---|---|---|
| 2837E2DD59106C10, states | `objective_states` | all | not set |
| 291D6D1B65AEFFD2, linger states | `objective_linger_states` | all | 0 |
| E82A28BE11734CFA, keep open | `objective_keep_open` | false | true |

The disc's values with their parents' [data] (bits: inactive 1, armed 2, active 4, complete 8, failed 0x10):

| Rows | States | Linger | Keep open | What it does |
|---|---|---|---|---|
| films, photos, follow the leader | 0x1E | 0x1E | yes | all but inactive goals, always |
| `film_indu_02`, Hall of Meat (the 26 single player rows) | 0x16 | 0x1E | yes | a finished goal stays one second, then leaves |
| trick list activities | 0x06 | 0x08 | yes | the same; failed goals are not listed |
| own the spot | 0x1E | 0 | yes | all but inactive goals |
| lessons `tut_sksc_01`, 03, 04, 07, 10 and others | 0x0E | 0x0E | no | a change hides the open goals for a second |
| `tut_skpk_01`, `tut_skpk_02` | 0x0E | 0x0F | no | the same, a goal turned inactive shows for that second |
| `tut_sksc_02`, 05, 06, 08, 09, 11, 12 | 0x06 | 0x0E | no | a finished goal shows alone for a second, then leaves |
| `otl_indu_01_gap_02` | all | 0x18 | yes | every goal |
| the rest | all | 0 | yes | every goal |

- A lesson's list is empty for the first second after its goals open, since an opened goal lingers and is open itself.
- An export without the fields uses the disc's `default` row; Refresh Game Files adds them.
- Mods: the three fields and `objective_linger_updates` (60) are plain values of a challenge row.
- Own the spot's HUD row is still built by hand (`challenges.rs`) and does not use the rule.
- Not seen in game yet. The packs' rows were not read.

Tests: `a_list_shows_its_states_and_what_lingers`, `a_lingering_goal_hides_the_open_ones_unless_they_are_kept`,
`a_state_change_lingers_for_60_group_updates`, `a_rows_list_values_reach_its_groups_and_an_older_export_lists_everything`,
`test_objective_listing_reads_the_rows_masks_and_retails_defaults`.

## Contest round start

2026-12-31. contest_shared's `setup_round`, read from its chunks:

1. The entry places every competitor and loads the round's hulls. When both are in, `LoadDelayTimerID` runs 0.5 s
   (`skaterteleportcomplete`, `additionalhullloadcomplete`).
2. Its end starts `RoundIntroPresentationGroups[CurRoundNum]`: the `ContestRounds` row's own `IntroPresentationEvents`.
3. The group's end fades in over 1.0 s, closes the loading screen and starts `PostNISTimerID`, 1.5 s.
4. That timer's end goes to the countdown.

`run_round`'s entry then starts the row's `RoundPresentationEvents`. A SoloRun's next attempt skips all of it
(`teleporttransitionfinished` goes straight to the countdown).

Ours: `RoundWait` in `contest_host.rs` holds the commands after the placement; the run's own timers wait with it. The
screen goes dark at the placement where retail still shows its loading screen. The rows' events are exported per round
as `presentation.intro` / `presentation.start`; an export without them has the timers and no group.

**The flyovers.** 65 of the disc's 66 contest rounds have an intro group, each with one `NIS`: a camera scene over the
round's course (`street_dwtn_01_r1` .. `_r3`, `maloof_street_r1`, `monster_r1`; street_dtwn_01 uses street_dwtn_02's,
street_dwtn_04 `TestFlythrough1`). They have no actors and one camera take, 3 to 22 s. `nis_player.rs` plays a scene
without an actor's clip when it has a take (before, it ended at once). Three University contests also show a callout
after it (`ShowTutorialCalloutHUD`). No round has `RoundPresentationEvents`. A mod can start any of them by name
through its presentation events (`NIS`).

Seen in game (street_dwtn_01 round 1): the flyover plays 16.67 s, the round is set up 1.5 s after it, the countdown
runs 3 s; A skips the flyover; round 2 plays its own. Test: `the_installed_round_flyovers_have_a_camera` (installed data).

**Every other challenge kind.** The challenge rows name 186 scenes; 150 are a camera without actors and ended at once
before this change: contest rounds, film, photo and Hall of Meat intros, lot sign-ups, one ups, park lessons
(`the_installed_challenges_scenes_all_play`). Seen in game: film_dwtn_01, photo_dwtn_01, otl_dwtn_01's first activity,
1up_bbpk_01. Six names are not in the scene table: four DLC lots (`DLC_DWay_otl_dwmc_01`, `_02`,
`DLC_Maloof_otl_mmcn_01`, `_02`), `Otl_artg_01` and the row text "No NIS scenes from Rosetta loaded".

## Round fades

2026-12-30. The challenge scripts start screen fades with `Effects.StartEffect(FadeOut / FadeIn, seconds)`; retail draws no
overlay for them, the amount drives the grade and the audio. Every call in the exported graphs (read from the chunks):

| Graph | State | Fade |
|---|---|---|
| 1up | setup_run entry / timer | out 0.5 s, in 0.5 s |
| 1up | round_highlight entry | out 0.3 s |
| contest_shared | setup_round, its presentation done ([round start](#contest-round-start)) | in 1.0 s |
| contest_shared | cleanup_round entry (another round follows) | out 0.3 s |
| contest_shared | restartchallenge | out 0.1 s |
| tutorials | challenge_running entry (no reposition) | in 0.25 s |

- One-Up steps its own fade and hands the amount over (`Presenter::set_graph_fade`). Contests and lessons start theirs on
  the presenter's fade object (`Presenter::start_fade`).
- Contests: the host starts the fade in with the round's placement (after the course is loaded) and the fade out when the
  run enters cleanup_round, on the port and on the script. A SoloRun's next run does not fade.
- NOT RETAIL YET: the 0.1 s fade out of a restart (ours restarts at once, then fades in).
- Not seen in game yet.
