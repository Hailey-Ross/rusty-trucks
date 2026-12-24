use super::*;

const BASE: u32 = 0x8200_0000;

fn ha(address: u32) -> u32 {
    address.wrapping_add(0x8000) >> 16
}
fn addi(rd: u32, ra: u32, imm: u32) -> u32 {
    (14 << 26) | (rd << 21) | (ra << 16) | (imm & 0xffff)
}
fn lis(rd: u32, address: u32) -> u32 {
    (15 << 26) | (rd << 21) | ha(address)
}
fn lfs(fr: u32, ra: u32, address: u32) -> u32 {
    (48 << 26) | (fr << 21) | (ra << 16) | (address & 0xffff)
}
fn stfs(fr: u32, ra: u32) -> u32 {
    (52 << 26) | (fr << 21) | (ra << 16)
}
fn branch(at: u32, target: u32, link: bool) -> u32 {
    (18 << 26) | (target.wrapping_sub(at) & 0x03ff_fffc) | link as u32
}

/// A made-up image: library "Lib" with enum "eKind" {A 0, B 1, Half 0.5}, a C function row and a number constant.
struct Synthetic {
    bytes: Vec<u8>,
    code: u32,
}

const STRINGS: u32 = BASE + 0x100;
const FLOATS: u32 = BASE + 0x400;
const STUBS: u32 = BASE + 0x1000;
const THUNK: u32 = BASE + 0x1010;
const PUSHER: u32 = BASE + 0x1100;
const TABLE: u32 = BASE + 0x2000;
const PUSH_NAME: u32 = STUBS + 4;
const SET: u32 = STUBS + 8;

impl Synthetic {
    fn new() -> Self {
        let mut s = Synthetic { bytes: vec![0; 0x3000], code: PUSHER };
        for (i, text) in ["Lib", "eKind", "A", "B", "Half", "DoThing", "MAX"].iter().enumerate() {
            s.put_bytes(STRINGS + i as u32 * 16, text.as_bytes());
        }
        for (i, v) in [0.0f32, 1.0, 0.5].iter().enumerate() {
            s.put(FLOATS + i as u32 * 4, v.to_bits());
        }
        for k in 0..4 {
            s.put(STUBS + k * 4, BLR);
        }
        let thunk = [lis(10, TABLE), lis(9, STRINGS), addi(7, 10, TABLE), addi(4, 9, STRINGS)];
        for (k, w) in thunk.iter().enumerate() {
            s.put(THUNK + k as u32 * 4, *w);
        }
        s.put(THUNK + 16, branch(THUNK + 16, STUBS, false));
        s.put(TABLE, 3);
        s.put(TABLE + 4, STRINGS + 16);
        s.put(TABLE + 8, PUSHER);
        s.put(TABLE + 16, 2);
        s.put(TABLE + 20, STRINGS + 5 * 16);
        s.put(TABLE + 24, STUBS + 12);
        s.put(TABLE + 32, 1);
        s.put(TABLE + 36, STRINGS + 6 * 16);
        s.put(TABLE + 44, 7.0f32.to_bits());
        s.emit(MFLR_R12);
        s.call(STUBS + 12);
        s
    }
    fn put(&mut self, address: u32, word: u32) {
        let at = (address - BASE) as usize;
        self.bytes[at..at + 4].copy_from_slice(&word.to_be_bytes());
    }
    fn put_bytes(&mut self, address: u32, text: &[u8]) {
        let at = (address - BASE) as usize;
        self.bytes[at..at + text.len()].copy_from_slice(text);
    }
    fn emit(&mut self, word: u32) {
        self.put(self.code, word);
        self.code += 4;
    }
    fn call(&mut self, target: u32) {
        self.emit(branch(self.code, target, true));
    }
    /// One entry the way retail pushers set it: pushlstring(name, len), the lfs constant stored at the top, settable.
    fn entry(&mut self, string: u32, len: u32, float: u32, fr: u32) {
        self.emit(lis(11, string));
        self.emit(addi(4, 11, string));
        self.emit(addi(5, 0, len));
        self.call(PUSH_NAME);
        self.emit(lis(7, float));
        self.emit(lfs(fr, 7, float));
        self.emit(stfs(fr, 6));
        self.call(SET);
    }
    fn standard(mut self) -> Self {
        // A non-volatile register keeps its constant across calls (retail's eChallengeTypes alias).
        self.emit(lis(7, FLOATS + 4));
        self.emit(lfs(31, 7, FLOATS + 4));
        self.entry(STRINGS + 2 * 16, 1, FLOATS, 0);
        self.emit(lis(11, STRINGS + 3 * 16));
        self.emit(addi(4, 11, STRINGS + 3 * 16));
        self.emit(addi(5, 0, 1));
        self.call(PUSH_NAME);
        self.emit(stfs(31, 6));
        self.call(SET);
        self.entry(STRINGS + 4 * 16, 4, FLOATS + 8, 0);
        self.emit(BLR);
        self
    }
    fn extract(&self) -> Result<GraphEnums, String> {
        extract_image(BASE, &self.bytes)
    }
}

#[test]
fn reads_a_synthetic_library() {
    let enums = Synthetic::new().standard().extract().unwrap();
    let kind = &enums.libraries["Lib"]["eKind"];
    assert_eq!(kind.len(), 3);
    assert_eq!(kind["A"], Entry::Number(0.0));
    assert_eq!(kind["B"], Entry::Number(1.0));
    assert_eq!(kind["Half"], Entry::Number(0.5));
    assert_eq!(enums.constants["Lib"]["MAX"], 7.0);
    assert!(!enums.libraries["Lib"].contains_key("DoThing"));
}

#[test]
fn json_prints_whole_numbers_as_integers() {
    let json: Value = serde_json::from_str(&Synthetic::new().standard().extract().unwrap().to_json()).unwrap();
    assert_eq!(json["format"], FORMAT);
    assert_eq!(json["version"], 1);
    assert_eq!(json["libraries"]["Lib"]["eKind"]["B"].to_string(), "1");
    assert_eq!(json["libraries"]["Lib"]["eKind"]["Half"].to_string(), "0.5");
    assert_eq!(json["constants"]["Lib"]["MAX"].to_string(), "7");
}

#[test]
fn a_second_string_is_a_string_value() {
    let mut s = Synthetic::new();
    for (string, len) in [(STRINGS + 2 * 16, 1), (STRINGS + 5 * 16, 7)] {
        s.emit(lis(11, string));
        s.emit(addi(4, 11, string));
        s.emit(addi(5, 0, len));
        s.call(PUSH_NAME);
    }
    s.call(SET);
    s.emit(BLR);
    let enums = s.extract().unwrap();
    assert_eq!(enums.libraries["Lib"]["eKind"]["A"], Entry::Text("DoThing".into()));
    let json: Value = serde_json::from_str(&enums.to_json()).unwrap();
    assert_eq!(json["libraries"]["Lib"]["eKind"]["A"], "DoThing");
}

#[test]
fn a_branch_in_a_pusher_fails() {
    let mut s = Synthetic::new();
    s.entry(STRINGS + 2 * 16, 1, FLOATS, 0);
    s.emit(0x4182_0008);
    s.emit(BLR);
    let error = s.extract().unwrap_err();
    assert!(error.contains("Lib.eKind") && error.contains("unexpected branch"), "{error}");
}

#[test]
fn a_value_without_a_name_fails() {
    let mut s = Synthetic::new();
    s.emit(lis(7, FLOATS));
    s.emit(lfs(0, 7, FLOATS));
    s.emit(stfs(0, 6));
    s.emit(BLR);
    let error = s.extract().unwrap_err();
    assert!(error.contains("before any entry name"), "{error}");
}

#[test]
fn a_name_without_a_value_fails() {
    let mut s = Synthetic::new();
    s.entry(STRINGS + 2 * 16, 1, FLOATS, 0);
    s.emit(lis(11, STRINGS + 3 * 16));
    s.emit(addi(4, 11, STRINGS + 3 * 16));
    s.emit(addi(5, 0, 1));
    s.call(PUSH_NAME);
    s.emit(BLR);
    let error = s.extract().unwrap_err();
    assert!(error.contains("entry B has no value"), "{error}");
}

#[test]
fn nothing_found_fails() {
    assert!(extract_image(BASE, &[0; 0x400]).unwrap_err().contains("no Lua library row tables"));
}

/// Checks every table research b1116 resolved, from the player's executable: SKATE3_DEFAULT_XEX = a default.xex
/// and / or SKATE3_TU3_IMAGE = a raw unpacked TU3 image mapped at 0x82000000.
#[test]
#[ignore = "requires SKATE3_DEFAULT_XEX (a retail default.xex) or SKATE3_TU3_IMAGE (a raw image at 0x82000000)"]
fn real_executable_matches_b1116() {
    let mut sources = Vec::new();
    if let Ok(path) = std::env::var("SKATE3_DEFAULT_XEX") {
        let image = XexImage::parse(&std::fs::read(&path).unwrap()).unwrap();
        sources.push((path, extract(&image).unwrap()));
    }
    if let Ok(path) = std::env::var("SKATE3_TU3_IMAGE") {
        sources.push((path.clone(), extract_image(BASE, &std::fs::read(&path).unwrap()).unwrap()));
    }
    assert!(!sources.is_empty(), "set SKATE3_DEFAULT_XEX or SKATE3_TU3_IMAGE");
    for (path, enums) in sources {
        let mut differences = Vec::new();
        for (library, name, entries) in B1116 {
            let expected: BTreeMap<String, Entry> =
                entries.iter().map(|(k, v)| (k.to_string(), Entry::Number(*v as f32))).collect();
            match enums.libraries.get(*library).and_then(|l| l.get(*name)) {
                Some(found) if *found == expected => {}
                found => differences.push(format!("{library}.{name}: {found:?}")),
            }
        }
        assert!(differences.is_empty(), "{path}: {} of {} tables differ: {differences:#?}", differences.len(), B1116.len());
        // Retail answers these reads with nil (b1116 section 4).
        assert!(!enums.libraries["Contest"]["eContestType"].contains_key("Trick_List"));
        assert!(!enums.libraries["AI"]["eSkillLevel"].contains_key("Invalid"));
        assert!(!enums.libraries.contains_key("Service"));
        eprintln!(
            "GRAPH_ENUMS {path}: {} libraries, {} enums, {} constants",
            enums.libraries.len(),
            enums.libraries.values().map(|l| l.len()).sum::<usize>(),
            enums.constants.values().map(|l| l.len()).sum::<usize>()
        );
    }
}

/// Research b1116 section 3: the 33 tables the graphs read (names and small numbers only).
const B1116: &[(&str, &str, &[(&str, i32)])] = &[
    ("AI", "eSkillLevel", &[("Easy", 0), ("Medium", 1), ("Hard", 2), ("VeryHard", 3), ("Extreme", 4)]),
    ("Challenge", "EActivityCompletionType", &[("Abandoned", 0), ("Owned", 1), ("Killed", 2)]),
    ("Challenge", "eChallengeFlow", &[("Exit", 0), ("Restart", 1), ("Win", 2), ("Lose", 3), ("Kill", 4)]),
    ("Challenge", "eChallengeTypes", &[("Tutorial", 0), ("PointContest", 1), ("Demo", 2), ("Risk", 3), ("SKATE", 4), ("SKATE_Multi", 5), ("Photo", 6), ("Film", 7), ("Street", 8), ("OwnTheSpot", 9), ("Slalom", 10), ("Slide", 11), ("Lap", 12), ("Gate", 13), ("Favour", 14), ("Vert", 15), ("Crash", 16), ("Security", 17), ("Point2PointRace", 18), ("DeathRace", 19), ("SpotRace", 20), ("LastManStanding", 21), ("OnlineFreeSkate", 22), ("Follow", 23), ("TrainStation", 24), ("SkateShop", 25), ("MegaRamp", 26), ("StreetSkating", 27), ("Pro", 28), ("Teleporter", 29), ("Goto", 30), ("HallOfMeat", 31), ("1up", 32), ("HallOfMeatBattle", 33), ("Service", 34), ("CreateASpot", 35), ("CreateASpot_Setup", 36), ("AnywherePhoto", 37), ("SpotPhoto", 38), ("AnywhereFilm", 39), ("SpotFilm", 40), ("FriendFilm", 41), ("OnlineFreeSkateActivity", 42), ("Dummy", 43), ("Flow", 44), ("Property", 45), ("PickaProFilm", 46), ("PickaProPhoto", 47), ("TeamFilm", 48), ("TeamPhoto", 49), ("Landmark", 50), ("Domination", 51), ("OwnTheLot", 52), ("SpotBattle", 53), ("OneUp", 32)]),
    ("ChallengeMusic", "eSk8MissionMusicTrigger", &[("Countdown", 0), ("Start", 1), ("HalfWay", 2), ("ThreeQuarters", 3), ("StraightAway", 4), ("Abort", 5), ("AlmostOver", 6), ("Over", 7), ("Win", 8), ("Lose", 9), ("JumpShort", 10), ("ChallengeRunning", 11), ("StopChallengeMusic", 12)]),
    ("ChallengeSFX", "eSk8MissionSFX", &[("CameraShutter", 0), ("OwnSpot", 1), ("ContestLoad", 2), ("ContestStart", 3), ("ContestEnd", 4), ("ContestUnload", 5), ("ChallengeRunning", 6), ("TutorialNone", 7), ("TutorialSlowMotion", 8), ("TutorialFreeze", 9), ("TutorialPause", 10)]),
    ("ChallengeStatus", "eHighScoreTier", &[("Owned", 0), ("Killed", 1), ("PersonalBest", 2)]),
    ("Contest", "eContestType", &[("Sequence", 0), ("Sequence_Grab", 1), ("Sequence_Grind", 2), ("Sequence_Flip", 3), ("Sequence_Footplant", 4), ("Sequence_Handplant", 5), ("Sequence_Hippyjump", 6), ("Grind_Length", 7), ("Speed", 8), ("Air_Distance", 9), ("Air_Grab_Time", 10), ("Air_Height", 11), ("Air_Spin", 12), ("Air_Time", 13), ("Best_Line", 14), ("Air_Only", 15), ("Grind_Only", 16), ("Unknown", 17)]),
    ("Contest", "eRunType", &[("None", 0), ("SoloRun", 1), ("SoloRunCycle", 2), ("TimedRunSingle", 3), ("TimedRunMulti", 4)]),
    ("Discovery", "eDiscoveryStatus", &[("NotDiscovered", 0), ("Discovered", 1), ("SeenIntro", 2)]),
    ("Effects", "eChallengeEffect", &[("OOB", 0), ("FadeIn", 1), ("FadeOut", 2), ("FadeOutFadeIn", 3)]),
    ("FrontEnd", "eResultGroupType", &[("FinalResults", 0), ("RoundResults", 1)]),
    ("FrontEnd", "eResultsLBType", &[("PlaceNameInt", 0), ("BestTrickFloat", 1), ("BestTrickInt", 2), ("DeathRace", 3), ("BestTrickNonElimFloat", 4), ("BestTrickNonElimInt", 5), ("PlaceNameScoreTime", 6), ("PlaceNameString", 7), ("TeamChallengeResults", 8), ("TeamLeaderBoardsStart", 9), ("TeamChallengeInt", 10), ("TeamChallengeFloat", 11), ("PlaceNameIntChoice", 12), ("Name", 13), ("PlaceNameIntInt", 14), ("PlaceNameStringTime", 15), ("TeamChallengeTime", 16), ("PlaceNameStringScore", 17)]),
    ("FrontEnd", "eSk8BEEndMissionOptions", &[("Continue", 0), ("Retry", 1), ("Rematch", 2), ("ViewPhotos", 3), ("ViewReplay", 4), ("SaveReplay", 5), ("OnlineScores", 6), ("ViewDemoPhotos", 7), ("Quit", 8), ("HighlightReel", 9), ("Continue_Retry", 10), ("Retry_Quit", 11), ("Unknown", 12), ("Next", 13), ("Previous", 14), ("ShowGamerCard", 15), ("ExitPartyPlay", 16), ("AdjustSettings", 17), ("MoreActivities", 18), ("ChangeDifficulty", 19)]),
    ("HUD2", "eDPOFormat", &[("Ints", 0), ("Points", 1), ("Time", 2), ("Distance", 3), ("Players", 4)]),
    ("HUD2", "eDPOHighlight", &[("Losing", 0), ("Tied", 1), ("Winning", 2), ("Lost", 3), ("Red", 4), ("Blue", 5), ("RedWinning", 6), ("BlueWinning", 7)]),
    ("HUD2", "eDPOIcon", &[("Challenge", 0), ("KilledIt", 1), ("PersonalBest", 2), ("FriendsBest", 3), ("Accumulation", 4), ("Gap", 5), ("List", 6), ("Simultaneous", 7), ("Survival", 8), ("Tag", 9), ("CreateASpot", 10), ("MegaRamp", 11), ("SpotPhoto", 12), ("SpotFilm", 13)]),
    ("HUD2", "eHUDComponent", &[("TimerHUD", 0), ("TimerHUDDemo", 1), ("CentralHUD", 2), ("DistanceMeter", 3), ("CountdownHUD", 4), ("ObjectiveHUD", 5), ("MiniMap", 6), ("SignUpHUD", 7), ("TrickDisplayHUD", 8), ("OnlineEventHUD", 9), ("LeaderboardHUD", 10), ("OnlineVotingHUD", 11), ("OnlineOTSStatHUD", 12), ("HOMScoringHUD", 13), ("ABDHUD", 14), ("DPOHUD", 15), ("PhotoTreatmentHUD", 16), ("TutorialInstructionHUD", 17), ("PhonelistHUD", 18), ("ThrowDownMessageHUD", 19), ("OnlineChyronHUD", 20), ("TrickAnalyzerHUD", 21), ("FreeskateActivityOverlayHUD", 22), ("ManualMeterHUD", 23), ("OwnedItHUD", 24), ("KilledItHUD", 25)]),
    ("HUD2", "eLeaderboardHUDMenuType", &[("IntStringInt", 0), ("ThrowDown", 1), ("IntString", 2), ("RankNameScore", 3), ("RankNameTime", 4), ("RankNameRoundswon", 5), ("RankNameFloatscore", 6), ("Skate", 7), ("TeamChallenge", 8), ("RankNameDistance", 9), ("RankNameFloatDistance", 10), ("RankName", 11), ("TeamnumName", 12)]),
    ("HUD2", "eMessageAudioHook", &[("Default", 0), ("Fail", 1), ("Success", 2), ("Owned", 3)]),
    ("HUD2", "eMessageColour", &[("White", 0), ("Red", 1), ("Green", 2)]),
    ("HUD2", "eTeamMessageType", &[("Normal", 0), ("Assignment", 1), ("Winning", 2)]),
    ("Objectives", "EObjectiveGroupType", &[("Owned", 0), ("Killed", 1)]),
    ("Online", "eFinishReason", &[("NOT_FINISHED", 0), ("NORMAL_COMPLETION", 1), ("TIME_UP", 2), ("PLAYER_DISCONNECT", 3), ("KNOCKED_OUT", 4), ("INACTIVE", 5)]),
    ("Online", "eFreeskateAccumulationType", &[("Points", 0), ("Grind_Only", 1), ("Grind_Distance", 2), ("Air_Only", 3), ("Air_Time", 4), ("Air_Horizontal_Distance", 5), ("Air_Vertical_Distance", 6), ("HallOfMeat_Points", 7)]),
    ("Online", "eFreeskateSurvivalType", &[("Points", 0), ("Time", 1)]),
    ("Online", "eFreeskateType", &[("Accumulation", 0), ("Gap", 1), ("Tag", 2), ("Simultaneous_Trick", 3), ("Survival", 4), ("Trick_List", 5)]),
    ("Race", "eRaceMusicProgress", &[("HALFWAY", 0), ("THREEQUARTERS", 1), ("STRAIGHTAWAY", 2), ("BIGMOMENT", 3)]),
    ("Race", "eRaceType", &[("StandAlone", 0), ("TrickForTime", 1), ("FollowMe", 2), ("Getaway", 3), ("RandomLegs", 4), ("GrindRace", 5)]),
    ("SimulPlay", "eSimulPlayType", &[("QuantifiedCompletion", 0), ("HostTerminated", 1)]),
    ("Transition", "eChallengeTransitionType", &[("Normal", 0), ("ToNIS", 1), ("ToGameplay", 2), ("ToGameplayLoadScreen", 3), ("ToChallengeAssetLoad", 4), ("ToFESignup", 5)]),
    ("Trick", "eTrickType", &[("None", 0), ("Air", 1), ("Flip", 2), ("FingerFlip", 3), ("Grab", 4), ("Grind", 5), ("Handplant", 6), ("NoComply", 7), ("Manual", 8), ("Slide", 9), ("HippyJump", 10), ("Revert", 11), ("Boneless", 12), ("Footplant", 13)]),
    ("VisualIndicators", "eChallengeIndicators", &[("None", 0), ("Obstacle", 1), ("RaceNextGate", 2), ("RaceGates", 3), ("RaceFinish", 4), ("SpotNextGates", 5), ("SpotGates", 6), ("SpotFinish", 7), ("ChallengeBoundary", 8), ("FollowMeTarget", 9), ("Teleporter", 10), ("PinchPoint", 11)]),
];
