//! The filmer (cameraman) channel (`cameramanspeech.big`, rules bank 4): the script lines of the challenge
//! modes. Read from the TU3 recompilation (reference only; addresses are facts; research b1131):
//!
//! - **Speech_Play** (`824A4EE8`): character 40 and a script id below 5000 go to `824ACBC0`; ids from 5000
//!   are the NIS lines ([`route`]).
//! - **`824ACBC0`**: the script id is looked up in the table at 0x8224F400 (setup exports it as
//!   `menu-tables.json` `filmer_lines`; a mod may add rows): a hit posts the row's event with a request block
//!   (kind word 3, 702 word 0 = 4, 705 word 1 = the caller's param, [`script_block`]); a miss posts nothing.
//! - **`824ACD00`** (the poster): posts only while the challenge mode (`sys+892`) is 55 or the challenge
//!   character (`sys+1036`) is 40, 30 or 31 ([`Gate::open`]); the speaker is the character (104 -> 40); the
//!   line takes a stream on speech channel 1 (`824A6258(sys, 1)`).
//! - **`824AD0D0`**: the words an event's library request carries ([`request_words`]).
use std::collections::BTreeMap;

use super::Draw;
use super::speech_manager::{EventTuning, GateInputs, Line, Refusal, SpeechManager};
use super::speech_rules::{EventTable, Library};

/// The speech character of the filmer (eSk8Characters `CameraMan`).
pub const CHARACTER: u32 = 40;
/// Script ids from here are NIS lines (`824A4F30` `cmpwi r25,5000`).
pub const NIS_FIRST: u32 = 5000;
/// The rules bank of the cameraman events (`id >> 13`).
pub const BANK: u32 = 4;
/// The speech channel its lines stream on (`824ACD00`: `824A6258(sys, 1)`).
pub const CHANNEL: u8 = 1;
/// System `+1036` without a challenge.
pub const NO_CHARACTER: u32 = 104;
/// Request block words (`824ACBC0` fills +112..+132).
pub const BLOCK: usize = 6;
pub type Block = [u32; BLOCK];

/// `702_40_retry` and `705_40_win`: the events whose script block carries an extra word.
pub const RETRY: u16 = 32771;
pub const WIN: u16 = 32775;

/// Script id -> cameraman event (0x8224F400, plus mod rows).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptTable(pub BTreeMap<u32, u16>);

impl ScriptTable {
    /// From [script id, event] rows (the setup export's `filmer_lines`); later rows win.
    pub fn from_rows(rows: &[[u32; 2]]) -> Self {
        Self(rows.iter().filter_map(|[id, e]| u16::try_from(*e).ok().map(|e| (*id, e))).collect())
    }
    /// A mod's rows on top (a row with event 0 removes the id).
    pub fn overlay(&mut self, rows: &[(u32, u16)]) {
        for (id, event) in rows {
            if *event == 0 {
                self.0.remove(id);
            } else {
                self.0.insert(*id, *event);
            }
        }
    }
    pub fn event(&self, id: u32) -> Option<u16> {
        self.0.get(&id).copied()
    }
}

/// Where a Speech_Play request goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The cameraman bank with this event.
    Cameraman(u16),
    /// The NIS sample list (ids from 5000).
    Nis,
    /// Nothing is posted (a table miss, or another character's script line: not this router).
    None,
}

/// `824A4EE8` / `824ACBC0`: the route of (character, script id).
pub fn route(table: &ScriptTable, character: u32, id: u32) -> Route {
    if id >= NIS_FIRST {
        return Route::Nis;
    }
    if character != CHARACTER {
        return Route::None;
    }
    table.event(id).map_or(Route::None, Route::Cameraman)
}

/// The game state `824ACD00` reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gate {
    /// `sys+892`, the challenge mode.
    pub mode: Option<u32>,
    /// `sys+1036`, the challenge character (None = 104).
    pub character: Option<u32>,
    /// `sys+943`.
    pub flag_943: bool,
    /// `global(-580)+104` or `sys+997`: either set blocks every post.
    pub blocked: bool,
}

impl Gate {
    pub fn open(&self) -> bool {
        !self.blocked && (self.mode == Some(55) || matches!(self.character, Some(40 | 30 | 31)))
    }
    /// The block's kind word (3): 1, or 2 with `sys+943` or character 30, 4 with character 31.
    pub fn kind(&self) -> u32 {
        match self.character {
            Some(30) => 2,
            Some(31) => 4,
            _ if self.flag_943 => 2,
            _ => 1,
        }
    }
    /// The speaker the manager keeps timers for (`824ACD00` r25: the character; 104 -> 40, or 30 with `+943`).
    pub fn speaker(&self) -> u32 {
        match self.character {
            Some(c) if c != NO_CHARACTER => c,
            _ if self.flag_943 => 30,
            _ => CHARACTER,
        }
    }
}

/// `824ACBC0`'s request block for a script line of `event` (`param` = Speech_Play's r5).
pub fn script_block(event: u16, param: u32, gate: &Gate) -> Block {
    let mut w = [0u32; BLOCK];
    w[3] = gate.kind();
    match event {
        RETRY => w[0] = 4,
        WIN => w[1] = param,
        _ => {}
    }
    w
}

/// `824AD0D0`: the words an event's library request carries, in order (word 1 first).
pub fn request_words(event: u16, w: &Block) -> Vec<u32> {
    match event {
        32777 => vec![w[3], w[2]],
        WIN => vec![w[3], w[1]],
        RETRY => vec![w[3], w[0]],
        32791 => vec![w[3], w[4]],
        33068 => vec![w[2], w[3]],
        33069 => vec![w[5], w[3]],
        _ => vec![w[3]],
    }
}

/// `824ACD00` end to end: the gate, the vault tuning gate for the speaker (`824A8C78` / `824A75F0`), the
/// library request with [`request_words`]. `manager` holds the bank 4 tuning.
#[allow(clippy::too_many_arguments)]
pub fn request(
    manager: &mut SpeechManager,
    library: &mut Library,
    table: &EventTable,
    event: u16,
    block: &Block,
    gate: &Gate,
    inputs: &GateInputs,
    rng: &mut dyn Draw,
) -> Result<Line, Refusal> {
    if !gate.open() {
        return Err(Refusal::Challenge);
    }
    let speaker = gate.speaker();
    let default = EventTuning::default();
    let tuning = manager.tuning.get(&event).unwrap_or(&default).clone();
    manager.gate(speaker, event, &tuning, inputs, rng)?;
    let picks = library.start(table, event, &request_words(event, block)).map_err(Refusal::Library)?;
    manager.started(speaker, event, inputs.now);
    Ok(Line { event, picks })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> ScriptTable {
        ScriptTable::from_rows(&[[701, 32769], [702, 32771], [705, 32775], [801, 33034]])
    }

    #[test]
    fn script_lines_route_by_character_and_id() {
        let t = table();
        assert_eq!(route(&t, 40, 801), Route::Cameraman(33034));
        assert_eq!(route(&t, 40, 720), Route::None, "a table miss posts nothing");
        assert_eq!(route(&t, 36, 801), Route::None, "another character is not the filmer");
        assert_eq!(route(&t, 40, 8810), Route::Nis);
        assert_eq!(route(&t, 99, 9105), Route::Nis);
    }

    #[test]
    fn mod_rows_add_replace_and_remove() {
        let mut t = table();
        t.overlay(&[(720, 32909), (801, 33055), (701, 0)]);
        assert_eq!((t.event(720), t.event(801), t.event(701)), (Some(32909), Some(33055), None));
    }

    #[test]
    fn the_gate_opens_only_in_filmer_challenges() {
        assert!(!Gate::default().open(), "free skate stays silent");
        assert!(!Gate { character: Some(36), ..Default::default() }.open());
        for c in [40, 30, 31] {
            assert!(Gate { character: Some(c), ..Default::default() }.open());
        }
        assert!(Gate { mode: Some(55), ..Default::default() }.open());
        assert!(!Gate { mode: Some(55), blocked: true, ..Default::default() }.open());
    }

    #[test]
    fn blocks_and_words_follow_the_poster() {
        let g = Gate { character: Some(40), ..Default::default() };
        assert_eq!((g.kind(), g.speaker()), (1, 40));
        assert_eq!(Gate { character: Some(31), ..Default::default() }.kind(), 4);
        assert_eq!(Gate { character: Some(30), ..Default::default() }.kind(), 2);
        assert_eq!(Gate { mode: Some(55), flag_943: true, ..Default::default() }.speaker(), 30);
        assert_eq!(request_words(RETRY, &script_block(RETRY, 0, &g)), vec![1, 4]);
        assert_eq!(request_words(WIN, &script_block(WIN, 2, &g)), vec![1, 2]);
        assert_eq!(request_words(33034, &script_block(33034, 9, &g)), vec![1]);
    }
}
