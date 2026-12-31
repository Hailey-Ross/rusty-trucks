"""Challenges per map from retail data (USER-ASKS 498; research b826, b834, b835; doc 42).

A retail challenge is a row of the challenge bank (`data/db/challengebanks/main`, class challenge_global_data) that
inherits its family's defaults through its parent chain (`ots_dwtn_01` < `own_the_spots`). Per challenge:
- the bank row: OTSTriggerBoundary (the challenge boundary volume), ObjectivesOwned / ObjectivesKilledIt (RefSpecs to
  challenge_objectives_group rows whose PointRequirement is the owned it / killed it score), title and description ids;
- the local data vault (`data/db/challenge_local_data/<key>`): OTSScoringBoundary (the spot) and StartLocation; its
  row (class challenge parameters) inherits from the framework vault (`data/db/challenge_local_data_framework`,
  family row, then `default`): OutOfBoundsTime, the owned it / killed it banner times and the return to area
  message id (research b847);
- the hull (`data/content/missions/<key>/`): the volumes and the start locator (0x00EB0009 records, research b835).
Only the families in FAMILIES are exported. A challenge whose volumes or start do not resolve is left out and
reported. Output: assets/private/challenges.json.
"""
import json
import os
import re
import struct
import sys
from pathlib import Path, PureWindowsPath

from .teleporters import _sources, parse_trigger, LOCAL, BANKS, MISSIONS
from .teleports import cstring, label_of, location_records, locator_slots
from .vlt import hash64

FORMAT = 'skate3rust.challenges'
ANNOUNCER_FIELD = 'Hash_4F16BE5B61BCC625'
# The line a cutscene of this challenge asks for as (0, 7257) (audio system +936, 82488330): eight contests set it.
ANNOUNCER_LINE_FIELD = 'Hash_E217420CB92B15D8'
NO_ANNOUNCER = 104
VERSION = 1
FAMILIES = ('own_the_spots',)
CHALLENGE = 'Hash_A4F35B159D7432B5'  # challenge_global_data
GROUP = 'Hash_3CDBD8935AB90C06'      # challenge_objectives_group


def _field(name):
    return 'Hash_%016X' % hash64(name)


SKATER_COLLECTIONS = 'data/db/skatercollections'
TRIGGER_BOUNDARY = _field('OTSTriggerBoundary')
HIGHLIGHT = _field('HighlightDefinition')
OUTRO_NIS = _field('OutroNIS')                      # contest_shared end_options.stateenter@659 (b1078)
HEAT_OUTRO_NIS = _field('NISOutroDefinition')       # race_shared outro_nis.stateenter@19 (b1078)
AUTO_HIGHLIGHT = _field('AllowAutoHighlightTiming')  # objectives_shared objectivecomplete@240 / 260 (useAutoTime)
SCORING_BOUNDARY = _field('OTSScoringBoundary')
START = _field('StartLocation')
OWNED = _field('ObjectivesOwned')
KILLED = _field('ObjectivesKilledIt')
TRACK_UNIQUE_TRICK_GROUP = _field('TrackUniqueTrickGroup')
POINTS = _field('PointRequirement')
OBJECTIVES = _field('Objectives')
# Failure conditions (research b938 / b940): FailureObjectivesWithEvents rows (each a Lua predicate plus its own
# PresentationEvents, played when it fires); EvaluateFailureBeforeCompletionObjectives orders the checks.
FAILURES_WITH_EVENTS = 'Hash_B69AF085F7A6D275'
PRESENTATION_EVENTS = 'Hash_BD96B775B855E129'
SIGN_UP_EVENTS = 'Hash_96A46E5F831631C6'   # the scene of the first sign-up (8255CCB0, b872 section 5)
# The rows that share one seen mark for that scene (8255CAA8).
SIGN_UP_SEEN = {'vert_univ_01': 'contest_intro', 'street_univ_01': 'contest_intro'}
FAILURE_FIRST = 'Hash_B053106604767956'
# Row +0x104 (Objective_Ctor 82C73908, first byte as a bool): completing the row completes the rest of its group.
COMPLETES_GROUP = 'Hash_BC7D59ECBB20868D'
FAILURES_INLINE = 'Hash_40D40861DD9A6CC6'  # FailureObjectives: inline tObjectiveDefinition list (b938 / b940)
# HintObjectives (82C755B8, research b942): the same row shape as the failure rows.
HINTS = 'Hash_ECAEB8E619A68AF3'
DEFINITION = 'Hash_E13D9C326E4D98D5'  # tObjectiveDefinition: completion condition text offset, description offset
DISPLAY_IN_HUD = 'Hash_014F34B886D669A4'  # DisplayInHUD (b947): the objective is listed on the HUD and the poster
POINTS_VALID = 'Hash_41CBF3F0889DE6B3'  # hash64("PointsValid"), tCompiledLua: text offset first (b840)
TRIGGERS = 'Hash_D4965ED3BD43EC44'  # tObjectiveTriggers: bytes 0..13 = listens to message kind N (b840)
ACTIVATION_MODE = 'Hash_D7332063BE5CC0EB'  # eTriggerActivationMode u32 (0 at once, 2 / 3 volume, 4 wipeout, 5 sequence)
FRACTION_TOTAL = 'Hash_2B245EC6D20A64AA'  # FractionTotal, short
MASTER_OBJECTIVE = ('Hash_59A34A6C5074F88A', hash64('global_points_objective'))  # default collection row (82C6D4D8)
# Which goals a list shows (82C6D5E8), local params: the state bits listed, the state bits listed while a change lingers,
# and whether the open goals stay listed meanwhile (82C5FDE0, 82C5FD60, 82C60700).
OBJECTIVE_STATES = 'Hash_2837E2DD59106C10'
OBJECTIVE_LINGER_STATES = 'Hash_291D6D1B65AEFFD2'
OBJECTIVE_KEEP_OPEN = 'Hash_E82A28BE11734CFA'
OBJECTIVE_FLOW = 'Hash_CE53161A0E754F51'  # ObjectiveFlow on the challenge row: u32 mode, u32 window (82C60700; default 0, 1)
# Tutorials (research b858): the family row, the local data fields the `tutorials` graph reads, and the row's world.
TUTORIAL = 'tutorial'
SPAWN_OFFBOARD = _field('SpawnOffboard')
# CompleteChallenge's re-activate flag for tutorials (research b918 / b919): true only on tut_skpk_01..05.
PERSISTENT = _field('Persistent')
PRESENTATION = {'intro': _field('IntroPresentationEvents'), 'outro': _field('OutroPresentationEvents'),
                'restart': _field('RestartPresentationEvents')}
# A ContestRounds row's groups: before its countdown (setup_round.timerexpired) and at its start (run_round.stateenter@240).
ROUND_PRESENTATION = {'intro': _field('IntroPresentationEvents'), 'start': _field('RoundPresentationEvents')}
IGNORE_REPOSITION = _field('IgnoreInitialTutorialReposition')
# Played when an objective becomes active / complete (82C73FC8 plays +0xF78 on state 4 and +0xF7C on state 8).
ACTIVATION_EVENTS = _field('ActivationEvents')
COMPLETION_EVENTS = _field('CompletionEvents')
ENABLE_OBJECT_DROPPER = _field('EnableObjectDropper')
WORLD_STREAM = _field('WorldStream')
LAYOUT_FIELD = 'Hash_79B248E8469DC5DA'  # the world row's .park file (park_layout.py)
WORLD = 'Hash_7565CD2A80E93A5E'  # ClassRefSpec_world, key first (dist_skateschool for the school rows)
ENTERED = re.compile(r'EnteredVolume\(\s*"(\d+)"\s*,\s*"([^"|]+)\|([^"]+)"')
SIGN_UP_RADIUS = _field('GlobalActivateRadius')
DISCOVERY_RADIUS = _field('DiscoveryActivateRadius')
PARAMS = 'Hash_46A56ADDF284C381'     # the challenge parameters (local data and framework rows)
FRAMEWORK = 'data/db/challenge_local_data_framework'
# Own the lots (research b905 / b916 / b922): ChallengeType 0x34 rows, their child list (RefSpec array, key at bytes
# 8..15, looked up in challenge_global_data) and each child's FreeskateActivityType (eFreeskateType, inherited).
LOT_TYPE = 0x34
LOT_CHILDREN = 'Hash_ABE749C80E8ADBCE'
ACTIVITY_TYPE = 'Hash_85D6B2C6AE61DD8B'
DEBUG_ONLY = 'Hash_FD40E4A31027C984'
CHALLENGE_ICON = 'Hash_E616ACDF5A36BFAC'
OUT_OF_BOUNDS_TIME = _field('OutOfBoundsTime')
OWNED_TIME = _field('OwnedItHUDDisplayTime')
KILLED_TIME = _field('KilledItHUDDisplayTime')
RETURN_MESSAGE = _field('CentralMessageHALIDReturnToChallengeArea')
# The objectives_shared graph's central texts (C.<field>, read by its handlers; 2026-11-21): name -> field.
CENTRAL_MESSAGES = {
    'return_to_area': RETURN_MESSAGE,
    'challenge_failed': _field('CentralMessageHALIDChallengeFailed'),
    'line_timer_expired': _field('ModifiedCentralMessageHALIDLineTimerExpired'),
    'out_of_bounds': _field('ModifiedCentralMessageHALIDOutOfBounds'),
    'scored_low': _field('ModifiedCentralMessageHALIDScoredLow'),
    'time_up': _field('ModifiedCentralMessageHALIDTimeUp'),
}
CHALLENGE_TYPE = _field('ChallengeType')  # eChallengeTypes (own the spot 9)
TITLE = 'Hash_E2A50788B6C20C92'
DESCRIPTION = 'Hash_6B0BD2BAE508B742'
# The sign-up poster (research b947): the description's one "%d" argument (Int8, default 0) and IsObjectivesEnabled
# (Bool, default false).
DESCRIPTION_ARG = 'Hash_0AF3F024F18EAB9D'
OBJECTIVES_ENABLED = 'Hash_858D73CD6085C8EC'
# Races (research b979): params row RaceHeats -> challenge_race_heats -> challenge_race_legs (split triggers, gates
# -> challenge_race_gates), all inside the race's local vault; competitors on the bank row.
RACES = 'races'
RACE_HEATS = _field('RaceHeats')
LEGS = _field('Legs')
SPLITS = _field('SplitTimeTriggers')
GATES = 'Hash_819849159B9E26AD'
GATE_VOLUME = 'Hash_013BDB7AF1756799'
GATE_INDICATOR = 'Hash_B1BF3FF96CC7F6AD'
# Race gate presentation (research race-gate-indicators.md): the gate's ribbon (tSplineBankObject = a ribbon_indicator
# RefSpec + a ribbon_spline_colour RefSpec), Time_Bonus, gate audio; the race's skipable flag, minimap icon cap, gray
# icon and the gray / final / leg finish ribbons (absent rows: the game's retail defaults).
GATE_RIBBON = 'Hash_E02F0BA9F04FFF16'
GATE_TIME_BONUS = 'Hash_881D391E8B51AFE5'
GATE_AUDIO = 'Hash_DC41AFD60FDAD913'
RACE_SKIPABLE = 'Hash_94CAC0A22ABC4647'
RACE_MAX_MINIMAP_ICONS = 'Hash_F9B0D8DD44ADA713'
RACE_GREY_ICON = 'Hash_21236A5259312838'
RACE_GREY_RIBBON = 'Hash_EF0F24D18958E86A'
RACE_FINAL_RIBBON = 'Hash_9FCEC885B237766D'
RACE_LEG_FINISH_RIBBON = 'Hash_753B2FE8A30EADEA'
TIME_LIMIT = 'Hash_F89BFDFC88990F17'
TIME_LIMIT_WARNING = 'Hash_270125BF89FBBFDE'
KILLED_IT_TIME = _field('KilledItTime')
RACE_SPEECH_AI_PASS_CODE = _field('RaceSpeechAIPassCode')
RACE_TYPE = _field('RaceType')
RACE_SPEECH_AI_PASS_DELAY = _field('RaceSpeechAIPassDelay')
INCLUDE_321 = _field('Include321')  # race_shared countdown.stateenter@396: without it no 3-2-1, straight to run_heat
AI_PATH_INDEX_OVERRIDE = 'Hash_A2D9488ABA12559C'
AI_PATHS = 'Hash_0D46945C37C9C237'  # tRoundPaths: 200 u32 text offsets, u32 all paths (+0x320), u32 (+0x324)
END_TIME_BONUS = 'Hash_5FB1236FD2CB7556'
COMPETITORS = _field('Competitors')
# Contests and demos (research b877 / b1009, field names matched by hash 2026-11-11): the params row's ContestRounds
# (tContestRoundDefinition: a round row RefSpec + 8 bytes) -> round rows (class 1E04F6C0A209B06A) in the local vault.
CONTEST_FAMILIES = ('contests', 'demos')
CONTEST_ROUNDS = _field('ContestRounds')
ROUND_TIME = _field('RoundTime')
RUN_TYPE = _field('RunType')  # eRunType (b1116): 0 None, 1 SoloRun, 2 SoloRunCycle, 3 TimedRunSingle, 4 TimedRunMulti; 5 is not in the table
CONTEST_VARIANT = _field('ContestVariant')  # eContestType: the scorer (Sequence, Sequence_Grind, Air_Only, ...)
AI_SCORE_ADJUSTMENT = _field('AIScoreAdjustment')
CUMULATIVE = _field('CumulativeScoring')
CUMULATIVE_MIN = _field('CumulativeMinScore')
SOLO_RUN_NUM = _field('SoloRunNum')
SOLO_AI_MIN = _field('SoloRunAIScoreMin')  # Int16 (b877 read these as floats: 0)
SOLO_AI_MAX = _field('SoloRunAIScoreMax')
DEMO_TARGET = _field('DemoTargetScore')
TEAM_INTRO_DELAY = _field('TeamIntroductionDelay')  # contest countdown@1-30, race_shared countdown@398-405
DEMO_SPONSORS = _field('UseDemoSponsorCompetitors')  # contest_shared setup_round@380-389: the demo's pros ride
WAIT_LOCATION = _field('WaitLocation')
ROUND_BOUNDARY = _field('RoundBoundary')
PATH_END_VOLUME = _field('PathEndVolume')
SPOT_VOLUMES = _field('SpotVolumes')
# run_round: a rider's last chance volume (indexed by its start slot) and the bail back to the start (setup_round@192-218).
RESTART_VOLUMES = _field('RestartLastChanceVolume')
RESTART_ON_WIPEOUT = _field('RestartOnWipeout')
MANUALS_CONNECT = _field('SetManualAndWalkAsConnector')  # bank row Bool (8256C918)
CONNECTOR_VOLUMES = 'Hash_0A67561520C85C04'                # local data row: tTriggerVolumeInstanceID array (8256C738)
LIVING_WORLD_OPERATIONS = 'Hash_2E5DDC8A3CBEFE6E'         # local data row: tLivingWorldManagementOperation array (82561398)
ROUND_PATHS = _field('Paths')
RESULT_COLUMNS = [_field('ResultsScreenHALIDCol%d' % i) for i in (1, 2, 3)]
MUSIC_TYPE = 'Hash_44754347A934FDCD'  # eChallengeMusicType (research music-challenges section 6)
MUSIC_PLAYLIST = 'Hash_874EC914B4D34708'  # the challenge's aud_playlists RefSpec (8248B258; default 614B4D4D82510720)
ONLINE_COMPETITORS = 'Hash_598056F37D38D27A'
# The Goofy vs Regular row's two rider lists (RaceCompetitors_Get 8256D970: on an IsGVR row the player's stance
# setting picks the list; regular -> the first, goofy or no player -> the second). Names not in the string table.
GVR_COMPETITORS_REGULAR = 'Hash_59256683F52EC31E'
GVR_COMPETITORS_GOOFY = 'Hash_28A62C38AF3D1420'
# Follow the leader (research b875 / b1006): family follow_the_leaders (ChallengeType 0x17), run by objectives_shared.
FOLLOW = 'follow_the_leaders'
# Films (b999) and anywhere films (b1003) run the same objectives_shared graph as follow the leader.
FILMS = 'films'
ANYWHERE_FILMS = 'anywhere_films'
# Photos (0x26) and anywhere photos (0x25) run photo_skate2: objectives_shared plus display_photo (b857).
PHOTOS = 'photos'
# 1-Ups (b1055): family 1ups (ChallengeType 0x20), run by the 1up graph.
ONE_UPS = '1ups'
ANYWHERE_PHOTOS = 'anywhere_photos'
# Hall of Meat (b876 B3, b1005): family hall_of_meats (ChallengeType 0x1F), run by hom_challenge; its online
# battles (hall_of_meats_battles) are not exported.
HALL_OF_MEAT = 'hall_of_meats'
# Own the lot activities (b859, b922): family freeskate_activities (ChallengeType 0x2A), its five sub-families, run by
# the freeskate_ol_<type> graphs; the rows listed by a lot are exported.
FREESKATE = 'freeskate_activities'
ACCUMULATION_TYPE = _field('FreeskateAccumulationType')
REQUIRED_POINTS = _field('FreeskateRequiredPoints')
REQUIRED_TIME = _field('FreeskateRequiredTime')
GOAL_ADJUSTMENT = _field('FreeskateGoalAdjustment')
OBJECTIVES_SOLO = _field('ObjectivesSolo')
TIME_LIMIT = _field('TimeLimit')
DISABLE_TIME_LIMIT_SP = _field('DisableTimeLimitForSinglePlayer')
DISABLE_HOM = _field('DisableHOM')
FILM_LOW_LIMIT = _field('FilmTimerLowLimit')
FTL_END_VOLUME = _field('FTLEndVolume')
FTL_MAX_DISTANCE = _field('FTLMaxFollowDistance')
CHALLENGE_BOUNDARY = _field('ChallengeBoundary')
COUNTDOWN_DELAY = _field('CountdownDelay')
PREFILM_TIME = _field('PrefilmTime')
TOTAL_FILM_TIME = _field('TotalFilmTime')
TIME_BEFORE_REPLAY = _field('TimeToWaitBeforeReplay')
ALLOW_PLAYER_BAIL = _field('AllowPlayerBail')
ALLOW_OBJECTIVE_FAILURE = _field('AllowObjectiveFailure')
ALLOW_SESSION_MARKERS = _field('AllowSessionMarkersToBeSet')
RESET_AI_ON_BAIL = _field('ResetAILinesOnBail')
RESET_AI_ON_MARKER = _field('ResetAILinesOnPlayerUseSessionMarker')
RESET_OBJECTIVES_ON_MARKER = _field('ResetObjectivesOnPlayerUseSessionMarker')


def chain(rows, cls, key):
    """The row's fields merged with its parents' (own value first), and the family keys walked."""
    fields, walked, key = {}, [], key.casefold()
    while key and key not in walked and (cls, key) in rows:
        walked.append(key)
        parent, own = rows[cls, key]
        for name, value in own.items():
            fields.setdefault(name, value)
        key = parent.casefold()
    return fields, walked


GRAPHS = 'data/db/challenge_stategraph/'
CHALLENGES_CLASS = 'Hash_8876E0B556740E36'  # challenges: the rows that carry StateGraph
STATE_GRAPH = _field('StateGraph')         # tVaultedRefSpec: class u64, key u64
STATE_GRAPH_CLASS = hash64('challenge_stategraph')


def state_graph(rows, key, graph_names, bad=None):
    """The challenge's StateGraph (b830 section 1), inherited through its parent chain; None without one. A reference
    to something that is not a known graph is listed in `bad` and gives None, so one row cannot drop the whole file."""
    fields, _ = chain(rows, CHALLENGES_CLASS, key)
    data = (fields.get(STATE_GRAPH) or {}).get('data') or ''
    if len(data) < 32:
        return None
    cls, ref = struct.unpack_from('>QQ', bytes.fromhex(data), 0)
    if not ref:
        return None
    if cls != STATE_GRAPH_CLASS or ref not in graph_names:
        if bad is not None:
            bad.append(f'{key} ({cls:016X}/{ref:016X})')
        return None
    return graph_names[ref]


def key_hash(key):
    """A row key as its 64-bit hash (`Hash_<16 hex>` when its string is not in names.txt)."""
    return int(key[5:], 16) if key.startswith('Hash_') else hash64(key)


def local_params(collections):
    """A local vault's params rows: hash -> (parent key, fields)."""
    return {key_hash(r['key']): (r['parent'], r['fields']) for r in collections if r['class'] == PARAMS}


def ancestors(parent, local_rows, framework):
    """(hash, fields, local) of each parent row, the same local vault's params rows before the framework's (a local
    vault can carry its own copy of a family row, e.g. freeskate_activities_tricklist with TimeLimit 300; b1111)."""
    seen = set()
    while parent and key_hash(parent) not in seen:
        h = key_hash(parent)
        seen.add(h)
        if h in local_rows:
            parent, own = local_rows[h]
            yield h, own, True
        elif h in framework:
            parent, own = framework[h]
            yield h, own, False
        else:
            return


def merged_fields(row, framework, local_rows=None):
    """The row's fields, then its parents' (local rows first, then `framework`: hash -> (parent key, fields))."""
    fields = dict(row['fields'])
    for _, own, _ in ancestors(row['parent'], local_rows or {}, framework):
        for name, value in own.items():
            fields.setdefault(name, value)
    return fields


def parameters(row, framework, local_rows=None):
    """The challenge parameters: the local row's fields, then its parents'."""
    fields = merged_fields(row, framework, local_rows)
    out_of_bounds = fields.get(OUT_OF_BOUNDS_TIME)
    message = fields.get(RETURN_MESSAGE)
    return dict(
        out_of_bounds_time=struct.unpack('>i', bytes.fromhex(out_of_bounds['data']))[0] if out_of_bounds else None,
        owned_display_time=radius(fields, OWNED_TIME), killed_display_time=radius(fields, KILLED_TIME),
        return_to_area_message=(message or {}).get('data') or None)


def group_points(rows_by_hash, value):
    """PointRequirement of the first objectives group a RefSpec array names, or None."""
    items = ((value or {}).get('array') or {}).get('items') or []
    for item in items:
        raw = bytes.fromhex(item)
        if len(raw) < 16:
            continue
        cls, key = struct.unpack_from('>QQ', raw, 0)
        row = rows_by_hash.get(('Hash_%016X' % cls, key))
        if row and POINTS in row['fields']:
            return struct.unpack('>i', bytes.fromhex(row['fields'][POINTS]['data']))[0]
    return None


def challenge_flow(rows_by_hash, key):
    """ObjectiveFlow (mode, window) of the challenge row `key` or its family rows; (0, 1) when absent (82C60700)."""
    found = inherited_field(rows_by_hash, (CHALLENGE, key_hash(key)), OBJECTIVE_FLOW)
    raw = bytes.fromhex(found[0]['data']) if found and found[0].get('data') else b''
    return list(struct.unpack_from('>II', raw, 0)) if len(raw) >= 8 else [0, 1]


def objective_listing(params):
    """A row's objective list values from its merged params; a field no row has reads as in MakeObjectives (82C60700:
    every state, every state, false). The disc's `default` params row has the last two (0, true)."""
    states, linger = _u32(params.get(OBJECTIVE_STATES)), _u32(params.get(OBJECTIVE_LINGER_STATES))
    return dict(objective_states=0xFFFFFFFF if states is None else states,
                objective_linger_states=0xFFFFFFFF if linger is None else linger,
                objective_keep_open=bool(_bool(params.get(OBJECTIVE_KEEP_OPEN))))


def location_field(fields):
    """The bank row's Location (tLocationID), under its name or its hash."""
    return fields.get('Location') or fields.get(_field('Location'))


SPEECH_INFO = 'Sk8::Challenge::tSpeechInfo'
# Field names whose hash64 matches a tSpeechInfo field of the challenge parameter rows (b1131 section 3); any other
# tSpeechInfo field is exported under its `Hash_<16 hex>` key.
SPEECH_NAMES = (
    'AudioAICommentsChallengeOver', 'AudioAICommentsOnPlayerFailsToCopy', 'AudioAICommentsOnPlayerLandsTrick',
    'AudioAICommentsOnPlayerRepeatingTrick', 'AudioAICommentsOnPlayerSlam', 'AudioAICommentsOnPlayerToSetTrick',
    'AudioAIFailsToCopy', 'AudioAILandsTrick', 'AudioAINeedsToSetTrick', 'AudioAIScoreIncrease', 'AudioAISlams',
    'AudioBeginReplay', 'AudioLineTimerExpired', 'AudioLoseTimerExpired', 'AudioLostProChallenge', 'AudioNewLeader',
    'AudioPhotoPickAShot', 'AudioPhotographerSetupPlayerSpeech', 'AudioPlayerBailed', 'AudioPlayerCompleteAnObjective',
    'AudioPlayerFailedAttemptOneObj', 'AudioPlayerFailedChallenge', 'AudioPlayerLeftChallenge',
    'AudioPlayerNotEnoughPoint', 'AudioPlayerQuitChallenge', 'AudioPlayerRestartChallenge',
    'AudioPlayerScoreIncrease', 'AudioPlayerSucceedChallenge', 'AudioPlayerWonChallenge',
    'AudioPlayerWonChallengeLimitedTime', 'AudioReinforcePlayerOnObjectiveOnFail', 'AudioServiceCompletedService',
    'AudioServiceSecurityStart', 'AudioTimeLimitLowSpeech', 'AudioWipeout', 'AudioWonProChallenge',
    'FilmReplayStartingSpeech')


def speech_lines(*sources):
    """Every tSpeechInfo field of a row (b1096: u32 character, u16 script id, u16 0), the first source that sets it
    winning: {name: {character, id}}. A field set to id 0 (no line) is left out, also over a parent's line."""
    names = {_field(n): n for n in SPEECH_NAMES}
    out, seen = {}, set()
    for source in sources:
        for key, value in (source or {}).items():
            if key in seen or (value or {}).get('type') != SPEECH_INFO:
                continue
            seen.add(key)
            raw = bytes.fromhex(value.get('data') or '')
            if len(raw) < 6:
                continue
            character, line = struct.unpack_from('>IH', raw)
            if line:
                out[names.get(key, key)] = dict(character=character, id=line)
    return dict(sorted(out.items()))


AUDIO_CHARACTER_OVERRIDE = _field('AudioCharacterOverride')


def character_override(*sources):
    """AudioCharacterOverride (Sk8::Audio::eSk8Characters; b1151 section 3) from the first source that sets it, 104
    kept: {'audio_character_override': n}, or {} when no source sets it."""
    for source in sources:
        value = _u32((source or {}).get(AUDIO_CHARACTER_OVERRIDE))
        if value is not None:
            return dict(audio_character_override=value)
    return {}


DEATH_RACE_TIME = 'Hash_59D3D4996319A190'  # name unknown; float seconds (b947)
OWN_THE_SPOT_TYPE, DEATH_RACE_TYPE = 9, 0x13


def objective_titles(row):
    """The front end's objective titles per side (b947 section 1): 8264C9C8 counts the visible objectives
    (DisplayInHUD) of the side's groups, 8264CD98 picks the i-th, 8264D130 formats it: a death race has one owned
    title and a killed one only with its time; own the spot titles beat the first group's score (below 1: invalid,
    id None); others use the objective's title id and argument."""
    kind = row.get('challenge_type')
    if kind == DEATH_RACE_TYPE:
        time = row.get('death_race_time')
        return dict(owned=[dict(id='ID_OBJECTIVE_DEATH_RACE_OWN')],
                    killed=[dict(id='ID_OBJECTIVE_DEATH_RACE_KILL', seconds=time)] if time is not None else [])
    objectives = row.get('objectives')
    if isinstance(objectives, list):
        # ObjectivesOwned empty: the owned side falls back to the row's own Objectives (825D3C90, b947 / b1202);
        # killed has none. Only tutorials export a flat list.
        objectives = dict(owned=objectives, killed=[])
    elif not isinstance(objectives, dict):
        objectives = {}
    def side(name):
        shown = [o for o in objectives.get(name) or [] if o.get('display_in_hud', True) and not o.get('master')]
        if kind == OWN_THE_SPOT_TYPE:
            points = row.get(f'{name}_points') or 0
            return [dict(id='ID_OBJECTIVE_BEAT_SCORE', arg=str(points)) if points >= 1 else dict(id=None) for _ in shown]
        return [dict(id=o.get('title_id'), arg=o.get('title_arg')) for o in shown]
    return dict(owned=side('owned'), killed=side('killed'))


def radius(fields, key):
    value = fields.get(key)
    return struct.unpack('>f', bytes.fromhex(value['data'][:8]))[0] if value and value.get('data') else None


def refs(value):
    """(class, key hash) of each RefSpec array item."""
    out = []
    for item in ((value or {}).get('array') or {}).get('items') or []:
        raw = bytes.fromhex(item)
        if len(raw) >= 16:
            out.append(('Hash_%016X' % struct.unpack_from('>Q', raw, 0)[0], struct.unpack_from('>Q', raw, 8)[0]))
    return out


REQUIRED_HULL = _field('RequiredChallengeHull')
# A contest round's extra hulls (contest_shared Lua: LoadAdditionalChallengeHull per entry; research b1160).
ROUND_HULLS = _field('RequiredChallengeHulls')


def required_hulls(fields, binary, field=REQUIRED_HULL):
    """The row's RequiredChallengeHull names; retail (82DD52F0) loads each, and the row's own name only when the list is
    empty (doc 42 "Hull names")."""
    out = []
    for item in ((fields.get(field) or {}).get('array') or {}).get('items') or []:
        offset = struct.unpack_from('>I', bytes.fromhex(item), 0)[0]
        if offset:
            out.append(cstring(binary, offset).decode('utf-8').casefold())
    return out


def spot_volume(rows_by_hash, owned, binary):
    """(district, volume name, instance id) the owned group's spot objective completes on: its completion condition
    is Lua text in the bank (research b840) calling ObjectiveTrigger.EnteredVolume("<id>", "DISTRICT|name")."""
    for group in refs(owned):
        row = rows_by_hash.get(group)
        for objective in refs((row or {}).get('fields', {}).get(OBJECTIVES)):
            definition = (rows_by_hash.get(objective) or {}).get('fields', {}).get(DEFINITION)
            if not definition:
                continue
            text = cstring(binary, struct.unpack_from('>I', bytes.fromhex(definition['data']), 0)[0]).decode('utf-8')
            match = ENTERED.search(text)
            if match:
                return match.group(2), match.group(3), int(match.group(1))
    return None


def objective_programs(rows_by_hash, group, binary, binary_of=None):
    """Each objective of the group as {key, condition}: its completion condition translated from the bank's Lua text
    into the engine's data form (objective_lua.py; the port never runs retail Lua)."""
    out = []
    for group_ref in refs(group):
        row = rows_by_hash.get(group_ref)
        out.extend(objective_rows(rows_by_hash, refs((row or {}).get('fields', {}).get(OBJECTIVES)), binary, binary_of))
    return out


def activity_objectives(rows_by_hash, fields, binary, binary_of=None):
    """An own the lot activity's objectives: listed on its own row (Objectives), as a tutorial's are (b859)."""
    return objective_rows(rows_by_hash, refs(fields.get(OBJECTIVES)), binary, binary_of)


def objective_rows(rows_by_hash, objectives, binary, binary_of=None):
    """The objective rows `objectives` = [(class, key hash)] as exported programs (a tutorial lists them directly on
    its challenge row, own the spot through objective groups)."""
    from .objective_lua import translate
    out = []
    for objective in objectives:
        objective_row = rows_by_hash.get(objective) or {}
        fields = objective_row.get('fields', {})
        entry = {'key': objective_row.get('key') or 'Hash_%016X' % objective[1],
                 'condition': translate(lua_text(binary, fields.get(DEFINITION)))}
        # The objective's title for the HUD and the poster (b947: tObjectiveDefinition words 3 / 4 = offsets of the
        # title id and its argument in the bank .bin, localized by 8264D130) and DisplayInHUD (8264C908: shown when
        # true or absent from the row chain).
        words = bytes.fromhex((fields.get(DEFINITION) or {}).get('data') or '')
        def text_at(word):
            offset = struct.unpack_from('>I', words, word * 4)[0] if len(words) >= (word + 1) * 4 else 0
            return (cstring(binary, offset).decode('utf-8') or None) if offset else None
        entry['title_id'] = text_at(3)
        entry['title_arg'] = text_at(4)
        shown = inherited_field(rows_by_hash, objective, DISPLAY_IN_HUD)
        entry['display_in_hud'] = not (shown and shown[0].get('data') and shown[0]['data'][:2] == '00')
        # tObjectiveTriggers bytes 0..13 (which messages evaluate it) and eTriggerActivationMode (b840 §1, b864).
        triggers = inherited_field(rows_by_hash, objective, TRIGGERS)
        raw = bytes.fromhex(triggers[0]['data']) if triggers and triggers[0].get('data') else b''
        entry['triggers'] = [bool(raw[i]) if i < len(raw) else False for i in range(14)]
        mode = inherited_field(rows_by_hash, objective, ACTIVATION_MODE)
        entry['activation'] = struct.unpack('>I', bytes.fromhex(mode[0]['data'])[:4])[0] if mode and mode[0].get('data') else 0
        # FractionTotal (a short): above 1 the objective is a counter row on the HUD, "count/total" (82C726E8, 82664CC8).
        total = inherited_field(rows_by_hash, objective, FRACTION_TOTAL)
        raw_total = bytes.fromhex(total[0]['data'])[:2] if total and total[0].get('data') else b''
        entry['fraction_total'] = struct.unpack('>h', raw_total)[0] if len(raw_total) == 2 else 0
        # PointsValid (b840): the gate on adding points to this objective, inherited from the family rows
        # (ots_*_0 take IsSequenceNewlyCompletePoints from own_the_spots); absent = retail's default false.
        found = inherited_field(rows_by_hash, objective, POINTS_VALID)
        if found and found[0].get('data'):
            # The text offset points into the bank the found row came from (family rows sit in the main bank).
            source = (binary_of or (lambda _row: None))(found[1]) or binary
            entry['points_valid'] = translate(lua_text(source, found[0]))
        failures = inherited_field(rows_by_hash, objective, FAILURES_WITH_EVENTS)
        entry['failures'] = [failure_row(rows_by_hash, ref, binary, binary_of) for ref in refs(failures[0] if failures else None)]
        # The inline FailureObjectives (b940: checked after the with-events list when none of those fired; empty on
        # tutorials, the leader distance on follow the leader, b1006 §0.3): condition and failure text per item.
        inline = inherited_field(rows_by_hash, objective, FAILURES_INLINE)
        entry['failures_inline'] = []
        if inline:
            from .objective_lua import LuaSyntaxError
            source = (binary_of or (lambda _row: None))(inline[1]) or binary
            for item in ((inline[0].get('array') or {}).get('items') or []):
                raw_item = bytes.fromhex(item)
                text_offset = struct.unpack_from('>I', raw_item, 4)[0] if len(raw_item) >= 8 else 0
                try:
                    condition = translate(lua_text(source, {'data': item}))
                except LuaSyntaxError:
                    condition = None
                text = cstring(source, text_offset).decode('utf-8') if text_offset else None
                entry['failures_inline'].append({'condition': condition, 'text': text or None})
        first = inherited_field(rows_by_hash, objective, FAILURE_FIRST)
        entry['failure_first'] = bool(first and first[0].get('data', '00')[:2] == '01')
        whole = inherited_field(rows_by_hash, objective, COMPLETES_GROUP)
        entry['completes_group'] = bool(whole and whole[0].get('data', '00')[:2] != '00')
        hints = inherited_field(rows_by_hash, objective, HINTS)
        entry['hints'] = [failure_row(rows_by_hash, ref, binary, binary_of) for ref in refs(hints[0] if hints else None)]
        # HighlightDefinition (b1050): the replay window and scenes the highlight reel shows for this objective.
        highlight = inherited_field(rows_by_hash, objective, HIGHLIGHT)
        if highlight and highlight[0].get('data'):
            source = (binary_of or (lambda _row: None))(highlight[1]) or binary
            entry['highlight'] = highlight_definition(bytes.fromhex(highlight[0]['data']), source)
        auto = inherited_field(rows_by_hash, objective, AUTO_HIGHLIGHT)
        entry['auto_highlight_timing'] = bool(auto and auto[0].get('data', '00')[:2] == '01')
        out.append(entry)
    return out


def highlight_definition(raw, binary):
    """tHighlightDefinition (0x90 bytes, research b1050): pre and post seconds, then the owned (+0x10) and killed
    (+0x50) halves, each a scene name (text offset into the bank .bin), a located byte (+6), a world position (+0x10)
    and a direction (+0x20). None when the field is short."""
    if len(raw) < 0x90:
        return None
    pre, post = struct.unpack_from('>ff', raw, 0)

    return dict(pre=round(pre, 6), post=round(post, 6), owned=nis_scene(raw, binary, 0x10),
                killed=nis_scene(raw, binary, 0x50))


def nis_scene(raw, binary, at=0):
    """A tNISPlaybackDefinition at `at` (research b1050, b1078): the scene name (text offset into the vault .bin), the
    located byte (+6), a world position (+0x10) and a direction (+0x20)."""
    offset = struct.unpack_from('>I', raw, at)[0]
    scene = cstring(binary, offset).decode('utf-8') if offset and binary is not None and offset < len(binary) else ''
    return dict(scene=scene, located=raw[at + 6] != 0,
                position=[round(v, 6) for v in struct.unpack_from('>3f', raw, at + 0x10)],
                direction=[round(v, 6) for v in struct.unpack_from('>3f', raw, at + 0x20)])


def outro_nis(value, binary):
    """C.OutroNIS / a race heat's NISOutroDefinition (b1078): the scene a single player win plays, None without one."""
    raw = bytes.fromhex((value or {}).get('data') or '')
    if len(raw) < 0x30:
        return None
    found = nis_scene(raw, binary)
    return found if found['scene'] else None


def presentation_events_in(data):
    """Every decoded presentation event anywhere in `data` (dicts with a `type` and `args`), in document order."""
    if isinstance(data, dict):
        if 'type' in data and isinstance(data.get('args'), list):
            yield data
        for value in data.values():
            yield from presentation_events_in(value)
    elif isinstance(data, (list, tuple)):
        for value in data:
            yield from presentation_events_in(value)


def teleport_locators(key, data, place):
    """The locators the TeleportLocalPlayer events in `data` name (arg2 empty: a teleport to arg1, research b874), by
    name to their matrix through `place`; a name that does not resolve is left out (logged), so its event is done at
    once in game."""
    out = {}
    for event in presentation_events_in(data):
        name, target = (event['args'] + [None, None])[:2]
        if event['type'] != 'TeleportLocalPlayer' or not name or target or name in out:
            continue
        try:
            out[name] = place(name)['matrix']
        except ValueError as e:
            print(f'challenges: {key} teleport {e}', file=sys.stderr)
    return out


def objective_events(rows_by_hash, objectives, binary, binary_of):
    """The presentation events each objective plays when it becomes active and when it completes."""
    def events(objective, name):
        found = inherited_field(rows_by_hash, objective, name)
        return decoded_events(found[0], binary_of(found[1]), binary) if found else []
    return [dict(activation=events(o, ACTIVATION_EVENTS), completion=events(o, COMPLETION_EVENTS)) for o in objectives]


def literals(data):
    """Every string a script in `data` holds: the literals of its programs and its presentation events' arguments."""
    if isinstance(data, dict):
        if isinstance(data.get('lit'), str):
            yield data['lit']
        for value in data.values():
            yield from literals(value)
    elif isinstance(data, list):
        for value in data:
            if isinstance(value, str):
                yield value
            else:
                yield from literals(value)


def park_scene(data, volumes, locators):
    """The volumes (decimal instance ids) and locators the scripts of a park tutorial name, from its hull's `volumes`
    (id: volume) and `locators` (name: matrix); docs/hails-additions/42-challenges.md#park-tutorials."""
    names = set(literals(data))
    ids = {int(n) for n in names if n.isdigit()}
    return dict(
        volumes=sorted((dict(name=v['name'], id='%016x' % i, volume=v) for i, v in volumes.items() if i in ids),
                       key=lambda v: (v['name'], v['id'])),
        locators={n: locators[n] for n in sorted(names & locators.keys())})


def world_place(rows_by_hash, world, districts):
    """(district, world row, layout) of a challenge row's World hash: a stream district itself, else the world row's
    WorldStream with the .park layout it loads (docs/hails-additions/42-challenges.md#park-tutorials)."""
    district = next((d for d in districts if hash64(d) == world), None)
    if district is not None:
        return district, None, None
    row = rows_by_hash.get(('world', world))
    stream = inherited_field(rows_by_hash, ('world', world), WORLD_STREAM)
    name = ((stream[0].get('data') if stream else None) or '').casefold()
    if name not in districts:
        raise ValueError('no district for the row world')
    layout = inherited_field(rows_by_hash, ('world', world), LAYOUT_FIELD)
    stem = PureWindowsPath(layout[0]['data']).stem if layout and layout[0].get('data') else None
    return name, row['key'], stem


def called_volumes(data, shape_of):
    """The volumes the predicates in `data` test (ObjectiveTrigger.IsInVolume / EnteredVolume / ... with the instance
    id and `DISTRICT|name`), by name; `shape_of(instance)` gives a shape or None (the volume is left out)."""
    out = {}
    def walk(node):
        if isinstance(node, dict):
            args = node.get('args') or []
            if 'Volume' in str(node.get('api', '')) and len(args) >= 2:
                instance, name = (a.get('lit') if isinstance(a, dict) else None for a in args[:2])
                if isinstance(instance, str) and instance.isdigit() and isinstance(name, str):
                    shape = shape_of(int(instance))
                    if shape:
                        out['%016x' % int(instance)] = dict(name=name.rsplit('|', 1)[-1], id='%016x' % int(instance), volume=shape)
            for value in node.values():
                walk(value)
        elif isinstance(node, list):
            for value in node:
                walk(value)
    walk(data)
    return sorted(out.values(), key=lambda v: v['name'])


def decoded_events(field, *binaries):
    """A presentation event list (`progression.presentation_events`) with its string arguments read from the first of
    `binaries` they decode in; when none fits, the event count as before (a row is never dropped over its events)."""
    from .progression import presentation_events
    for binary in binaries:
        if binary is None:
            continue
        try:
            return presentation_events(field, binary)
        except (ValueError, IndexError, struct.error):
            continue
    items = ((field or {}).get('array') or {}).get('items') or []
    if items:
        print(f'challenges: {len(items)} presentation events kept as a count (arguments not decodable)', file=sys.stderr)
        if os.environ.get('SKATE_EXPORT_EVENT_DEBUG'):
            # Where the arguments point (research aid): each record, and the bytes at each offset in every candidate.
            for item in items:
                kind, arg1, arg2, mask = struct.unpack('>IIII', bytes.fromhex(item)[:16])
                print(f'  record {item} type {kind} mask {mask}', file=sys.stderr)
                for name, offset in (('arg1', arg1), ('arg2', arg2)):
                    for i, binary in enumerate(b for b in binaries if b is not None):
                        around = binary[max(offset - 1, 0):offset + 24] if offset < len(binary) else b'(past end)'
                        print(f'    {name} {offset:#x} in binary {i} (len {len(binary):#x}): {around!r}', file=sys.stderr)
    return len(items)


def failure_row(rows_by_hash, ref, binary, binary_of=None):
    """A failure row (b940): its key, its predicate as an exported program (None when the translator cannot take it:
    the engine then never fires it) and the presentation events it plays (b943: {type, args, mask}, args from the row's
    own bank binary)."""
    from .objective_lua import translate, LuaSyntaxError
    row = rows_by_hash.get(ref) or {}
    fields = row.get('fields', {})
    source = (binary_of or (lambda _row: None))(row) or binary
    try:
        condition = translate(lua_text(source, fields.get(DEFINITION)))
    except LuaSyntaxError:
        condition = None
    events = decoded_events(fields.get(PRESENTATION_EVENTS), source, binary)
    return {'key': row.get('key') or 'Hash_%016X' % ref[1], 'condition': condition, 'presentation': events}


def inherited_field(rows_by_hash, ref, name):
    """(field, row) of the row `ref` = (class hash, key hash), else of its parent rows (same class)."""
    seen = set()
    while ref and ref not in seen:
        seen.add(ref)
        row = rows_by_hash.get(ref)
        if not row:
            return None
        if name in row.get('fields', {}):
            return row['fields'][name], row
        parent = row.get('parent')
        ref = (ref[0], key_hash(parent)) if parent else None
    return None


def _f32(value):
    return round(struct.unpack_from('>f', bytes.fromhex(value['data']))[0], 6) if value and value.get('data') else None


def _u32(value):
    return int(value['data'][:8], 16) if value and value.get('data') else None


def _bool(value):
    return bool(int(value['data'][:2], 16)) if value and value.get('data') else None


def manual_connector(fields, params, binary, shape_of):
    """The row's `manuals_connect` and, when it is off, the `connector_volumes` that switch it on inside (doc 42 "Manuals
    as connectors"). Nothing when the row has no value. `shape_of(instance)` gives a shape or None (left out)."""
    on = _bool(fields.get(MANUALS_CONNECT))
    if on is None:
        return {}
    if on:
        return dict(manuals_connect=True)
    volumes = []
    for item in ((params.get(CONNECTOR_VOLUMES) or {}).get('array') or {}).get('items') or []:
        try:
            _, name, instance = parse_trigger(bytes.fromhex(item), binary)
        except (ValueError, struct.error, IndexError):
            continue  # the framework families hold one empty entry
        shape = shape_of(instance)
        if shape:
            volumes.append(dict(name=name, id='%016x' % instance, volume=shape))
    return dict(manuals_connect=False, connector_volumes=volumes)


def living_world_operations(params, shape_of):
    """The row's `living_world_operations`: {operation, volume} with operation 0 = clear every ped and car, 1 = clear
    the volume, 2 = clear it and keep it closed while the challenge runs (82561450; doc 26g "Plugin prop check").
    Nothing without entries. `shape_of(instance)` gives a volume or None: the entry is then left out, as in retail."""
    out = []
    for item in ((params.get(LIVING_WORLD_OPERATIONS) or {}).get('array') or {}).get('items') or []:
        raw = bytes.fromhex(item)
        if len(raw) < 24:
            continue
        operation, instance = struct.unpack_from('>I', raw, 0)[0], struct.unpack_from('>Q', raw, 16)[0]
        if operation == 0:
            out.append(dict(operation=0))
        elif operation in (1, 2):
            shape = shape_of(instance)
            if shape:
                out.append(dict(operation=operation, volume=dict(name=shape['name'], id='%016x' % instance, volume=shape)))
    return dict(living_world_operations=out) if out else {}


def own_the_lots(rows, rows_by_hash, origin, global_locators, text, skipped):
    """Each own the lot row (b922): its children in disc order with their activity type, title / description ids and
    the sign-up locator; DebugOnly lots are left out. The engine sorts the children by type (screen 0x1B)."""
    names = {h: row['key'].casefold() for (c, h), row in rows_by_hash.items() if c == CHALLENGE}
    lots = []
    for (cls, key) in sorted(rows):
        if cls != CHALLENGE:
            continue
        fields, _ = chain(rows, cls, key)
        children = [names.get(k, 'Hash_%016X' % k) for c, k in refs(rows[cls, key][1].get(LOT_CHILDREN))]
        if _u32(fields.get(CHALLENGE_TYPE)) != LOT_TYPE or not children:
            continue
        if (fields.get(DEBUG_ONLY) or {}).get('data', '00')[:2] == '01':
            continue
        source, bank_binary = origin[cls, key]
        world = int((fields.get(WORLD) or {}).get('data', '0' * 16)[:16], 16)
        district = next((d for d, _ in global_locators() if hash64(d) == world), None)
        location = None
        if location_field(fields) and district:
            name = cstring(bank_binary, int(location_field(fields)['data'], 16)).decode('utf-8')
            found = global_locators().get((district, name), [])
            if len({json.dumps(m) for m in found}) == 1:
                location = dict(locator=name, matrix=found[0])
        if location is None:
            skipped.append(f'{key} (own the lot sign-up location)')
        title_id = (fields.get(TITLE) or {}).get('data') or None
        lots.append(dict(
            id=key, source=source, map=label_of(district) if district else None, district=district,
            title_id=title_id, title=text.get(title_id) if title_id else None,
            description_id=(fields.get(DESCRIPTION) or {}).get('data') or None, location=location,
            sign_up_events=decoded_events(fields.get(SIGN_UP_EVENTS), bank_binary),
            children=[dict(id=child, activity_type=_u32(chain(rows, cls, child)[0].get(ACTIVITY_TYPE)),
                           title_id=(chain(rows, cls, child)[0].get(TITLE) or {}).get('data') or None)
                      for child in children]))
    return lots


MAP_CATEGORY_TAGS = _field('MapCategoryTags')
MAP_CATEGORY = 'Hash_50D9293B818507EC'     # the list heading's map_category row, key first (82644228)
TEAMS = _field('Teams')
IS_GVR = _field('IsGVR')
TEAM_NAMES = _field('TeamNames')
TEAM_LOGOS = 'Hash_E10D67CDC096505D'
TEAM_LOGO_BRANDS = ('baker', 'blackbox', 'cliche', 'deluxe', 'girl', 'hesh', 'planb')
TEAM_LOGO_NAMES = {f'{hash64(n):016X}': n for n in (
    'current', 'current_singleplayer', 'logo_goofy', 'logo_regular',
    *(f'logo_{b}' for b in TEAM_LOGO_BRANDS),
    *(f'logo_team_{c}_{i}' for c in ('red', 'blue') for i in range(1, 9)))}


def team_logo_asset(name):
    """A challenge_team_logos row's texture in the menu export: brand rows `logo_object_team_brand_<row>_mat`, the
    picker / team color rows `logo_object_team_<row>_mat` (b1098 section 2); the career markers stay as they are."""
    if name in ('current', 'current_singleplayer'):
        return name
    if name in {f'logo_{b}' for b in (*TEAM_LOGO_BRANDS, 'goofy', 'regular')}:
        return f'logo_object_team_brand_{name}_mat'
    if name.startswith('logo_team_'):
        return f'logo_object_team_{name}_mat'
    return ''
INTRO_NIS = _field('IntroNIS')               # contest_shared / race_shared nis_with_characters (b1080)
GLOBAL_TYPE = _field('Global')


def _strings(field, binary):
    """A string array field: each item's first word is the text's offset in the vault's .bin."""
    out = []
    for item in ((field or {}).get('array') or {}).get('items') or []:
        raw = bytes.fromhex(item)
        if len(raw) >= 4 and binary is not None:
            offset = struct.unpack_from('>I', raw, 0)[0]
            if offset:
                out.append(cstring(binary, offset).decode('utf-8'))
    return out


def map_items(rows, origin, global_locators, text):
    """What the Challenge Map's challenge folders test per challenge (research b1054 §3, §5): the GlobalData row's
    ChallengeType, MapCategoryTags, Teams, Global and DebugOnly, its title, and the sign-up spot its Sign Up teleports
    to (the Location locator, b911 §2). Every challenge bank row is listed; the game keeps the ones in the map's pool
    (the skatercollections `challenges` rows)."""
    # The map's item pool: the skatercollections `challenges` rows (class 0x8876E0B556740E36, b1054 §3); the family
    # rows of the bank (own_the_spots ...) are not in it.
    pool = {key for (cls, key) in rows if cls in ('challenges', 'Hash_8876E0B556740E36')}
    # The HUD minimap icon (tChallengeIconDefinition RefSpec 0xE616ACDF5A36BFAC, 8254DC68 / 8254DF70, b574): the key of
    # its fe_map_icons record (`challenge_pro` -> `mini_prochallenge`); `Hash_<key>` when the banks do not carry the
    # record (the game resolves it against the skatercollections records).
    icon_names = {hash64(k): k for (c, k) in rows if c == 'Hash_%016X' % hash64('fe_map_icons')}

    def icon_of(fields):
        raw = bytes.fromhex((fields.get(CHALLENGE_ICON) or {}).get('data') or '')
        key = struct.unpack_from('>Q', raw, 8)[0] if len(raw) >= 16 else 0
        return icon_names.get(key, 'Hash_%016X' % key) if key else None

    category_names = {hash64(k): k for (c, k) in rows if c in ('map_category', 'Hash_%016X' % hash64('map_category'))}

    def category_of(fields):
        raw = bytes.fromhex((fields.get(MAP_CATEGORY) or {}).get('data') or '')
        key = struct.unpack_from('>Q', raw, 0)[0] if len(raw) >= 8 else 0
        return category_names.get(key, 'Hash_%016X' % key) if key else None

    items = []
    for (cls, key) in sorted(rows):
        if cls != CHALLENGE or key.endswith('_ol'):
            continue
        fields, _ = chain(rows, cls, key)
        kind = _u32(fields.get(CHALLENGE_TYPE))
        if kind is None:
            continue
        _, binary = origin[cls, key]
        world = int((fields.get(WORLD) or {}).get('data', '0' * 16)[:16], 16)
        district = next((d for d, _ in global_locators() if hash64(d) == world), None)
        location = None
        if location_field(fields) and district and binary is not None:
            name = cstring(binary, int(location_field(fields)['data'], 16)).decode('utf-8')
            found = global_locators().get((district.casefold(), name), [])
            if len({json.dumps(m) for m in found}) == 1:
                location = dict(locator=name, matrix=found[0])
        title_id = (fields.get(TITLE) or {}).get('data') or None
        flag = lambda f: ((fields.get(f) or {}).get('data') or '00')[:2] == '01'
        items.append(dict(id=key, challenge_type=kind, title_id=title_id, title=text.get(title_id) if title_id else None,
                          tags=_strings(fields.get(MAP_CATEGORY_TAGS), binary), teams=flag(TEAMS),
                          objectives_enabled=flag(OBJECTIVES_ENABLED), global_type=_u32(fields.get(GLOBAL_TYPE)), debug_only=flag(DEBUG_ONLY),
                          map=label_of(district) if district else None, location=location, pool=key in pool,
                          icon=icon_of(fields), category=category_of(fields)))
    return items


PHOTO_EDITS = 'Hash_5CFA2765DFA23B43'
PHOTO_EDIT_FIELDS = {'brightness': 'Hash_43FA37C2C8D671C4', 'contrast': 'Hash_CE69A39D6B442E64',
                     'saturation': 'Hash_B5CDB584810D2AF9', 'depth_of_field': 'Hash_F35B9698B1AD85CB'}


PHOTO_LAYOUT = 'Hash_52FC1A3F4D7EF1D8'
PHOTO_SLOT = 'Hash_A4473FA9B19FAEC9'
LAYOUT_CLASS = 'Hash_60510D20032AEBE9'


def layout_ancestry(rows_by_hash, value):
    """The layout row a photo row references (local param 52FC1A3F4D7EF1D8, a RefSpec into the skatercollections
    layout class 60510D20032AEBE9) and its parents' names, nearest first; [] when it does not resolve."""
    raw = bytes.fromhex(((value or {}).get('data') or '')[:32] or '00' * 16)
    if len(raw) < 16:
        return []
    cls_hash, key = struct.unpack_from('>QQ', raw, 0)
    cls = 'Hash_%016X' % cls_hash
    row, chain = rows_by_hash.get((cls, key)), []
    while row and row['key'] not in chain and len(chain) < 16:
        chain.append(row['key'])
        parent = row.get('parent') or ''
        row = rows_by_hash.get((cls, hash64(parent))) if parent else None
    return chain


def photo_layout(rows_by_hash, value):
    """A photo row's magazine layout: the layout row's key when it descends from `magazine` (guess_Mission_HasPhotoLayout
    8264EB48 tests the collection 1E000CCE7B09B435 = `magazine`; then 82617FE8 opens MagazinePromo), else None
    (`default`, `billboard`: the picker stores the photo at once). Research b1064."""
    chain = layout_ancestry(rows_by_hash, value)
    return chain[0] if 'magazine' in chain[1:] or chain[:1] == ['magazine'] else None


LAYOUT_KINDS = (('magazine_singlepage_fullpage', 0), ('magazine_singlepage_thrasher', 1), ('magazine_singlepage_sbm', 2),
                ('magazine_twopage', 3), ('billboard', 5))


def photo_layout_kind(rows_by_hash, value):
    """Mission_GetPhotoLayoutKind 8264ECE8 without its display flag: 0 fullpage, 1 thrasher, 2 sbm (single pages),
    3 two pages, 5 billboard (the game adds 1 to 3 / 5 for a widescreen display); None outside those families. The
    MagazinePromo movie takes it as its state (research b1067)."""
    chain = layout_ancestry(rows_by_hash, value)
    return next((kind for family, kind in LAYOUT_KINDS if family in chain), None)


PHOTO_EFFECT_LAYERS = 'Hash_0D381BFD790DB130'
PHOTO_EFFECT_OPS = {1: 'crop', 2: 'texture', 3: 'rect', 4: 'text', 5: 'team_logo', 6: 'brand_team', 7: 'brand_teammate',
                    8: 'output_size'}


def photo_effects(rows_by_hash, origin, value):
    """The photo's effect layers (research b1074): the PhotoEffectLayer array (field 0D381BFD790DB130) of the nearest
    photo_effects row in the layout's ancestry, as `guess_PhotoEffects_ComposeLayers` 827E2020 reads them. A layer is
    64 bytes: op, font type, font align, x / y / w / h on the 1280x720 frame, RGBA, a string offset into the row's
    vault binary (the texture name), a float. Op 0 layers (off) are dropped. [] without a layout."""
    raw = bytes.fromhex(((value or {}).get('data') or '')[:32] or '00' * 16)
    if len(raw) < 16:
        return []
    cls_hash, key = struct.unpack_from('>QQ', raw, 0)
    cls = 'Hash_%016X' % cls_hash
    row, seen = rows_by_hash.get((cls, key)), set()
    while row and row['key'] not in seen:
        seen.add(row['key'])
        items = (((row.get('fields') or {}).get(PHOTO_EFFECT_LAYERS) or {}).get('array') or {}).get('items')
        if items is not None:
            binary = (origin.get((row['class'], row['key'].casefold())) or (None, b''))[1]
            out = []
            for item in items:
                layer = bytes.fromhex(item)
                if len(layer) < 0x38:
                    continue
                op, font, align = struct.unpack_from('>3I', layer, 0)
                if op not in PHOTO_EFFECT_OPS:
                    continue
                x, y, w, h, r, g, b, a = struct.unpack_from('>8f', layer, 0x10)
                text, = struct.unpack_from('>I', layer, 0x30)
                value_f, = struct.unpack_from('>f', layer, 0x34)
                name = cstring(binary, text).decode('utf-8') if text and text < len(binary) else ''
                out.append(dict(op=PHOTO_EFFECT_OPS[op], font=font, align=align, rect=[x, y, w, h],
                                color=[r, g, b, a], texture=name, value=value_f))
            return out
        parent = row.get('parent') or ''
        row = rows_by_hash.get((cls, hash64(parent))) if parent else None
    return []


def photo_layout_two_page(rows_by_hash, value):
    """Whether the magazine layout is a two-page spread: guess_Mission_IsPhotoLayoutKind 8264ECE8 answers kinds 3 / 4 for
    the `magazine_twopage` family (the photo movie's layout label then + 2, else + 1 for the single-page families
    magazine_singlepage_fullpage / _thrasher / _sbm). Research b1064."""
    return 'magazine_twopage' in layout_ancestry(rows_by_hash, value)


def photo_edits(rows):
    """The photo shot picker's edit tables (skatercollections, class and key 5CFA2765DFA23B43, read by 82617458 /
    82617BD8; research b1061): one float list per edit, or None when the row is missing."""
    found = next((own for (cls, _), (_, own) in rows.items() if cls.casefold() == PHOTO_EDITS.casefold()), None)
    if found is None:
        return None
    floats = lambda f: [struct.unpack('>f', bytes.fromhex(i[:8]))[0]
                        for i in (((found.get(f) or {}).get('array') or {}).get('items') or [])]
    return {name: floats(field) for name, field in PHOTO_EDIT_FIELDS.items()}


def lua_text(binary, field):
    """A tCompiledLua / tObjectiveDefinition field's text: its first u32 is the offset of the source in the bank .bin."""
    if not field or not field.get('data'):
        return ''
    return cstring(binary, struct.unpack_from('>I', bytes.fromhex(field['data']), 0)[0]).decode('utf-8')


def export(game_root, dlc_vaults, dlc_bigs, work, output, text=None, report=print):
    """Writes `output` (challenges.json) and returns its challenges."""
    from .vlt import convert, vault
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'vendor/university/tools/vanilla_map_extraction/tools'))
    from .map_volumes import district_volumes, stream_arenas
    work = Path(work)
    text = text or {}
    names = (Path(__file__).resolve().parent / 'names.txt').read_text(encoding='utf-8').splitlines()

    local, banks, hulls, frameworks, graph_names = {}, [], {}, [], {}
    for source, archive in _sources(game_root, dlc_bigs):
        entries = {e.path.replace('\\', '/').lower(): e for e in archive.entries}
        for path in entries:
            if path.startswith(GRAPHS) and path.endswith('.vlt') and '/' not in path[len(GRAPHS):]:
                graph_names[hash64(path[len(GRAPHS):-4])] = path[len(GRAPHS):-4]
        if FRAMEWORK + '.vlt' in entries and FRAMEWORK + '.bin' in entries:
            frameworks.append((archive, entries[FRAMEWORK + '.vlt'], entries[FRAMEWORK + '.bin']))
        for path, entry in entries.items():
            if path.startswith(LOCAL) and path.endswith('.vlt') and path[:-4] + '.bin' in entries:
                local.setdefault(path[len(LOCAL):-4], (source, archive, entry, entries[path[:-4] + '.bin']))
            elif path.startswith(BANKS) and path.endswith('.vlt') and path[:-4] + '.bin' in entries:
                banks.append((source, archive, entry, entries[path[:-4] + '.bin']))
            elif path.startswith(MISSIONS) and path.count('/') == 4:
                hulls.setdefault(path.split('/')[3], (archive, []))[1].append(entry)
    # The anywhere films' objective rows resolve only in data/db/skatercollections (b961 §1, b1050): it is read
    # last, so every challenge bank's own rows win.
    for source, archive in _sources(game_root, ()):
        entries = {e.path.replace('\\', '/').lower(): e for e in archive.entries}
        if SKATER_COLLECTIONS + '.vlt' in entries and SKATER_COLLECTIONS + '.bin' in entries:
            banks.append((source, archive, entries[SKATER_COLLECTIONS + '.vlt'], entries[SKATER_COLLECTIONS + '.bin']))
            break
    schema = work / 'schema'
    if not (schema / 'data/db/skaterschema.vlt').is_file():
        disc = next(a for s, a in _sources(game_root, ()))
        disc.extract_entries([e for e in disc.entries
                              if Path(e.path).name.lower() in {'skaterschema.bin', 'skaterschema.vlt'}], schema)

    def read_vault(archive, vlt_entry, bin_entry, folder):
        stem = work / folder / Path(vlt_entry.path.replace('\\', '/')).stem
        stem.parent.mkdir(parents=True, exist_ok=True)
        for entry, suffix in ((vlt_entry, '.vlt'), (bin_entry, '.bin')):
            stem.with_suffix(suffix).write_bytes(archive.read(entry))
        return convert(schema / 'data/db/skaterschema', stem, names), vault(stem)[1]

    rows, rows_by_hash, origin = {}, {}, {}
    for index, (source, archive, vlt_entry, bin_entry) in enumerate(banks):
        data, binary = read_vault(archive, vlt_entry, bin_entry, f'banks/{index}')
        for row in data['collections']:
            key = (row['class'], row['key'].casefold())
            if key in rows:
                continue
            rows[key] = (row['parent'], row['fields'])
            # A row whose key string is not in names.txt keeps its hash as `Hash_<16 hex>` (the killed it groups).
            hashed = int(row['key'][5:], 16) if row['key'].startswith('Hash_') else hash64(row['key'])
            rows_by_hash[row['class'], hashed] = row
            origin[key] = (source, binary)

    def binary_of(row):
        return origin.get((row['class'], row['key'].casefold()), (None, None))[1]

    framework, framework_binary = {}, {}
    for index, (archive, vlt_entry, bin_entry) in enumerate(frameworks):
        data, framework_bin = read_vault(archive, vlt_entry, bin_entry, f'framework/{index}')
        for row in data['collections']:
            if row['class'] == PARAMS:
                framework.setdefault(key_hash(row['key']), (row['parent'], row['fields']))
                framework_binary.setdefault(key_hash(row['key']), framework_bin)

    cache = {}

    def global_locators():
        from .map_starts import all_locators
        if 'records' not in cache:
            cache['records'] = all_locators(game_root, dlc_vaults)
        return cache['records']

    def volume_of(folder, instance):
        return next((v for v in district_volumes(folder, strict=False) if v['instance_id'] == '%016x' % instance), None)

    def tutorial(key, fields, bank_binary):
        """A tutorial row (b858): start and sign-up locators, the local parameters, its objective rows."""
        if key not in local:
            raise ValueError('no local data vault')
        _, archive, vlt_entry, bin_entry = local[key]
        data, binary = read_vault(archive, vlt_entry, bin_entry, 'local')
        own_row = next((r for r in data['collections'] if key_hash(r['key']) == key_hash(key)), None)
        own = (own_row or {}).get('fields', {})
        if own_row is not None and own_row['class'] == PARAMS:
            own = merged_fields(own_row, framework, local_params(data['collections']))
        world = int((fields.get(WORLD) or {}).get('data', '0' * 16)[:16], 16)
        district, world_row, layout = world_place(rows_by_hash, world, {d for d, _ in global_locators()})
        folders = []
        for hull in required_hulls(fields, bank_binary) or [key]:
            if hull in hulls:
                folders.append(work / 'hulls' / MISSIONS / hull)
                if not folders[-1].is_dir():
                    hulls[hull][0].extract_entries(hulls[hull][1], work / 'hulls')
        hull_locators = {}
        for folder in folders:
            for _, _, arena in stream_arenas(folder):
                for record in location_records(arena):
                    hull_locators.setdefault(record['locator'], []).append(record['matrix'])

        def place(name):
            found = global_locators().get((district, name), []) or hull_locators.get(name, [])
            if len({json.dumps(m) for m in found}) != 1:
                raise ValueError(f'locator {name}: {len(found)} records')
            return dict(locator=name, matrix=found[0])

        location = location_field(fields)
        if not location:
            raise ValueError('no Location')
        sign_up = place(cstring(bank_binary, int(location['data'], 16)).decode('utf-8'))
        start = place(cstring(binary, int(own[START]['data'], 16)).decode('utf-8')) if START in own else sign_up
        ignore = own.get(IGNORE_REPOSITION) or fields.get(IGNORE_REPOSITION)
        radius_up = radius(fields, SIGN_UP_RADIUS)
        title_id = (fields.get(TITLE) or {}).get('data') or None
        presentation = {name: decoded_events(own.get(field), binary, bank_binary) for name, field in PRESENTATION.items()}
        objectives = objective_rows(rows_by_hash, refs(fields.get(OBJECTIVES)), bank_binary, binary_of)
        state_events = objective_events(rows_by_hash, refs(fields.get(OBJECTIVES)), bank_binary, binary_of)
        park = {}
        if world_row:
            volumes = {int(v['instance_id'], 16): v for folder in folders for v in district_volumes(folder, strict=False)}
            park = dict(park=dict(world=world_row, layout=layout, **park_scene(
                [presentation, objectives, state_events], volumes, {n: m[0] for n, m in hull_locators.items()})))
        return dict(
            **park, id=key, family=TUTORIAL, map=label_of(district), district=district,
            title_id=title_id, title=text.get(title_id) if title_id else None,
            description_id=(fields.get(DESCRIPTION) or {}).get('data') or None,
            start=start, location=sign_up, sign_up_radius=radius_up or 4.0,
            discovery_radius=radius(fields, DISCOVERY_RADIUS) or radius_up or 4.0,
            spawn_offboard=bool(own.get(SPAWN_OFFBOARD, {}).get('data', '00')[:2] == '01'),
            persistent=own.get(PERSISTENT, {}).get('data', '00')[:2] == '01',
            ignore_initial_reposition=None if ignore is None else ignore.get('data', '00')[:2] == '01',
            presentation=presentation,
            object_dropper=(fields.get(ENABLE_OBJECT_DROPPER) or {}).get('data', '00')[:2] == '01',
            objective_flow=challenge_flow(rows_by_hash, key), **objective_listing(own),
            objectives=objectives, objective_events=state_events,
            locators=teleport_locators(key, (presentation, objectives, state_events), place))

    def sign_up_location(fields, bank_binary, district, folder):
        """The bank row's Location locator (the sign-up sphere's center, b842 / b843): the district's locators, else the
        challenge hull's; None when it is missing or not one record."""
        location = location_field(fields)
        if not location:
            return None
        name = cstring(bank_binary, int(location['data'], 16)).decode('utf-8')
        places = global_locators().get((district.casefold(), name), []) if district else []
        if not places and folder:
            places = [r['matrix'] for _, _, arena in stream_arenas(folder) for r in location_records(arena) if r['locator'] == name]
        return dict(locator=name, matrix=places[0]) if len({json.dumps(m) for m in places}) == 1 else None

    def race(key, fields, bank_binary):
        """A race row (b979): heats with their legs (split triggers in order, the last = the finish; gates), times,
        AI path filter and start; competitors from the bank row."""
        if key not in local:
            raise ValueError('no local data vault')
        if key not in hulls:
            raise ValueError('no hull')  # race_ind_01: a leftover beside race_indu_01..03
        _, archive, vlt_entry, bin_entry = local[key]
        data, binary = read_vault(archive, vlt_entry, bin_entry, 'local')
        by_hash = {(r['class'], key_hash(r['key'])): r for r in data['collections']}
        folder = work / 'hulls' / MISSIONS / key
        if not folder.is_dir():
            hulls[key][0].extract_entries(hulls[key][1], work / 'hulls')
        world = int((fields.get(WORLD) or {}).get('data', '0' * 16)[:16], 16)
        district = next((d for d, _ in global_locators() if hash64(d) == world), None)

        def merged(ref):
            out, seen = {}, set()
            while ref and ref not in seen and ref in by_hash:
                seen.add(ref)
                row = by_hash[ref]
                for name, value in row['fields'].items():
                    out.setdefault(name, value)
                ref = (ref[0], key_hash(row['parent'])) if row.get('parent') else None
            return out

        def i32(f, name, default=None):
            value = f.get(name)
            return struct.unpack('>i', bytes.fromhex(value['data'][:8]))[0] if value and value.get('data') else default

        def trigger(raw):
            dist, name, instance = parse_trigger(raw, binary)
            volume = volume_of(folder, instance)
            if volume is None:
                raise ValueError(f'hull lacks volume {name}')
            return dict(name=name, id='%016x' % instance, volume=volume)

        def start_of(name):
            found = [r['matrix'] for _, _, arena in stream_arenas(folder) for r in location_records(arena)
                     if r['locator'] == name]
            if not found and district:
                found = global_locators().get((district.casefold(), name), [])
            if len({json.dumps(m) for m in found}) != 1:
                raise ValueError(f'start locator {name}: {len(found)} records')
            # The racers' start slots (b989 / b992): child n of the locator is competitor n's start (the player 0).
            slots = next((s for _, _, arena in stream_arenas(folder) for s in [locator_slots(arena, name)] if s), [])
            return dict(locator=name, matrix=found[0], slots=slots)

        params = merged((PARAMS, hash64(key)))
        heats = []

        def ribbon(value):
            """A tSplineBankObject: {indicator, colour} row names (Hash_<16 hex> when the row is not in the database)."""
            raw = bytes.fromhex((value or {}).get('data') or ((((value or {}).get('array') or {}).get('items') or [''])[0]) or '')
            if len(raw) < 48:
                return None
            indicator, colour = struct.unpack_from('>Q', raw, 8)[0], struct.unpack_from('>Q', raw, 32)[0]
            name = lambda h: ribbon_names.get(h, 'Hash_%016X' % h) if h else None
            return dict(indicator=name(indicator), colour=name(colour)) if indicator else None

        def flag(f, field):
            value = (f.get(field) or {}).get('data')
            return bool(int(value[:2], 16)) if value else None

        def refspec_name(value):
            raw = bytes.fromhex((value or {}).get('data') or '')
            return icon_names.get(struct.unpack_from('>Q', raw, 8)[0]) if len(raw) >= 16 else None
        for heat_ref in refs(params.get(RACE_HEATS)):
            heat = merged(heat_ref)
            if START not in heat:
                raise ValueError('heat without StartLocation')
            paths = bytes.fromhex((heat.get(AI_PATHS) or {}).get('data') or '')
            names = []
            if len(paths) >= 0x328:
                for offset in struct.unpack_from('>200I', paths, 0):
                    name = cstring(binary, offset).decode('utf-8') if offset else ''
                    if name:
                        names.append(name)
            legs = []
            for leg_ref in refs(heat.get(LEGS)):
                leg = merged(leg_ref)
                splits = [trigger(bytes.fromhex(item)) for item in ((leg.get(SPLITS) or {}).get('array') or {}).get('items') or []]
                if not splits:
                    raise ValueError('leg without split triggers')
                gates = []
                for gate_ref in refs(leg.get(GATES)):
                    gate = merged(gate_ref)
                    raw = bytes.fromhex((gate.get(GATE_VOLUME) or {}).get('data') or '')
                    _, name, instance = parse_trigger(raw, binary)
                    gates.append(dict(name=name, id='%016x' % instance, volume=volume_of(folder, instance),
                                      indicator=_u32(gate.get(GATE_INDICATOR)), ribbon=ribbon(gate.get(GATE_RIBBON)),
                                      time_bonus=i32(gate, GATE_TIME_BONUS, 0), audio=_u32(gate.get(GATE_AUDIO))))
                legs.append(dict(end_time_bonus=i32(leg, END_TIME_BONUS, 0), splits=splits, gates=gates))
            if not legs:
                raise ValueError('heat without legs')
            heats.append(dict(
                key='%016x' % heat_ref[1],
                start=start_of(cstring(binary, int(heat[START]['data'][:8], 16)).decode('utf-8')),
                time_limit=i32(heat, TIME_LIMIT), time_limit_warning=i32(heat, TIME_LIMIT_WARNING),
                killed_it_time=radius(heat, KILLED_IT_TIME),
                ai_path_index_override=i32(heat, AI_PATH_INDEX_OVERRIDE, -1),
                race_speech_ai_pass_code=i32(heat, RACE_SPEECH_AI_PASS_CODE, 0),
                race_speech_ai_pass_delay=i32(heat, RACE_SPEECH_AI_PASS_DELAY, 0),
                include_321=_bool(heat.get(INCLUDE_321)),
                ai_paths=dict(names=names,
                              all_paths=struct.unpack_from('>I', paths, 0x320)[0] == 1 if len(paths) >= 0x328 else True,
                              param=struct.unpack_from('>I', paths, 0x324)[0] if len(paths) >= 0x328 else 0),
                legs=legs, outro_nis=outro_nis(heat.get(HEAT_OUTRO_NIS), binary)))
        if not heats:
            raise ValueError('no RaceHeats')

        def competitors(field):
            """tCompetitorInfo (b987): a text offset into the bank .bin naming an ai_characters row, and the kind
            (0 that character, 1 a random pick from a pool; races use 0)."""
            out = []
            for item in ((fields.get(field) or {}).get('array') or {}).get('items') or []:
                offset, kind = struct.unpack_from('>II', bytes.fromhex(item), 0)
                out.append(dict(character=cstring(bank_binary, offset).decode('utf-8'), kind=kind))
            return out

        # C.Objectives (race_shared setup_code@474-497, MakeObjectives): completion and the respawn hint rows.
        objectives = objective_rows(rows_by_hash, refs(fields.get(OBJECTIVES)), bank_binary, binary_of)
        title_id = (fields.get(TITLE) or {}).get('data') or None
        return dict(
            id=key, family=RACES, map=label_of(district) if district else None, district=district,
            title_id=title_id, title=text.get(title_id) if title_id else None,
            description_id=(fields.get(DESCRIPTION) or {}).get('data') or None,
            description_arg=int(((fields.get(DESCRIPTION_ARG) or {}).get('data') or '00')[:2], 16),
            location=sign_up_location(fields, bank_binary, district, folder),
            sign_up_radius=radius(fields, SIGN_UP_RADIUS), discovery_radius=radius(fields, DISCOVERY_RADIUS),
            challenge_type=_u32(fields.get(CHALLENGE_TYPE)),
            death_race_time=radius(fields, DEATH_RACE_TIME),
            competitors=competitors(COMPETITORS), online_competitors=competitors(ONLINE_COMPETITORS), heats=heats,
            teams=teams_of(fields, params, binary), intro_nis=framework_nis(by_hash, params, binary, key, INTRO_NIS),
            intro=framework_events(by_hash, params, binary, bank_binary, key, PRESENTATION['intro']),
            race_type=i32(params, RACE_TYPE, 0),
            objective_flow=challenge_flow(rows_by_hash, key), objectives=objectives,
            objective_volumes=called_volumes(objectives, lambda instance: volume_of(folder, instance)),
            locators=teleport_locators(key, objectives, start_of),
            team_intro_delay=_f32(framework_field(by_hash, params, binary, key, TEAM_INTRO_DELAY)[0]),
            gates=dict(skipable=flag(params, RACE_SKIPABLE), max_minimap_icons=i32(params, RACE_MAX_MINIMAP_ICONS),
                       grey_icon=refspec_name(params.get(RACE_GREY_ICON)), grey_ribbon=ribbon(params.get(RACE_GREY_RIBBON)),
                       final_ribbon=ribbon(params.get(RACE_FINAL_RIBBON)),
                       leg_finish_ribbon=ribbon(params.get(RACE_LEG_FINISH_RIBBON))))

    def framework_field(by_hash, params, binary, key, field):
        """A local field, else the first framework parent's that has it: (value, the .bin it points into)."""
        if params.get(field):
            return params[field], binary
        ref, seen = (PARAMS, hash64(key)), set()
        while ref in by_hash and ref not in seen:
            seen.add(ref)
            parent = by_hash[ref].get('parent')
            ref = (PARAMS, key_hash(parent)) if parent else None
        parent = ref[1] if ref else None
        while parent in framework and parent not in seen:
            seen.add(parent)
            grand, own = framework[parent]
            if own.get(field):
                return own[field], framework_binary.get(parent)
            parent = key_hash(grand) if grand else None
        return None, None

    def framework_events(by_hash, params, binary, bank_binary, key, field):
        """C.IntroPresentationEvents of a contest or race (nis_overview, b1080): the local row's, else the first
        framework parent's, decoded from the .bin it points into."""
        value, source = framework_field(by_hash, params, binary, key, field)
        return decoded_events(value, source, binary, bank_binary)

    def framework_nis(by_hash, params, binary, key, field):
        """C.OutroNIS / C.IntroNIS (b1078, b1080): the local rows', else the first framework parent's that has one (its
        scene name points into that row's .bin)."""
        found = outro_nis(params.get(field), binary)
        ref, seen = (PARAMS, hash64(key)), set()
        while ref in by_hash and ref not in seen:
            seen.add(ref)
            parent = by_hash[ref].get('parent')
            ref = (PARAMS, key_hash(parent)) if parent else None
        parent = ref[1] if ref and not params.get(field) else None
        while found is None and parent in framework and parent not in seen:
            seen.add(parent)
            grand, own = framework[parent]
            if own.get(field):
                found = outro_nis(own[field], framework_binary.get(parent))
                break
            parent = key_hash(grand) if grand else None
        return found

    def teams_of(fields, params, binary):
        """The team setup of a contest / race row (b1080 section 6): the bank row's Teams and IsGVR, and the local
        TeamNames (text ids; team 2's name is a random pick from them)."""
        names = []
        for item in ((params.get(TEAM_NAMES) or {}).get('array') or {}).get('items') or []:
            offset = struct.unpack_from('>I', bytes.fromhex(item), 0)[0]
            if offset and binary is not None and offset < len(binary):
                names.append(cstring(binary, offset).decode('utf-8'))
        on = lambda f: ((fields.get(f) or {}).get('data') or '00')[:2] == '01'
        # The team logos (field E10D67CDC096505D, research b1098): per team the logo row's texture name in the menu
        # export (fedynamic data/fe/cas/logos), `current_singleplayer` / `current` for the player's career logo, ''
        # for an unknown row.
        logos = [team_logo_asset(TEAM_LOGO_NAMES.get(item[:16].upper(), ''))
                 for item in ((params.get(TEAM_LOGOS) or {}).get('array') or {}).get('items') or []]
        if on(IS_GVR):
            # 82561D50: an IsGVR row (8255B050 reads it) shows logo_goofy / logo_regular instead of its list.
            logos = [team_logo_asset('logo_goofy'), team_logo_asset('logo_regular')]
        return dict(enabled=on(TEAMS), gvr=on(IS_GVR), names=names, logos=logos)

    def contest(key, fields, bank_binary, family):
        """A contest or demo row (b1009): its rounds from the local vault; competitors from the bank row."""
        if key not in local:
            raise ValueError('no local data vault')
        _, archive, vlt_entry, bin_entry = local[key]
        data, binary = read_vault(archive, vlt_entry, bin_entry, 'local')
        by_hash = {(r['class'], key_hash(r['key'])): r for r in data['collections']}

        def merged(ref):
            out, seen = {}, set()
            while ref and ref not in seen and ref in by_hash:
                seen.add(ref)
                row = by_hash[ref]
                for name, value in row['fields'].items():
                    out.setdefault(name, value)
                ref = (ref[0], key_hash(row['parent'])) if row.get('parent') else None
            return out

        def num(f, name, kind, default=None):
            value = (f.get(name) or {}).get('data')
            if not value:
                return default
            raw = bytes.fromhex(value)
            return {'i16': lambda: struct.unpack_from('>h', raw)[0], 'i32': lambda: struct.unpack_from('>i', raw)[0],
                    'f32': lambda: round(struct.unpack_from('>f', raw)[0], 6), 'bool': lambda: raw[0] != 0}[kind]()

        def round_speech(f):
            """The round's tSpeechInfo lines (b1096: {u32 character, u16 script id, u16}) and the lead timings."""
            out = {}
            for key, name in (('new_leader', 'AudioNewLeader'), ('lead_late', 'AudioLeadLate'), ('lead_early', 'AudioLeadEarly'),
                              ('round_start', 'AudioRoundStart'), ('round_start_history', 'AudioRoundStartHistory'),
                              ('round_end', 'AudioRoundEnd'), ('round_end_warning', 'AudioRoundEndWarning'),
                              ('out_of_bounds_warning', 'AudioOutOfBoundsWarning'), ('run_complete', 'AudioRunComplete'),
                              ('results', 'AudioResultsScreen'), ('results_win', 'AudioResultsScreenWin'),
                              ('results_lose', 'AudioResultsScreenLose'), ('eliminated', 'AudioEliminated'),
                              ('restart_last_chance_complete', 'AudioRestartLastChanceComplete'),
                              ('restart_last_chance_bail', 'AudioRestartLastChanceBail')):
                raw = bytes.fromhex((f.get(_field(name)) or {}).get('data') or '')
                if len(raw) >= 6 and struct.unpack_from('>H', raw, 4)[0]:
                    out[key] = dict(character=struct.unpack_from('>I', raw)[0], line=struct.unpack_from('>H', raw, 4)[0])
            for key, name in (('new_leader_points', 'AudioNewLeaderPoints'), ('new_leader_time', 'AudioNewLeaderTime'),
                              ('lead_late_time', 'AudioLeadLateTime'), ('lead_early_time', 'AudioLeadEarlyTime'),
                              ('round_end_warning_time', 'AudioRoundEndWarningTime'),
                              ('out_of_bounds_warning_time', 'AudioOutOfBoundsWarningTime')):
                value = num(f, _field(name), 'i16')
                if value is not None:
                    out[key] = value
            return out

        def locator(f, name):
            value = (f.get(name) or {}).get('data')
            return cstring(binary, int(value[:8], 16)).decode('utf-8') if value and int(value[:8], 16) else None

        def volume_name(raw):
            try:
                return parse_trigger(raw, binary)[1]
            except (ValueError, struct.error, IndexError):
                return None

        def volume_ref(raw):
            try:
                _, name, instance = parse_trigger(raw, binary)
                return dict(name=name, instance=instance)
            except (ValueError, struct.error, IndexError):
                return None

        params = merged((PARAMS, hash64(key)))
        outro = framework_nis(by_hash, params, binary, key, OUTRO_NIS)
        rounds = []
        for item in ((params.get(CONTEST_ROUNDS) or {}).get('array') or {}).get('items') or []:
            ref = (f'Hash_{item[:16]}', int(item[16:32], 16))
            r = merged(ref)
            paths = bytes.fromhex((r.get(ROUND_PATHS) or {}).get('data') or '')
            names = []
            if len(paths) >= 0x328:
                for offset in struct.unpack_from('>200I', paths, 0):
                    name = cstring(binary, offset).decode('utf-8') if offset else ''
                    if name:
                        names.append(name)
            boundary = (r.get(ROUND_BOUNDARY) or {}).get('data')
            path_end = (r.get(PATH_END_VOLUME) or {}).get('data')
            spots = ((r.get(SPOT_VOLUMES) or {}).get('array') or {}).get('items') or []
            restarts = ((r.get(RESTART_VOLUMES) or {}).get('array') or {}).get('items') or []
            rounds.append(dict(
                key='%016x' % ref[1], variant=num(r, CONTEST_VARIANT, 'i32', 0), run_type=num(r, RUN_TYPE, 'i32', 0),
                round_time=num(r, ROUND_TIME, 'i16', 0), ai_adjustment=num(r, AI_SCORE_ADJUSTMENT, 'f32', 1.0),
                cumulative=num(r, CUMULATIVE, 'bool', False), cumulative_min=num(r, CUMULATIVE_MIN, 'i32', 0),
                solo_runs=num(r, SOLO_RUN_NUM, 'i16', 1), solo_ai_min=num(r, SOLO_AI_MIN, 'i16', 0),
                solo_ai_max=num(r, SOLO_AI_MAX, 'i16', 0), demo_target=num(r, DEMO_TARGET, 'i32'),
                demo_sponsors=num(r, DEMO_SPONSORS, 'bool', False),
                restart_on_wipeout=num(r, RESTART_ON_WIPEOUT, 'bool', False),
                start=locator(r, START), wait=locator(r, WAIT_LOCATION),
                boundary=volume_name(bytes.fromhex(boundary)) if boundary else None,
                spot_volumes=[n for n in (volume_name(bytes.fromhex(i)) for i in spots) if n],
                _volume_refs=dict(boundary=volume_ref(bytes.fromhex(boundary)) if boundary else None,
                                  spots=[v for v in (volume_ref(bytes.fromhex(i)) for i in spots) if v],
                                  path_end=volume_ref(bytes.fromhex(path_end)) if path_end else None,
                                  restart=[volume_ref(bytes.fromhex(i)) for i in restarts]),
                result_columns=[(r.get(c) or {}).get('data') or '' for c in RESULT_COLUMNS],
                speech=round_speech(r),
                hulls=required_hulls(r, binary, ROUND_HULLS),
                presentation={k: e for k, f in ROUND_PRESENTATION.items() if (e := decoded_events(r.get(f), binary, bank_binary))},
                ai_paths=dict(names=names,
                              all_paths=struct.unpack_from('>I', paths, 0x320)[0] == 1 if len(paths) >= 0x328 else True,
                              param=struct.unpack_from('>I', paths, 0x324)[0] if len(paths) >= 0x328 else 0)))
        if not rounds:
            raise ValueError('no ContestRounds')

        def competitors(field):
            out = []
            for item in ((fields.get(field) or {}).get('array') or {}).get('items') or []:
                offset, kind = struct.unpack_from('>II', bytes.fromhex(item), 0)
                out.append(dict(character=cstring(bank_binary, offset).decode('utf-8'), kind=kind))
            return out

        world = int((fields.get(WORLD) or {}).get('data', '0' * 16)[:16], 16)
        district = next((d for d, _ in global_locators() if hash64(d) == world), None)
        # The start locators sit in the contest's hull (missions/<key>), else in the district's locators.
        hull = None
        if key in hulls:
            hull = work / 'hulls' / MISSIONS / key
            if not hull.is_dir():
                hulls[key][0].extract_entries(hulls[key][1], work / 'hulls')
        for r in rounds:
            found = [rec['matrix'] for _, _, arena in stream_arenas(hull) for rec in location_records(arena)
                     if rec['locator'] == r['start']] if hull and r['start'] else []
            source = hull if found else None
            if not found and r['start']:
                # Some rows name another contest's locators (street_dtwn_01 uses street_dwtn_02's): that contest's hull.
                for other in sorted((h for h in hulls if r['start'].startswith(h + '_')), key=len, reverse=True):
                    folder = work / 'hulls' / MISSIONS / other
                    if not folder.is_dir():
                        hulls[other][0].extract_entries(hulls[other][1], work / 'hulls')
                    found = [rec['matrix'] for _, _, arena in stream_arenas(folder) for rec in location_records(arena)
                             if rec['locator'] == r['start']]
                    if found:
                        source = folder
                        break
            if not found and district and r['start']:
                found = global_locators().get((district.casefold(), r['start']), [])
            r['start_matrix'] = found[0] if len({json.dumps(m) for m in found}) == 1 else None
            # setup_round: AI.RepositionAI(id, CurRound.StartLocation, id, ...) (contest_shared @430-442): competitor n
            # stands on child n of the start locator, like the race heats (b992); the player is 0.
            r['start_slots'] = next((s for _, _, arena in stream_arenas(source) for s in [locator_slots(arena, r['start'])] if s),
                                    []) if source and r['start'] else []
            # The round boundary and spot volumes (run_round trigger enter / exit: inBoundary, inNumSpotVol), the
            # shapes from the hull the round's locators came from (as the race gates).
            refs = r.pop('_volume_refs')
            def shape(ref):
                found = volume_of(source, ref['instance']) if source and ref else None
                return dict(name=ref['name'], id='%016x' % ref['instance'], volume=found) if found else None
            r['boundary_volume'] = shape(refs['boundary'])
            r['spot_volume_shapes'] = [v for v in (shape(x) for x in refs['spots']) if v]
            r['path_end_volume'] = shape(refs['path_end'])
            # Kept in place (None where unresolved): run_round indexes them by the rider's start slot (@389).
            r['restart_volumes'] = [shape(x) for x in refs['restart']]
        # The challenge's music playlist (8248B258 reads challenge attrib 874EC914B4D34708; default 614B4D4D82510720).
        playlist = (params.get(MUSIC_PLAYLIST) or fields.get(MUSIC_PLAYLIST) or {}).get('data') or ''
        title_id = (fields.get(TITLE) or {}).get('data') or None
        return dict(
            music_playlist=playlist[16:32].upper() if len(playlist) >= 32 else '614B4D4D82510720',
            id=key, family=family, demo=family == 'demos', map=label_of(district) if district else None, district=district,
            title_id=title_id, title=text.get(title_id) if title_id else None,
            description_id=(fields.get(DESCRIPTION) or {}).get('data') or None,
            location=sign_up_location(fields, bank_binary, district, hull),
            sign_up_radius=radius(fields, SIGN_UP_RADIUS), discovery_radius=radius(fields, DISCOVERY_RADIUS),
            challenge_type=_u32(fields.get(CHALLENGE_TYPE)), music_type=num(params, MUSIC_TYPE, 'i32', num(fields, MUSIC_TYPE, 'i32')),
            competitors=competitors(COMPETITORS), rounds=rounds, outro_nis=outro,
            sign_up_events=decoded_events(fields.get(SIGN_UP_EVENTS), bank_binary), sign_up_seen=SIGN_UP_SEEN.get(key),
            teams=dict(teams_of(fields, params, binary), competitors_regular=competitors(GVR_COMPETITORS_REGULAR),
                       competitors_goofy=competitors(GVR_COMPETITORS_GOOFY)),
            intro_nis=framework_nis(by_hash, params, binary, key, INTRO_NIS),
            intro=framework_events(by_hash, params, binary, bank_binary, key, PRESENTATION['intro']),
            team_intro_delay=_f32(framework_field(by_hash, params, binary, key, TEAM_INTRO_DELAY)[0]),
            lead_messages={k: v for k, v in ((k, (framework_field(by_hash, params, binary, key, _field(f))[0] or {}).get('data'))
                                             for k, f in (('you', 'CentralMessageHALIDNewLeadYou'), ('other', 'CentralMessageHALIDNewLead'))) if v},
            return_to_area=(framework_field(by_hash, params, binary, key, RETURN_MESSAGE)[0] or {}).get('data'),
            team_indication=(framework_field(by_hash, params, binary, key, _field('CentralMessageHALIDTeamIndication'))[0] or {}).get('data'))

    def follow(key, fields, bank_binary, family=FOLLOW):
        """A row of the objectives_shared graph: follow the leader (b875 / b1006: the start with its slots, the player 0
        and the leader 1, the end volume the leader and the player race to), films (b999) and anywhere films (b1003: no
        start, the run begins where the player is, no hull needed) and the Hall of Meat (b1005: the same row shape plus
        its time limit). The local params over their framework parents and the objective groups."""
        anywhere = family in (ANYWHERE_FILMS, ANYWHERE_PHOTOS)
        if key not in local:
            raise ValueError('no local data vault')
        # Single player Hall of Meat rows (hom_*_sp) use the hull of their row without the suffix.
        hull = key if key in hulls or not key.endswith('_sp') else key[:-3]
        hull = next((h for h in required_hulls(fields, bank_binary) if h in hulls), hull)
        if hull not in hulls and not anywhere:
            raise ValueError('no hull')
        _, archive, vlt_entry, bin_entry = local[key]
        data, binary = read_vault(archive, vlt_entry, bin_entry, 'local')
        own_row = next((r for r in data['collections'] if r['class'] == PARAMS and key_hash(r['key']) == hash64(key)), None)
        if own_row is None:
            raise ValueError('no params row')
        p, parent = dict(own_row['fields']), own_row['parent']
        # The challenge's HighlightDefinition (C.HighlightDefinition, b1005: the Hall of Meat's best bail clip) with
        # the .bin its scene names point into: the row's own local vault, else the framework row it inherits from.
        highlight = None
        if (own_row['fields'].get(HIGHLIGHT) or {}).get('data'):
            highlight = highlight_definition(bytes.fromhex(own_row['fields'][HIGHLIGHT]['data']), binary)
        for parent_hash, more, from_local in ancestors(parent, local_params(data['collections']), framework):
            if highlight is None and (more.get(HIGHLIGHT) or {}).get('data'):
                highlight = highlight_definition(bytes.fromhex(more[HIGHLIGHT]['data']),
                                                 binary if from_local else framework_binary.get(parent_hash))
            for name, value in more.items():
                p.setdefault(name, value)
        if highlight is None and (fields.get(HIGHLIGHT) or {}).get('data'):
            highlight = highlight_definition(bytes.fromhex(fields[HIGHLIGHT]['data']), bank_binary)
        folder = work / 'hulls' / MISSIONS / hull
        if hull in hulls and not folder.is_dir():
            hulls[hull][0].extract_entries(hulls[hull][1], work / 'hulls')
        folder = folder if folder.is_dir() else None
        world = int((fields.get(WORLD) or {}).get('data', '0' * 16)[:16], 16)
        district = next((d for d, _ in global_locators() if hash64(d) == world), None)

        def raw(name):
            return bytes.fromhex(((p.get(name) or fields.get(name)) or {}).get('data') or '')

        def f32(name, default=None):
            b = raw(name)
            return round(struct.unpack('>f', b[:4])[0], 6) if len(b) >= 4 else default

        def flag(name, default=False):
            b = raw(name)
            return b[0] != 0 if b else default

        def number(name, default=None):
            """A float field, or an int field (whole values read as a tiny float are taken as the int)."""
            b = raw(name)
            if len(b) < 4:
                return default
            value = struct.unpack('>f', b[:4])[0]
            return struct.unpack('>i', b[:4])[0] if 0 < abs(value) < 1e-30 else round(value, 6)

        def i16(name, default=None):
            b = raw(name)
            return struct.unpack('>h', b[:2])[0] if len(b) >= 2 else default

        def trigger(name):
            b = raw(name)
            if not b or folder is None:
                return None
            try:
                _, volume_name, instance = parse_trigger(b, binary)
            except (ValueError, struct.error, IndexError):
                return None
            shape = volume_of(folder, instance)
            return dict(name=volume_name, id='%016x' % instance, volume=shape) if shape else None

        start_raw = raw(START)
        start = None
        if start_raw and struct.unpack('>I', start_raw[:4])[0]:
            start_name = cstring(binary, struct.unpack('>I', start_raw[:4])[0]).decode('utf-8')
            starts = [r['matrix'] for _, _, arena in stream_arenas(folder) for r in location_records(arena)
                      if r['locator'] == start_name] if folder else []
            # As with the contests: a row can name another hull's locator. hom_univ_08_sp's start, objective volumes
            # and sign-up all name hom_univ_09_* (the hull missions/hom_univ_09; no challenge row of that name), so
            # the hull that holds the start is the challenge's hull.
            for other in sorted((h for h in hulls if start_name.startswith(h + '_') and h != hull), key=len, reverse=True):
                if starts:
                    break
                other_folder = work / 'hulls' / MISSIONS / other
                if not other_folder.is_dir():
                    hulls[other][0].extract_entries(hulls[other][1], work / 'hulls')
                starts = [r['matrix'] for _, _, arena in stream_arenas(other_folder) for r in location_records(arena)
                          if r['locator'] == start_name]
                if starts:
                    folder = other_folder
            if not starts and district:
                starts = global_locators().get((district.casefold(), start_name), [])
            if len({json.dumps(m) for m in starts}) != 1:
                raise ValueError(f'start locator {start_name}: {len(starts)} records')
            slots = next((s for _, _, arena in stream_arenas(folder) for s in [locator_slots(arena, start_name)] if s), []) if folder else []
            start = dict(locator=start_name, matrix=starts[0], slots=slots)
        elif not anywhere and family not in (HALL_OF_MEAT, FREESKATE):
            raise ValueError('no StartLocation')
        paths = raw(ROUND_PATHS)
        names = [n for n in (cstring(binary, o).decode('utf-8') if o else '' for o in (struct.unpack_from('>200I', paths, 0) if len(paths) >= 0x328 else ())) if n]
        competitors = []
        for item in ((fields.get(COMPETITORS) or {}).get('array') or {}).get('items') or []:
            offset, kind = struct.unpack_from('>II', bytes.fromhex(item), 0)
            competitors.append(dict(character=cstring(bank_binary, offset).decode('utf-8'), kind=kind))
        sign_up = sign_up_location(fields, bank_binary, district, folder)
        title_id = (fields.get(TITLE) or {}).get('data') or None
        objectives = dict(owned=objective_programs(rows_by_hash, fields.get(OWNED), bank_binary, binary_of),
                          killed=objective_programs(rows_by_hash, fields.get(KILLED), bank_binary, binary_of))
        if family == FREESKATE and not objectives['owned']:
            objectives['owned'] = activity_objectives(rows_by_hash, fields, bank_binary, binary_of)
        # A group with PointRequirement > 0 gets the default collection's global_points_objective as its master,
        # appended after its rows (82C6D4D8 from MakeObjectivesFromGroup 82C60CC0; laptop rounds 21 / 22).
        points = dict(owned=group_points(rows_by_hash, fields.get(OWNED)) or 0,
                      killed=group_points(rows_by_hash, fields.get(KILLED)) or 0)
        master_row = rows_by_hash.get(MASTER_OBJECTIVE)
        for side, value in points.items():
            if value > 0 and master_row is not None and objectives[side]:
                master = objective_rows(rows_by_hash, [MASTER_OBJECTIVE], binary_of(master_row) or bank_binary, binary_of)
                objectives[side].extend(dict(m, master=True) for m in master)
        # The volumes the objectives test (ObjectiveTrigger.IsInVolume / EnteredVolume / ... with the instance id and
        # `DISTRICT|name`): their shapes from the challenge's hull, armed by the host with the run. A film's spot
        # volumes are only in its hull, not in the map's trigger volumes (none on the maps, 2026-11-13).
        volumes = called_volumes(objectives, lambda instance: volume_of(folder, instance) if folder is not None else None)
        # TrackUniqueTrickGroup (b1056: MakeObjectivesFromGroup 82C60CC0 stores the referenced challenge_trick_group
        # key in each group's +0x78), from the challenge's local data: the RefSpec's key, None when absent or zero.
        tracked = p.get(TRACK_UNIQUE_TRICK_GROUP) or fields.get(TRACK_UNIQUE_TRICK_GROUP) or {}
        tracked_raw = bytes.fromhex(tracked.get('data') or '') or next((bytes.fromhex(i) for i in ((tracked.get('array') or {}).get('items') or [])), b'')
        tracked_key = struct.unpack_from('>Q', tracked_raw, 8)[0] if len(tracked_raw) >= 16 else 0
        return dict(
            id=key, family=family, map=label_of(district) if district else None, district=district,
            track_unique_trick_group=('%016x' % tracked_key) if tracked_key else None,
            title_id=title_id, title=text.get(title_id) if title_id else None,
            description_id=(fields.get(DESCRIPTION) or {}).get('data') or None,
            challenge_type=_u32(fields.get(CHALLENGE_TYPE)), location=sign_up,
            sign_up_radius=radius(fields, SIGN_UP_RADIUS), discovery_radius=radius(fields, DISCOVERY_RADIUS),
            start=start,
            end_volume=trigger(FTL_END_VOLUME), boundary=trigger(CHALLENGE_BOUNDARY),
            max_follow_distance=number(FTL_MAX_DISTANCE),
            countdown_delay=f32(COUNTDOWN_DELAY), prefilm_time=f32(PREFILM_TIME), total_film_time=f32(TOTAL_FILM_TIME),
            film_low_limit=i16(FILM_LOW_LIMIT),
            time_before_replay=f32(TIME_BEFORE_REPLAY), out_of_bounds_time=number(OUT_OF_BOUNDS_TIME),
            owned_display_time=f32(OWNED_TIME), killed_display_time=f32(KILLED_TIME),
            allow_player_bail=flag(ALLOW_PLAYER_BAIL, family == FOLLOW), allow_objective_failure=flag(ALLOW_OBJECTIVE_FAILURE),
            allow_session_markers=flag(ALLOW_SESSION_MARKERS), reset_ai_on_bail=flag(RESET_AI_ON_BAIL, True),
            reset_ai_on_marker=flag(RESET_AI_ON_MARKER, True), reset_objectives_on_marker=flag(RESET_OBJECTIVES_ON_MARKER),
            spawn_offboard=flag(SPAWN_OFFBOARD),
            time_limit=number(TIME_LIMIT), disable_time_limit_for_single_player=flag(DISABLE_TIME_LIMIT_SP),
            disable_hom=flag(DISABLE_HOM),
            intro=decoded_events(p.get(PRESENTATION['intro']), binary, bank_binary),
            ai_paths=dict(names=names, all_paths=struct.unpack_from('>I', paths, 0x320)[0] == 1 if len(paths) >= 0x328 else True,
                          param=struct.unpack_from('>I', paths, 0x324)[0] if len(paths) >= 0x328 else 0),
            competitors=competitors,
            objective_volumes=volumes,
            **manual_connector(fields, p, binary, lambda instance: volume_of(folder, instance) if folder is not None else None),
            highlight=highlight,
            photo_layout=photo_layout(rows_by_hash, p.get(PHOTO_LAYOUT)),
            photo_layout_two_page=photo_layout_two_page(rows_by_hash, p.get(PHOTO_LAYOUT)),
            photo_layout_kind=photo_layout_kind(rows_by_hash, p.get(PHOTO_LAYOUT)),
            photo_effects=photo_effects(rows_by_hash, origin, p.get(PHOTO_LAYOUT)),
            photo_slot=_u32(fields.get(PHOTO_SLOT)) or 0,
            description_arg=int(((fields.get(DESCRIPTION_ARG) or {}).get('data') or '00')[:2], 16),
            central_messages={k: v for k, v in ((k, ((p.get(f) or fields.get(f)) or {}).get('data')) for k, f in CENTRAL_MESSAGES.items()) if v},
            speech=speech_lines(p, fields), **character_override(p, fields),
            objective_flow=challenge_flow(rows_by_hash, key),
            **objective_listing(p),
            owned_points=points['owned'], killed_points=points['killed'],
            objectives=objectives,
            activity=dict(type=_u32(fields.get(ACTIVITY_TYPE)), accumulation_type=_u32(p.get(ACCUMULATION_TYPE) or fields.get(ACCUMULATION_TYPE)),
                          required_points=number(REQUIRED_POINTS), required_time=number(REQUIRED_TIME),
                          goal_adjustment=number(GOAL_ADJUSTMENT),
                          objectives_solo=objective_rows(rows_by_hash, refs(p.get(OBJECTIVES_SOLO) or fields.get(OBJECTIVES_SOLO)),
                                                         bank_binary, binary_of)) if family == FREESKATE else None)

    def one_up(key, fields, bank_binary):
        """A 1-Up row (b1055 §3): the local params over the 1-Up and turn-based framework rows, the per-round start and
        wait locators (StartLocationRotation / WaitLocationRotation, resolved in the row's hull `_<key>`), the pro
        (Competitors), the thresholds and score multipliers, the intro events and the central texts."""
        if key not in local:
            raise ValueError('no local data vault')
        _, archive, vlt_entry, bin_entry = local[key]
        data, binary = read_vault(archive, vlt_entry, bin_entry, 'local')
        own_row = next((r for r in data['collections'] if r['class'] == PARAMS and key_hash(r['key']) == hash64(key)), None)
        if own_row is None:
            raise ValueError('no params row')
        p, parent = dict(own_row['fields']), own_row['parent']
        # C.HighlightDefinition (the reel's best landed line, b1055 perform_run / highlight_reel), as Hall of Meat.
        highlight = None
        if (own_row['fields'].get(HIGHLIGHT) or {}).get('data'):
            highlight = highlight_definition(bytes.fromhex(own_row['fields'][HIGHLIGHT]['data']), binary)
        for parent_hash, more, from_local in ancestors(parent, local_params(data['collections']), framework):
            if highlight is None and (more.get(HIGHLIGHT) or {}).get('data'):
                highlight = highlight_definition(bytes.fromhex(more[HIGHLIGHT]['data']),
                                                 binary if from_local else framework_binary.get(parent_hash))
            for name, value in more.items():
                p.setdefault(name, value)
        if highlight is None and (fields.get(HIGHLIGHT) or {}).get('data'):
            highlight = highlight_definition(bytes.fromhex(fields[HIGHLIGHT]['data']), bank_binary)

        def raw(name):
            return bytes.fromhex(((p.get(_field(name)) or fields.get(_field(name))) or {}).get('data') or '')

        def number(name, default=None):
            b = raw(name)
            if len(b) < 4:
                return default
            value = struct.unpack('>f', b[:4])[0]
            return struct.unpack('>i', b[:4])[0] if 0 < abs(value) < 1e-30 else round(value, 6)

        def flag(name, default):
            b = raw(name)
            return b[0] != 0 if b else default

        def rotation(name):
            items = ((p.get(_field(name)) or {}).get('array') or {}).get('items') or []
            out = []
            for item in items:
                offset = struct.unpack_from('>I', bytes.fromhex(item), 0)[0]
                if offset:
                    out.append(cstring(binary, offset).decode('utf-8'))
            return out

        hull = '_' + key if '_' + key in hulls else key
        hull = next((h for h in required_hulls(fields, bank_binary) if h in hulls), hull)
        if hull not in hulls:
            raise ValueError('no hull')
        folder = work / 'hulls' / MISSIONS / hull
        if not folder.is_dir():
            hulls[hull][0].extract_entries(hulls[hull][1], work / 'hulls')
        world = int((fields.get(WORLD) or {}).get('data', '0' * 16)[:16], 16)
        district = next((d for d, _ in global_locators() if hash64(d) == world), None)
        records = {}
        for _, _, arena in stream_arenas(folder):
            for r in location_records(arena):
                records.setdefault(r['locator'], r['matrix'])

        def place(name):
            if name in records:
                return dict(locator=name, matrix=records[name])
            found = global_locators().get((district.casefold(), name), []) if district else []
            if len({json.dumps(m) for m in found}) != 1:
                raise ValueError(f'locator {name}: {len(found)} records')
            return dict(locator=name, matrix=found[0])

        starts = [place(n) for n in rotation('StartLocationRotation')]
        waits = [place(n) for n in rotation('WaitLocationRotation')]
        if not starts or not waits:
            raise ValueError('no start / wait rotation')
        competitors = []
        for item in ((fields.get(COMPETITORS) or {}).get('array') or {}).get('items') or []:
            offset, kind = struct.unpack_from('>II', bytes.fromhex(item), 0)
            competitors.append(dict(character=cstring(bank_binary, offset).decode('utf-8'), kind=kind))
        title_id = (fields.get(TITLE) or {}).get('data') or None
        levels = ('Easy', 'Medium', 'Hard', 'VeryHard', 'Extreme')
        texts = {name: ((p.get(_field(name)) or fields.get(_field(name))) or {}).get('data') for name in (
            'CentralMessageHALIDDidNotBeatHighScore', 'CentralMessageHALIDNameBailed', 'CentralMessageHALIDRoundOver',
            'CentralMessageHALIDSetScore', 'CentralMessageHALIDYourTurn', 'ModifiedCentralMessageHALIDBailed',
            'ModifiedCentralMessageHALIDOneUpped')}
        return dict(
            id=key, family='1ups', map=label_of(district) if district else None, district=district,
            title_id=title_id, title=text.get(title_id) if title_id else None,
            description_id=(fields.get(DESCRIPTION) or {}).get('data') or None,
            challenge_type=_u32(fields.get(CHALLENGE_TYPE)), location=sign_up_location(fields, bank_binary, district, folder),
            sign_up_radius=radius(fields, SIGN_UP_RADIUS), discovery_radius=radius(fields, DISCOVERY_RADIUS),
            starts=starts, waits=waits, competitors=competitors,
            time_limit=number('TimeLimit', 20.0), cumulative=flag('CumulativeScoring', True),
            pro_goes_first=flag('ProGoesFirst', True), allow_player_bail=flag('AllowPlayerBail', False),
            thresholds=[number('AIPathScoreThreshold' + level, 0) for level in levels[1:]],
            multipliers=[number('AIScoreMultiplier' + level, d) for level, d in zip(levels, (0.95, 1.0, 1.05, 1.1, 1.15))],
            intro=decoded_events(p.get(PRESENTATION['intro']), binary, bank_binary),
            central_messages={k: v for k, v in texts.items() if v}, highlight=highlight,
            **manual_connector(fields, p, binary, lambda instance: volume_of(folder, instance)))

    class_of = lambda name: 'Hash_%016X' % hash64(name)
    ribbon_names = {hash64(k): k for (c, k) in rows if c in (class_of('ribbon_indicator'), class_of('ribbon_spline_colour'))}
    icon_names = {hash64(k): k for (c, k) in rows if c == class_of('fe_map_icons')}
    result, tutorials, races, contests, follows, films, skipped = [], [], [], [], [], [], []
    homs, photos, one_ups, activities = [], [], [], []
    hull_lists = {}
    for (cls, key), (parent, _) in sorted(rows.items()):
        if cls != CHALLENGE or key.endswith('_ol'):
            continue
        fields, walked = chain(rows, cls, key)
        hull_lists[key] = required_hulls(fields, origin[cls, key][1]) or [key]
        if TUTORIAL in walked[1:]:
            try:
                tutorials.append(tutorial(key, fields, origin[cls, key][1]))
            except (KeyError, ValueError, StopIteration) as error:
                skipped.append(f'{key} ({error})')
            continue
        contest_family = next((f for f in CONTEST_FAMILIES if f in walked[1:]), None)
        if contest_family and key not in ('street', 'vert'):
            try:
                contests.append(contest(key, fields, origin[cls, key][1], contest_family))
            except (KeyError, ValueError, StopIteration, struct.error) as error:
                skipped.append(f'{key} ({error})')
            continue
        if RACES in walked[1:]:
            try:
                races.append(race(key, fields, origin[cls, key][1]))
            except (KeyError, ValueError, StopIteration, struct.error) as error:
                skipped.append(f'{key} ({error})')
            continue
        if FOLLOW in walked[1:]:
            try:
                follows.append(follow(key, fields, origin[cls, key][1]))
            except (KeyError, ValueError, StopIteration, struct.error) as error:
                skipped.append(f'{key} ({error})')
            continue
        film_family = next((f for f in (ANYWHERE_FILMS, FILMS) if f in walked[1:]), None)
        if film_family and key not in (FILMS, ANYWHERE_FILMS):
            try:
                films.append(follow(key, fields, origin[cls, key][1], film_family))
            except (KeyError, ValueError, StopIteration, struct.error) as error:
                skipped.append(f'{key} ({error})')
            continue
        if ONE_UPS in walked[1:] and key != ONE_UPS:
            try:
                one_ups.append(one_up(key, fields, origin[cls, key][1]))
            except (KeyError, ValueError, StopIteration, struct.error) as error:
                skipped.append(f'{key} ({error})')
            continue
        photo_family = next((f for f in (ANYWHERE_PHOTOS, PHOTOS) if f in walked[1:]), None)
        if photo_family and key not in (PHOTOS, ANYWHERE_PHOTOS):
            try:
                photos.append(follow(key, fields, origin[cls, key][1], photo_family))
            except (KeyError, ValueError, StopIteration, struct.error) as error:
                skipped.append(f'{key} ({error})')
            continue
        if HALL_OF_MEAT in walked[1:] and 'hall_of_meats_battles' not in walked:
            try:
                homs.append(follow(key, fields, origin[cls, key][1], HALL_OF_MEAT))
            except (KeyError, ValueError, StopIteration, struct.error) as error:
                skipped.append(f'{key} ({error})')
            continue
        if FREESKATE in walked[1:] and not key.startswith(FREESKATE):
            try:
                activities.append(follow(key, fields, origin[cls, key][1], FREESKATE))
            except (KeyError, ValueError, StopIteration, struct.error) as error:
                skipped.append(f'{key} ({error})')
            continue
        family = next((f for f in FAMILIES if f in walked[1:]), None)
        if family is None or key in FAMILIES:
            continue
        source, bank_binary = origin[cls, key]
        try:
            if TRIGGER_BOUNDARY not in fields:
                raise ValueError('no OTSTriggerBoundary')
            district, boundary_name, boundary_id = parse_trigger(
                bytes.fromhex(fields[TRIGGER_BOUNDARY]['data']), bank_binary)
            if key not in local:
                raise ValueError('no local data vault')
            _, archive, vlt_entry, bin_entry = local[key]
            data, binary = read_vault(archive, vlt_entry, bin_entry, 'local')
            own_row = next(r for r in data['collections'] if SCORING_BOUNDARY in r['fields'])
            own = own_row['fields']
            params = parameters(own_row, framework, local_params(data['collections']))
            own_params = merged_fields(own_row, framework, local_params(data['collections']))
            _, spot_name, spot_id = parse_trigger(bytes.fromhex(own[SCORING_BOUNDARY]['data']), binary)
            if START not in own:
                raise ValueError('no StartLocation')  # ots_ind_01: a leftover beside ots_indu_01..05
            start_name = cstring(binary, int(own[START]['data'], 16)).decode('utf-8')
            if key not in hulls:
                raise ValueError('no hull')
            hull_archive, entries = hulls[key]
            folder = work / 'hulls' / MISSIONS / key
            if not folder.is_dir():
                hull_archive.extract_entries(entries, work / 'hulls')
            target = spot_volume(rows_by_hash, fields.get(OWNED), bank_binary)
            if target is None:
                raise ValueError('no spot objective volume')
            boundary, scoring = volume_of(folder, boundary_id), volume_of(folder, spot_id)
            spot = volume_of(folder, target[2])
            if boundary is None or scoring is None or spot is None:
                raise ValueError('hull lacks a volume')
            starts = [r['matrix'] for _, _, arena in stream_arenas(folder) for r in location_records(arena)
                      if r['locator'] == start_name]
            if not starts:  # a few starts sit in the district's global locators instead of the hull
                starts = global_locators().get((district.casefold(), start_name), [])
            if len({json.dumps(m) for m in starts}) != 1:
                raise ValueError(f'start locator {start_name}: {len(starts)} records')
            location = location_field(fields)
            if not location:
                raise ValueError('no Location')
            location_name = cstring(bank_binary, int(location['data'], 16)).decode('utf-8')
            places = global_locators().get((district.casefold(), location_name), [])
            if not places:
                places = [r['matrix'] for _, _, arena in stream_arenas(folder) for r in location_records(arena)
                          if r['locator'] == location_name]
            if len({json.dumps(m) for m in places}) != 1:
                raise ValueError(f'location {location_name}: {len(places)} records')
            sign_up, discovery = radius(fields, SIGN_UP_RADIUS), radius(fields, DISCOVERY_RADIUS)
            if sign_up is None or discovery is None:
                raise ValueError('no activation radii')
            owned = group_points(rows_by_hash, fields.get(OWNED))
            killed = group_points(rows_by_hash, fields.get(KILLED))
            if owned is None or killed is None:
                raise ValueError('objectives group without PointRequirement')
            connector = manual_connector(fields, own_params, binary, lambda instance: volume_of(folder, instance))
        except (KeyError, ValueError, StopIteration) as error:
            skipped.append(f'{key} ({error})')
            continue
        title_id = (fields.get(TITLE) or {}).get('data') or None
        result.append(dict(
            id=key, family=family, source=source, map=label_of(district), district=district,
            title_id=title_id, title=text.get(title_id) if title_id else None,
            description_id=(fields.get(DESCRIPTION) or {}).get('data') or None,
            description_arg=int(((fields.get(DESCRIPTION_ARG) or {}).get('data') or '00')[:2], 16),
            objectives_enabled=((fields.get(OBJECTIVES_ENABLED) or {}).get('data') or '00')[:2] == '01',
            boundary=dict(name=boundary_name, id='%016x' % boundary_id, volume=boundary),
            scoring=dict(name=spot_name, id='%016x' % spot_id, volume=scoring),
            spot=dict(name=target[1], id='%016x' % target[2], volume=spot),
            start=dict(locator=start_name, matrix=starts[0]),
            location=dict(locator=location_name, matrix=places[0]),
            sign_up_radius=sign_up, discovery_radius=discovery,
            owned_points=owned, killed_points=killed,
            objectives=dict(owned=objective_programs(rows_by_hash, fields.get(OWNED), bank_binary, binary_of),
                            killed=objective_programs(rows_by_hash, fields.get(KILLED), bank_binary, binary_of)),
            challenge_type=int(fields[CHALLENGE_TYPE]['data'], 16) if CHALLENGE_TYPE in fields else None,
            **connector, **params))
    lots = own_the_lots(rows, rows_by_hash, origin, global_locators, text, skipped)
    items = map_items(rows, origin, global_locators, text)

    def announcer_of(key):
        """The challenge's announcer character (audio system +1036, b1095) and its own line: fields of its local data row
        (class 46A56ADDF284C381, key = the id's hash); 104 (nobody) and no line without one."""
        if key not in local:
            return dict(announcer=NO_ANNOUNCER)
        _, archive, vlt_entry, bin_entry = local[key]
        data, _ = read_vault(archive, vlt_entry, bin_entry, 'local')
        row = next((r for r in data['collections'] if r['class'] == PARAMS
                    and key_hash(r['key']) == hash64(key)), None)
        fields = (row or {}).get('fields', {})
        character, line = _u32(fields.get(ANNOUNCER_FIELD)), _u32(fields.get(ANNOUNCER_LINE_FIELD))
        return dict(announcer=NO_ANNOUNCER if character is None else character, **(dict(announcer_line=line) if line else {}))

    def living_world_of(key):
        """The challenge's living world operations from its local data row over its parents, the volumes from its hulls."""
        if key not in local:
            return {}
        _, archive, vlt_entry, bin_entry = local[key]
        data, _ = read_vault(archive, vlt_entry, bin_entry, 'local')
        row = next((r for r in data['collections'] if r['class'] == PARAMS and key_hash(r['key']) == key_hash(key)), None)
        if row is None:
            return {}

        def shape_of(instance):
            for hull in hull_lists.get(key) or [key]:
                if hull in hulls:
                    folder = work / 'hulls' / MISSIONS / hull
                    if not folder.is_dir():
                        hulls[hull][0].extract_entries(hulls[hull][1], work / 'hulls')
                    found = volume_of(folder, instance)
                    if found:
                        return found
            return None

        return living_world_operations(merged_fields(row, framework, local_params(data['collections'])), shape_of)

    for section in (result, tutorials, races, contests, follows, films, homs, photos, one_ups, activities):
        for row in section:
            row.update(announcer_of(row['id'].casefold()))
            row.update(living_world_of(row['id'].casefold()))
    for section in (result, tutorials, races, contests, follows, films, homs, photos, one_ups, activities):
        for row in section:
            row['objective_titles'] = objective_titles(row)
    no_graph, bad_graph = [], []
    for section in (result, tutorials, lots, races, contests, follows, films, homs, photos, one_ups, activities):
        for row in section:
            row['graph'] = state_graph(rows, row['id'], graph_names, bad_graph)
            if row['graph'] is None:
                no_graph.append(row['id'])
    if no_graph:
        report(f'Challenges without a state graph: {", ".join(no_graph)}')
    if bad_graph:
        report(f'Challenges whose StateGraph is not a known graph: {", ".join(bad_graph)}')
    output = Path(output)
    output.parent.mkdir(parents=True, exist_ok=True)
    # The challenge and contest courses (missions.big hulls with a mesh, research b1160) beside challenges.json.
    from .challenge_hulls import export as write_hulls
    drawn = write_hulls(hulls, Path(work), output.parent / 'hulls', report)
    hull_table = dict(files=sorted(drawn), by_challenge={k: [h for h in v if h in drawn] for k, v in sorted(hull_lists.items())
                                                         if any(h in drawn for h in v)})
    output.write_text(json.dumps({'format': FORMAT, 'version': VERSION, 'challenges': result, 'tutorials': tutorials,
                                  'hulls': hull_table,
                                  'own_the_lots': lots, 'races': races, 'contests': contests, 'follow_the_leaders': follows,
                                  'films': films, 'hall_of_meats': homs, 'photos': photos, 'one_ups': one_ups, 'freeskate_activities': activities, 'map_items': items,
                                  'photo_edits': photo_edits(rows)},
                                 indent=1), encoding='utf-8')
    report(f'Challenges: {len(result)} ({", ".join(FAMILIES)}) on {len({c["map"] for c in result})} maps, '
           f'{len(tutorials)} tutorials, {len(lots)} own the lots, {len(races)} races, {len(follows)} follow the leader, '
           f'{len(films)} films, {len(photos)} photos, {len(one_ups)} 1-Ups, {len(homs)} Hall of Meat'
           + (f'; left out: {", ".join(skipped)}' if skipped else ''))
    return result
