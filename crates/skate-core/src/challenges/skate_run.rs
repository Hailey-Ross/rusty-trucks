//! A game of S.K.A.T.E. as the first Skate plays it: one rider sets a trick, the others copy it, a missed copy costs a
//! letter. The setter keeps setting until a set fails. Rules and sources:
//! docs/hails-additions/65-other-skate-games.md#games-of-skate
use super::timers::{TimerId, Timers};
use super::Completion;

/// What the rules compare: the trick (its scorable id) and how many half turns the air had, either way round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trick {
    pub id: usize,
    pub half_turns: i32,
}

impl Trick {
    fn same(self, set: Trick) -> bool {
        self.id == set.id && self.half_turns.abs() == set.half_turns.abs()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Riders with the player (rider 0).
    pub riders: usize,
    pub letters: u32,
    /// Seconds for one attempt.
    pub attempt: f32,
    /// Seconds outside the area before the player is put back.
    pub out_of_bounds: f32,
    /// Spots a trick of the player has to touch, all of them.
    pub spots: usize,
    /// How many tricks back a set may not repeat.
    pub remembered: usize,
    /// Before a turn, after a landed or missed trick, after a bail or a late attempt, and with a new letter.
    pub ready: f32,
    pub judged: f32,
    pub judged_set: f32,
    pub failed: f32,
    pub letter: f32,
}

impl Params {
    pub fn new(riders: usize) -> Self {
        Self { riders: riders.max(2), letters: 5, attempt: 10.0, out_of_bounds: 5.0, spots: 0, remembered: 3, ready: 1.0, judged: 1.0, judged_set: 2.5, failed: 1.0, letter: 2.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// A rider stands at the start of the spot; the clock starts soon.
    Ready,
    Attempt,
    /// The attempt is decided; its message shows.
    Judged,
    /// The setter's or the follower's result shows.
    Shown,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    SetTrick,
    CopyTrick,
    TrickSet,
    TrickNotSet,
    /// One of the last tricks set.
    Repeated,
    Copied,
    /// Another trick than the one set.
    Wrong,
    /// The right trick, but not on every spot.
    NotCopied,
    Bailed,
    OutOfTime,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A line of `rider` ended on the wheels; `trick` is its first one when that was a flip or an air.
    Landed { rider: usize, trick: Option<Trick>, regular: bool },
    Wipeout { rider: usize },
    /// The player touched spot `n`.
    Spot(usize),
    Boundary { inside: bool },
    Restart,
    Abandon,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// `rider` to the start of the spot (in the setter's stance when they copy), everyone else to where they wait.
    Place { rider: usize, regular: Option<bool> },
    /// An opponent rides off: to set a trick nobody has set, or to copy `copy`.
    Ride { rider: usize, copy: Option<Trick>, used: Vec<Trick> },
    Stop { rider: usize },
    Clock(Option<f32>),
    Say { rider: usize, message: Message },
    /// The trick to copy, or none.
    Show(Option<Trick>),
    Letters(Vec<u32>),
    /// The player is outside the area: seconds until they are put back; None when back inside.
    Outside(Option<f32>),
    PutBack,
    Won(bool),
    Complete(Completion),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wait {
    Step(TimerId),
    Attempt(TimerId),
    Outside(TimerId),
}

#[derive(Clone, Debug)]
pub struct SkateRun {
    params: Params,
    state: State,
    timers: Timers,
    step: Option<TimerId>,
    clock: Option<TimerId>,
    outside: Option<TimerId>,
    letters: Vec<u32>,
    /// The setter, then the followers in turn.
    order: Vec<usize>,
    /// 0 while the trick is set, then the follower's place in `order`.
    turn: usize,
    set: Option<(Trick, bool)>,
    /// The last tricks set, the newest at the end.
    used: Vec<Trick>,
    touched: Vec<bool>,
    success: bool,
    won: bool,
}

impl SkateRun {
    pub fn new(params: Params) -> Self {
        let n = params.riders;
        // The opponents go first, the player copies.
        let order = std::iter::once(1).chain(std::iter::once(0)).chain(2..n).collect();
        Self { touched: vec![false; params.spots], params, state: State::Ready, timers: Timers::default(), step: None, clock: None, outside: None,
            letters: vec![0; n], order, turn: 0, set: None, used: Vec::new(), success: false, won: false }
    }

    pub fn state(&self) -> State {
        self.state
    }
    pub fn rider(&self) -> usize {
        self.order.get(self.turn).copied().unwrap_or(0)
    }
    pub fn setting(&self) -> bool {
        self.turn == 0
    }
    pub fn letters(&self) -> &[u32] {
        &self.letters
    }
    pub fn trick(&self) -> Option<Trick> {
        self.set.map(|s| s.0)
    }
    /// The tricks that may not be set now.
    pub fn already_done(&self) -> &[Trick] {
        &self.used
    }
    pub fn clock_ticks(&self) -> Option<i32> {
        self.clock.and_then(|id| self.timers.remaining(id))
    }
    pub fn outside_ticks(&self) -> Option<i32> {
        self.outside.and_then(|id| self.timers.remaining(id))
    }
    pub fn finished(&self) -> bool {
        self.state == State::Over
    }

    pub fn start(&mut self) -> Vec<Command> {
        let mut out = vec![Command::Letters(self.letters.clone())];
        self.ready(&mut out);
        out
    }

    pub fn handle(&mut self, event: Event) -> Vec<Command> {
        let mut out = Vec::new();
        match event {
            _ if self.finished() => {}
            Event::Abandon => self.complete(Completion::Abandoned, &mut out),
            Event::Restart => {
                let rider = self.rider();
                *self = Self::new(self.params.clone());
                out.extend([Command::Stop { rider }, Command::Clock(None), Command::Outside(None), Command::Show(None)]);
                out.extend(self.start());
            }
            Event::Spot(n) => {
                if let Some(t) = self.touched.get_mut(n) {
                    *t = true;
                }
            }
            Event::Boundary { inside } => self.boundary(inside, &mut out),
            Event::Landed { rider, trick: Some(trick), regular } if self.trying(rider) => self.landed(rider, trick, regular, &mut out),
            Event::Wipeout { rider } if self.trying(rider) => self.judge(Message::Bailed, false, self.params.failed, &mut out),
            Event::Landed { .. } | Event::Wipeout { .. } => {}
        }
        out
    }

    /// One 60 Hz tick.
    pub fn tick(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        for id in self.timers.tick() {
            match self.waited(id) {
                Some(Wait::Step(_)) => {
                    self.step = None;
                    self.next(&mut out);
                }
                Some(Wait::Attempt(_)) => {
                    self.clock = None;
                    self.judge(Message::OutOfTime, false, self.params.failed, &mut out);
                }
                Some(Wait::Outside(_)) => {
                    self.outside = None;
                    out.extend([Command::Outside(None), Command::PutBack]);
                }
                None => {}
            }
        }
        out
    }

    fn waited(&self, id: TimerId) -> Option<Wait> {
        [self.step.map(Wait::Step), self.clock.map(Wait::Attempt), self.outside.map(Wait::Outside)].into_iter().flatten()
            .find(|w| matches!(w, Wait::Step(i) | Wait::Attempt(i) | Wait::Outside(i) if *i == id))
    }

    fn trying(&self, rider: usize) -> bool {
        self.state == State::Attempt && rider == self.rider()
    }

    fn wait(&mut self, seconds: f32) {
        self.step = Some(self.timers.add_countdown(seconds));
    }

    fn ready(&mut self, out: &mut Vec<Command>) {
        self.state = State::Ready;
        let rider = self.rider();
        if rider == 0 {
            self.touched.fill(false);
        }
        out.push(Command::Place { rider, regular: if self.setting() { None } else { self.set.map(|s| s.1) } });
        self.wait(self.params.ready);
    }

    fn next(&mut self, out: &mut Vec<Command>) {
        match self.state {
            State::Ready => {
                self.state = State::Attempt;
                let rider = self.rider();
                let copy = if self.setting() { None } else { self.trick() };
                out.push(Command::Say { rider, message: if copy.is_some() { Message::CopyTrick } else { Message::SetTrick } });
                if rider != 0 {
                    out.push(Command::Ride { rider, copy, used: self.used.clone() });
                }
                self.clock = Some(self.timers.add_countdown(self.params.attempt));
                out.push(Command::Clock(Some(self.params.attempt)));
            }
            State::Judged => {
                self.state = State::Shown;
                if !self.setting() && !self.success {
                    let rider = self.rider();
                    self.letters[rider] += 1;
                    out.push(Command::Letters(self.letters.clone()));
                    self.wait(self.params.letter);
                } else {
                    self.wait(self.params.ready);
                }
            }
            State::Shown => self.pass_on(out),
            State::Attempt | State::Over => {}
        }
    }

    /// The next turn after the result showed.
    fn pass_on(&mut self, out: &mut Vec<Command>) {
        let out_of_it = |letters: &[u32], rider: usize, limit| letters[rider] >= limit;
        if self.setting() && !self.success {
            self.order.rotate_left(1);
            return self.ready(out);
        }
        if out_of_it(&self.letters, 0, self.params.letters) {
            return self.over(false, out);
        }
        self.turn += 1;
        if self.turn < self.order.len() {
            return self.ready(out);
        }
        // Everyone had their try: who spelled the word is out, and the setter sets again.
        let (letters, limit) = (self.letters.clone(), self.params.letters);
        self.order.retain(|&r| !out_of_it(&letters, r, limit));
        (self.turn, self.set) = (0, None);
        out.push(Command::Show(None));
        if self.order == [0] {
            self.over(true, out);
        } else {
            self.ready(out);
        }
    }

    fn landed(&mut self, rider: usize, trick: Trick, regular: bool, out: &mut Vec<Command>) {
        let everywhere = rider != 0 || self.touched.iter().all(|t| *t);
        if !self.setting() {
            let same = self.trick().is_some_and(|set| trick.same(set));
            let message = if !same { Message::Wrong } else if everywhere { Message::Copied } else { Message::NotCopied };
            return self.judge(message, same && everywhere, self.params.judged, out);
        }
        if !everywhere {
            return self.judge(Message::TrickNotSet, false, self.params.judged_set, out);
        }
        let new = !self.used.iter().any(|t| trick.same(*t));
        if new {
            if self.used.len() == self.params.remembered {
                self.used.remove(0);
            }
            self.used.push(trick);
            self.set = Some((trick, regular));
            out.push(Command::Show(Some(trick)));
        }
        let wait = if rider == 0 { self.params.judged_set } else { self.params.judged };
        self.judge(if new { Message::TrickSet } else { Message::Repeated }, new, wait, out);
    }

    fn judge(&mut self, message: Message, success: bool, seconds: f32, out: &mut Vec<Command>) {
        (self.state, self.success) = (State::Judged, success);
        for id in [self.clock.take(), self.outside.take()].into_iter().flatten() {
            self.timers.remove(id);
        }
        let rider = self.rider();
        out.extend([Command::Say { rider, message }, Command::Clock(None), Command::Outside(None), Command::Stop { rider }]);
        self.wait(seconds);
    }

    fn boundary(&mut self, inside: bool, out: &mut Vec<Command>) {
        if inside {
            if let Some(id) = self.outside.take() {
                self.timers.remove(id);
                out.push(Command::Outside(None));
            }
        } else if self.trying(0) && self.outside.is_none() {
            self.outside = Some(self.timers.add_countdown(self.params.out_of_bounds));
            out.push(Command::Outside(Some(self.params.out_of_bounds)));
        }
    }

    fn over(&mut self, won: bool, out: &mut Vec<Command>) {
        self.won = won;
        out.push(Command::Won(won));
        self.complete(if won { Completion::Owned } else { Completion::Killed }, out);
    }

    fn complete(&mut self, how: Completion, out: &mut Vec<Command>) {
        self.state = State::Over;
        out.extend([Command::Stop { rider: self.rider() }, Command::Clock(None), Command::Outside(None), Command::Complete(how)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KICKFLIP: Trick = Trick { id: 95, half_turns: 0 };

    fn game(change: impl FnOnce(&mut Params)) -> SkateRun {
        let mut p = Params::new(2);
        change(&mut p);
        let mut run = SkateRun::new(p);
        run.start();
        run
    }

    /// Ticks until the attempt of the next rider runs; everything said on the way.
    fn attempt(run: &mut SkateRun) -> Vec<Command> {
        let mut out = Vec::new();
        for _ in 0..1200 {
            out.extend(run.tick());
            if run.finished() || out.iter().any(|c| matches!(c, Command::Clock(Some(_)))) {
                return out;
            }
        }
        panic!("no attempt: {out:?}");
    }

    fn land(run: &mut SkateRun, rider: usize, trick: Trick) -> Vec<Command> {
        run.handle(Event::Landed { rider, trick: Some(trick), regular: false })
    }

    fn said(out: &[Command]) -> Vec<Message> {
        out.iter().filter_map(|c| if let Command::Say { message, .. } = c { Some(*message) } else { None }).collect()
    }

    #[test]
    fn the_opponent_sets_first_and_keeps_setting_while_its_tricks_land() {
        let mut run = game(|_| {});
        let out = attempt(&mut run);
        assert!(out.contains(&Command::Ride { rider: 1, copy: None, used: Vec::new() }), "{out:?}");
        assert_eq!(said(&land(&mut run, 1, KICKFLIP)), [Message::TrickSet]);
        let out = attempt(&mut run);
        assert_eq!((run.rider(), said(&out)), (0, vec![Message::CopyTrick]));
        assert!(out.contains(&Command::Place { rider: 0, regular: Some(false) }), "the setter's stance: {out:?}");
        assert_eq!(said(&land(&mut run, 0, KICKFLIP)), [Message::Copied]);
        attempt(&mut run);
        assert_eq!((run.rider(), run.setting(), run.letters()), (1, true, &[0, 0][..]));
    }

    #[test]
    fn a_copy_has_to_be_the_same_trick_with_the_same_spin_either_way() {
        for (trick, message) in [(Trick { id: 95, half_turns: -1 }, Message::Copied), (Trick { id: 95, half_turns: 2 }, Message::Wrong), (Trick { id: 96, half_turns: 1 }, Message::Wrong)] {
            let mut run = game(|_| {});
            attempt(&mut run);
            land(&mut run, 1, Trick { id: 95, half_turns: 1 });
            attempt(&mut run);
            assert_eq!(said(&land(&mut run, 0, trick)), [message], "{trick:?}");
        }
    }

    #[test]
    fn a_line_that_starts_with_something_else_is_no_attempt() {
        let mut run = game(|_| {});
        attempt(&mut run);
        assert!(run.handle(Event::Landed { rider: 1, trick: None, regular: true }).is_empty());
        assert!(land(&mut run, 0, KICKFLIP).is_empty(), "not the player's turn");
        assert_eq!(run.state(), State::Attempt);
    }

    #[test]
    fn five_missed_copies_lose_the_game() {
        let mut run = game(|_| {});
        for n in 0..5 {
            attempt(&mut run);
            land(&mut run, 1, Trick { id: n, half_turns: 0 });
            attempt(&mut run);
            assert_eq!(said(&run.handle(Event::Wipeout { rider: 0 })), [Message::Bailed]);
        }
        let out = attempt(&mut run);
        assert_eq!(run.letters(), [5, 0]);
        assert!(out.contains(&Command::Won(false)) && out.contains(&Command::Complete(Completion::Killed)), "{out:?}");
    }

    #[test]
    fn a_failed_set_passes_the_lead_without_a_letter_and_the_player_can_win() {
        let mut run = game(|p| p.letters = 1);
        attempt(&mut run);
        run.handle(Event::Wipeout { rider: 1 });
        let out = attempt(&mut run);
        assert_eq!((run.rider(), run.setting(), run.letters(), said(&out)), (0, true, &[0, 0][..], vec![Message::SetTrick]));
        land(&mut run, 0, KICKFLIP);
        let out = attempt(&mut run);
        assert!(out.contains(&Command::Ride { rider: 1, copy: Some(KICKFLIP), used: vec![KICKFLIP] }), "{out:?}");
        // The clock runs out on the opponent.
        let out = attempt(&mut run);
        assert!(said(&out).contains(&Message::OutOfTime) && out.contains(&Command::Complete(Completion::Owned)), "{out:?}");
    }

    #[test]
    fn a_set_trick_may_not_repeat_the_last_three_unless_the_spin_differs() {
        let mut run = game(|p| p.letters = 99);
        let kick = |half_turns| Trick { half_turns, ..KICKFLIP };
        for (trick, message) in [(kick(0), Message::TrickSet), (kick(1), Message::TrickSet), (Trick { id: 1, half_turns: 0 }, Message::TrickSet),
            (Trick { id: 2, half_turns: 0 }, Message::TrickSet), (kick(0), Message::TrickSet), (kick(0), Message::Repeated)] {
            attempt(&mut run);
            assert_eq!((run.rider(), said(&land(&mut run, 1, trick))), (1, vec![message]), "{trick:?}");
            if message == Message::TrickSet {
                attempt(&mut run);
                land(&mut run, 0, trick);
            }
        }
    }

    #[test]
    fn a_trick_has_to_touch_every_spot() {
        let mut run = game(|p| p.spots = 2);
        attempt(&mut run);
        land(&mut run, 1, KICKFLIP);
        attempt(&mut run);
        run.handle(Event::Spot(0));
        assert_eq!(said(&land(&mut run, 0, KICKFLIP)), [Message::NotCopied]);
        attempt(&mut run);
        assert_eq!(said(&land(&mut run, 1, KICKFLIP)), [Message::Repeated]);
        attempt(&mut run);
        assert_eq!((run.rider(), run.setting()), (0, true));
        run.handle(Event::Spot(0));
        run.handle(Event::Spot(1));
        assert_eq!(said(&land(&mut run, 0, Trick { id: 96, half_turns: 0 })), [Message::TrickSet]);
    }

    #[test]
    fn outside_the_area_the_player_is_put_back_after_a_while() {
        let mut run = game(|p| (p.attempt, p.out_of_bounds) = (30.0, 2.0));
        attempt(&mut run);
        run.handle(Event::Wipeout { rider: 1 });
        attempt(&mut run);
        assert_eq!(run.handle(Event::Boundary { inside: false }), [Command::Outside(Some(2.0))]);
        assert_eq!(run.handle(Event::Boundary { inside: true }), [Command::Outside(None)]);
        run.handle(Event::Boundary { inside: false });
        let out: Vec<_> = (0..130).flat_map(|_| run.tick()).collect();
        assert_eq!(out, [Command::Outside(None), Command::PutBack]);
        assert_eq!(run.state(), State::Attempt);
    }
}
