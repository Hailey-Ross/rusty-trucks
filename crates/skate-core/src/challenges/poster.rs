//! The sign-up poster (FE screen 0x1B page 0, template 23 SignUp_Poster; research b932, b935, b939): what it lists
//! and what A / B do on it. The lot list (page 1) is the same screen; a chained start (picked from the lot list) never
//! shows the single poster. Details: docs/hails-additions/42-challenges.md#change-the-sign-up-poster-challengesposterrs

/// Movie states (`challenge_signup`): the single poster, the lot list (b935) and the teammate pick (825ED410).
pub const STATE_SIGN_UP: i32 = 20;
pub const STATE_LOT_LIST: i32 = 10;
pub const STATE_PICK_TEAMMATES: i32 = 30;

/// The answer of GetCICMenuOptions when the team gate fails (82222090).
pub const NO_OPTION: &str = "#NO OPTION";

/// One CIC menu entry (825EE890 / 825EEA68 / 825EEB50); its index is fixed: 0 start, 1 teammates, 2 co-op.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PosterOption {
    Start,
    PickTeammates,
    SignUpCoop,
}

impl PosterOption {
    pub fn text_id(self) -> &'static str {
        match self {
            Self::Start => "ID_ONLINE_HUB_START_CHALLENGE",
            Self::PickTeammates => "ID_COMMON_PICK_TEAMMATES",
            Self::SignUpCoop => "ID_COMMON_SIGNUP_COOP",
        }
    }
}

/// A member of the player's team: a stable character key and the name shown (`#literal` or a text id).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mate {
    pub character: String,
    pub name: String,
}

/// A Teams row's sign-up data (doc 42 "Pick Teammates").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TeamPick {
    pub team_name: String,
    /// The joined career teammates in member order, the rows of the page (825C2F80).
    pub mates: Vec<Mate>,
    /// Who rides without a pick (8256D4F0); its length is the number of slots (825C3480).
    pub defaults: Vec<Mate>,
    /// Finished picks, as indices into `mates`; empty = the defaults.
    chosen: Vec<usize>,
    /// The running pick (S+0x60 / S+0x64) and the cursor (S+0x5C).
    picking: Vec<usize>,
    cursor: usize,
}

impl TeamPick {
    pub fn new(team_name: String, mates: Vec<Mate>, defaults: Vec<Mate>) -> Self {
        Self { team_name, mates, defaults, ..Self::default() }
    }

    pub fn slots(&self) -> usize {
        self.defaults.len()
    }

    /// Who rides beside the player (825C3128).
    pub fn selected(&self) -> Vec<Mate> {
        if self.chosen.is_empty() {
            return self.defaults.clone();
        }
        self.chosen.iter().filter_map(|&i| self.mates.get(i).cloned()).collect()
    }

    /// The finished picks' character keys; empty = the defaults ride.
    pub fn picks(&self) -> Vec<String> {
        self.chosen.iter().filter_map(|&i| self.mates.get(i)).map(|m| m.character.clone()).collect()
    }

    /// Slots filled on the open page (825BFF28).
    pub fn picked(&self) -> usize {
        self.picking.len()
    }

    /// List row `row` can be picked (825ED218): not the team name header (row 0) nor a member picked already.
    pub fn row_enabled(&self, row: usize) -> bool {
        row != 0 && !self.picking.iter().any(|p| p + 1 == row)
    }

    fn open(&mut self) {
        self.picking.clear();
        self.cursor = 0;
    }

    /// Takes the cursor's member; None when it cannot be picked, else whether the last slot is now filled.
    fn take(&mut self) -> Option<bool> {
        if self.cursor >= self.mates.len() || !self.row_enabled(self.cursor + 1) {
            return None;
        }
        self.picking.push(self.cursor);
        let full = self.picking.len() >= self.slots();
        if full {
            self.chosen = std::mem::take(&mut self.picking);
        }
        Some(full)
    }
}

/// A text id with its one format argument (the description's "%d", an objective's score).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Title {
    pub id: String,
    pub arg: Option<i64>,
}

/// The own the spot objective title (8264D130, type 9): beat the group's point requirement.
pub const BEAT_SCORE: &str = "ID_OBJECTIVE_BEAT_SCORE";

/// What the poster shows for one challenge; filled from the challenge export and the player's records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PosterView {
    pub challenge_id: String,
    pub title_id: Option<String>,
    /// The Description field with its Int8 argument (825C2018; research b947).
    pub description: Option<Title>,
    /// IsObjectivesEnabled (Bool 0x858D73CD6085C8EC, default false).
    pub objectives_enabled: bool,
    pub killable: bool,
    pub owned: bool,
    pub killed: bool,
    /// Board sales for owning / killing it and the co-op bonus.
    pub rewards: (i32, i32, i32),
    pub rewards_shown: bool,
    pub objectives_owned: Vec<Title>,
    pub objectives_killed: Vec<Title>,
    /// The team gate (825EE7A8); false lists no option and blocks the start.
    pub can_sign_up: bool,
    /// T: the Pick Teammates entry (825EE890): a career, a Teams row, not Goofy vs Regular.
    pub teammates: bool,
    /// A Teams row's riders; None on any other row.
    pub team: Option<TeamPick>,
    /// C: the challenge can be played co-op.
    pub coop: bool,
}

/// What a key press asks the caller to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Close the poster and start the challenge (825EE188 -> 82D52B60).
    Start(String),
    /// Close the poster and cancel the pending sign-up (82D52C98).
    Cancel,
    /// Nothing for the caller: the key goes on to the movie (825EC0E8), after a pick or an undo on the teammate page too.
    Ignored,
    /// The screen stays and switches page: post this movie state (825ED410: 20 for an activity's poster, 10 back to
    /// the lot list).
    State(i32),
}

/// The screen's page (S+0x50): the single poster, the lot list, a lot activity's poster, the teammate pick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Single,
    LotList,
    LotActivity,
    PickTeammates,
}

/// One lot list row (GetOTLActivitiesChunk 825C19A8): its text, its status (2 a type header, 1 the activity has a
/// result, else 0) and, for an activity, its id and its own poster.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LotRow {
    pub text_id: String,
    pub status: u8,
    pub activity: Option<(String, PosterView)>,
}

/// The lot list behind the screen (825EE270 / 825EED48): the lot's own view, the rows and the cursor (S+0x4C).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LotList {
    pub view: PosterView,
    pub rows: Vec<LotRow>,
    pub index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Poster {
    pub view: PosterView,
    index: usize,
    /// Set by the first accepted A or B (S+0x48): later keys are ignored until it closes.
    locked: bool,
    pub page: Page,
    pub lot: Option<LotList>,
}

impl Poster {
    pub fn new(view: PosterView) -> Self {
        Self { view, index: 0, locked: false, page: Page::Single, lot: None }
    }

    /// A running lot's screen: the list first (825ED160 posts 10 for a lot row).
    pub fn lot(lot: LotList) -> Self {
        Self { view: lot.view.clone(), index: 0, locked: false, page: Page::LotList, lot: Some(lot) }
    }

    /// The state the screen opens in (825ED160): the lot list for a lot, else the single poster.
    pub fn first_state(&self) -> i32 {
        if self.lot.is_some() { STATE_LOT_LIST } else { STATE_SIGN_UP }
    }

    /// GetOTLActivitiesChunk: the row texts and statuses.
    pub fn lot_chunk(&self) -> (Vec<String>, Vec<u8>) {
        self.lot.as_ref().map_or_else(Default::default, |l| (l.rows.iter().map(|r| r.text_id.clone()).collect(), l.rows.iter().map(|r| r.status).collect()))
    }

    /// SetSortedOTLActivityIndex (825C1928).
    pub fn set_lot_index(&mut self, i: usize) {
        if let Some(l) = self.lot.as_mut() {
            l.index = i;
        }
    }

    /// The CIC menu entries (825C1E88): start first, then teammates or co-op, co-op third when both.
    pub fn options(&self) -> Vec<PosterOption> {
        if !self.view.can_sign_up {
            return Vec::new();
        }
        let mut out = vec![PosterOption::Start];
        if self.view.teammates {
            out.push(PosterOption::PickTeammates);
        }
        if self.view.coop {
            out.push(PosterOption::SignUpCoop);
        }
        out
    }

    /// GetCICMenuOptions' text ids; `#NO OPTION` alone when nothing is offered.
    pub fn option_texts(&self) -> Vec<String> {
        let options = self.options();
        if options.is_empty() {
            return vec![NO_OPTION.into()];
        }
        options.into_iter().map(|o| o.text_id().into()).collect()
    }

    /// SetCICMenuOptionIndex (825C1E30): entry 1 without teammates is the co-op entry, so it stores 2.
    pub fn set_index(&mut self, i: usize) {
        self.index = if i == 1 && !self.view.teammates { 2 } else { i };
    }

    pub fn index(&self) -> usize {
        self.index
    }

    /// The picker's highlighted list row on the teammate page (row 0 is the team name).
    pub fn set_teammate_row(&mut self, row: usize) {
        if let (Page::PickTeammates, Some(i), Some(t)) = (self.page, row.checked_sub(1), self.view.team.as_mut()) {
            t.cursor = i;
        }
    }

    /// The poster under the teammate page: an activity's when the screen lists a lot (825ED410's type 42 check).
    fn leave_teammates(&mut self) -> Outcome {
        self.page = if self.lot.is_some() { Page::LotActivity } else { Page::Single };
        Outcome::State(STATE_SIGN_UP)
    }

    /// 825ED410: 2 = A, 3 = B. On the lot list A opens the row's own poster (page 2, state 20); B there goes back to
    /// the list (page 1, state 10); B on the list closes the screen and ends the lot (82D52C98). A on Pick Teammates
    /// opens page 3 (state 30): A there fills the next slot and the last one returns to the poster, B empties one slot
    /// or, with none filled, returns and keeps the riders as they were.
    pub fn press(&mut self, key: u8) -> Outcome {
        if self.locked {
            return Outcome::Ignored;
        }
        match (key, self.page) {
            (2, Page::LotList) => {
                let Some((_, view)) = self.lot.as_ref().and_then(|l| l.rows.get(l.index)).and_then(|r| r.activity.clone()) else {
                    return Outcome::Ignored;
                };
                self.view = view;
                self.index = 0;
                self.page = Page::LotActivity;
                Outcome::State(STATE_SIGN_UP)
            }
            (3, Page::LotActivity) => {
                if let Some(l) = self.lot.as_ref() {
                    self.view = l.view.clone();
                }
                self.index = 0;
                self.page = Page::LotList;
                Outcome::State(STATE_LOT_LIST)
            }
            (2, Page::PickTeammates) => match self.view.team.as_mut().and_then(TeamPick::take) {
                Some(true) => self.leave_teammates(),
                _ => Outcome::Ignored,
            },
            (3, Page::PickTeammates) => match self.view.team.as_mut().and_then(|t| t.picking.pop()) {
                Some(_) => Outcome::Ignored,
                None => self.leave_teammates(),
            },
            (2, _) if self.index == 1 && self.view.teammates && self.view.can_sign_up => {
                let Some(team) = self.view.team.as_mut().filter(|t| t.slots() > 0) else { return Outcome::Ignored };
                team.open();
                self.page = Page::PickTeammates;
                Outcome::State(STATE_PICK_TEAMMATES)
            }
            (2, _) if self.index == 0 && self.view.can_sign_up => {
                self.locked = true;
                Outcome::Start(self.view.challenge_id.clone())
            }
            (3, _) => {
                self.locked = true;
                Outcome::Cancel
            }
            _ => Outcome::Ignored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poster(teammates: bool, coop: bool) -> Poster {
        Poster::new(PosterView { challenge_id: "photo_dwtn_01".into(), can_sign_up: true, teammates, coop, ..PosterView::default() })
    }

    #[test]
    fn options_follow_the_team_and_coop_flags() {
        assert_eq!(poster(false, false).option_texts(), ["ID_ONLINE_HUB_START_CHALLENGE"]);
        assert_eq!(poster(true, true).options(), [PosterOption::Start, PosterOption::PickTeammates, PosterOption::SignUpCoop]);
        assert_eq!(poster(false, true).options(), [PosterOption::Start, PosterOption::SignUpCoop]);
        let mut closed = poster(true, true);
        closed.view.can_sign_up = false;
        assert_eq!(closed.option_texts(), [NO_OPTION]);
        assert_eq!(closed.press(2), Outcome::Ignored, "the team gate blocks the start");
    }

    #[test]
    fn entry_one_without_teammates_is_coop() {
        let mut p = poster(false, true);
        p.set_index(1);
        assert_eq!(p.index(), 2);
        assert_eq!(p.press(2), Outcome::Ignored, "co-op is not offered locally");
        let mut p = poster(true, true);
        p.set_index(1);
        assert_eq!(p.index(), 1);
    }

    #[test]
    fn a_starts_b_cancels_and_the_first_press_locks() {
        let mut p = poster(false, false);
        assert_eq!(p.press(5), Outcome::Ignored);
        assert_eq!(p.press(2), Outcome::Start("photo_dwtn_01".into()));
        assert_eq!(p.press(3), Outcome::Ignored, "locked after the accept");
        let mut p = poster(false, false);
        assert_eq!(p.press(3), Outcome::Cancel);
        assert_eq!(p.press(2), Outcome::Ignored);
    }

    fn team(slots: usize) -> Poster {
        let mate = |n: usize| Mate { character: format!("teammate_0{n}"), name: format!("#Mate{n}") };
        let mut p = poster(true, false);
        p.view.team = Some(TeamPick::new("Team".into(), (1..5).map(mate).collect(), (1..=slots).map(mate).collect()));
        p.set_index(1);
        p
    }

    fn picks(p: &Poster) -> Vec<String> {
        p.view.team.as_ref().unwrap().picks()
    }

    #[test]
    fn the_teammate_page_fills_each_slot_and_returns_to_the_poster() {
        let mut p = team(2);
        assert_eq!(p.press(2), Outcome::State(STATE_PICK_TEAMMATES));
        p.set_teammate_row(4);
        assert_eq!(p.press(2), Outcome::Ignored, "the movie gets the key and fills its slot");
        assert_eq!(p.view.team.as_ref().unwrap().picked(), 1);
        assert!(picks(&p).is_empty(), "nothing is written before the last slot");
        assert_eq!((0..5).map(|r| p.view.team.as_ref().unwrap().row_enabled(r)).collect::<Vec<_>>(), [false, true, true, true, false]);
        assert_eq!(p.press(2), Outcome::Ignored);
        assert_eq!(p.view.team.as_ref().unwrap().picked(), 1, "the same member twice is refused");
        p.set_teammate_row(3);
        assert_eq!(p.press(2), Outcome::State(STATE_SIGN_UP));
        assert_eq!(picks(&p), ["teammate_04", "teammate_03"], "in pick order");
        p.set_index(0);
        assert_eq!(p.press(2), Outcome::Start("photo_dwtn_01".into()));
    }

    #[test]
    fn b_on_the_teammate_page_empties_a_slot_then_leaves_with_the_riders_kept() {
        let mut p = team(2);
        p.press(2);
        assert_eq!(p.press(2), Outcome::Ignored, "the first member is under the cursor");
        assert_eq!(p.press(3), Outcome::Ignored);
        assert_eq!(p.view.team.as_ref().unwrap().picked(), 0);
        assert_eq!(p.press(3), Outcome::State(STATE_SIGN_UP));
        assert!(picks(&p).is_empty());
        assert_eq!(p.view.team.as_ref().unwrap().selected().len(), 2, "the defaults ride");
        assert_eq!(p.press(3), Outcome::Cancel, "B on the poster closes it");
        let mut one = team(1);
        one.press(2);
        one.set_teammate_row(2);
        assert_eq!(one.press(2), Outcome::State(STATE_SIGN_UP));
        one.press(2);
        assert_eq!(one.press(3), Outcome::State(STATE_SIGN_UP));
        assert_eq!(picks(&one), ["teammate_02"], "leaving a second visit keeps the earlier pick");
    }

    #[test]
    fn without_the_entry_the_teammate_page_stays_closed() {
        let mut p = team(2);
        p.view.teammates = false;
        assert_eq!(p.press(2), Outcome::Ignored);
        assert_eq!(p.page, Page::Single);
    }

    fn lot() -> Poster {
        let view = |id: &str| PosterView { challenge_id: id.into(), can_sign_up: true, ..PosterView::default() };
        Poster::lot(LotList {
            view: PosterView { challenge_id: "otl_dwtn_01".into(), can_sign_up: true, ..PosterView::default() },
            rows: vec![
                LotRow { text_id: "ID_CHALLENGE_TYPE_ACCUMULATION".into(), status: 2, activity: None },
                LotRow { text_id: "ID_A".into(), status: 1, activity: Some(("otl_a".into(), view("otl_a"))) },
                LotRow { text_id: "ID_B".into(), status: 0, activity: Some(("otl_b".into(), view("otl_b"))) },
            ],
            index: 0,
        })
    }

    /// 825ED160 / 825C19A8 / 825ED410 (re-read 2026-12-16): the list opens in state 10; A opens the row's poster
    /// (state 20), B goes back (state 10), A on Start starts the activity; B on the list ends the lot.
    #[test]
    fn the_lot_list_pages_follow_the_retail_answers() {
        let mut p = lot();
        assert_eq!(p.first_state(), STATE_LOT_LIST);
        assert_eq!(p.lot_chunk(), (vec!["ID_CHALLENGE_TYPE_ACCUMULATION".into(), "ID_A".into(), "ID_B".into()], vec![2, 1, 0]));
        assert_eq!(p.press(2), Outcome::Ignored, "a header row has no poster");
        p.set_lot_index(2);
        assert_eq!(p.press(2), Outcome::State(STATE_SIGN_UP));
        assert_eq!((p.page, p.view.challenge_id.as_str()), (Page::LotActivity, "otl_b"));
        assert_eq!(p.press(3), Outcome::State(STATE_LOT_LIST));
        assert_eq!((p.page, p.view.challenge_id.as_str()), (Page::LotList, "otl_dwtn_01"));
        p.set_lot_index(1);
        assert_eq!(p.press(2), Outcome::State(STATE_SIGN_UP));
        assert_eq!(p.press(2), Outcome::Start("otl_a".into()));
        assert_eq!(p.press(3), Outcome::Ignored, "locked after the start");
        let mut quit = lot();
        assert_eq!(quit.press(3), Outcome::Cancel);
        assert_eq!(poster(false, false).first_state(), STATE_SIGN_UP);
    }
}
