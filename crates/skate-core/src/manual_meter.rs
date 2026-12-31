//! The manual balance meter's value and mode (TU3 8255E080 writer, 8266A310 HUD side;
//! docs/hails-additions/31-retail-menus.md "Manual meter").

/// Retail's constants (0x820997B8 / 0x822F8E94, 0x82099280, 0x820849C8).
pub const EDGE: f32 = 0.9;
pub const HOLD: f32 = 0.2;
pub const TICK: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    #[default]
    Off = 0,
    /// In a manual, not yet held for [`HOLD`].
    Rollover = 1,
    On = 2,
    /// In the air with the stick already held in range.
    Primed = 3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    /// Input action 68 (right stick y), 0 while suppressed.
    pub stick_y: f32,
    /// PhysOut +32, byte +325.
    pub manual: bool,
    /// The filtered physics state is Air (PhysOut +64, word 0 == 2; `FilteredCategory`).
    pub airborne: bool,
}

/// The two events retail raises as the mode reaches and leaves [`Mode::On`] through the edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Enter,
    Lost,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ManualMeter {
    pub value: f32,
    pub mode: Mode,
    timer: f32,
}

impl ManualMeter {
    /// One 60 Hz update.
    pub fn step(&mut self, input: Input) -> Option<Cue> {
        let v = -input.stick_y;
        self.value = v;
        let in_range = v > -EDGE && v < EDGE;
        if input.manual && in_range {
            match self.mode {
                Mode::Off | Mode::Primed => self.mode = Mode::Rollover,
                Mode::Rollover => {
                    self.timer += TICK;
                    if self.timer > HOLD {
                        self.mode = Mode::On;
                        return Some(Cue::Enter);
                    }
                }
                Mode::On => {}
            }
            return None;
        }
        if !input.manual && in_range && v != 0.0 && input.airborne {
            self.mode = Mode::Primed;
            return None;
        }
        let lost = input.manual && self.mode == Mode::On && (v > EDGE || v < -EDGE);
        self.mode = Mode::Off;
        self.timer = 0.0;
        lost.then_some(Cue::Lost)
    }

    /// The movie's SetState for the mode and side (8266A310): below 0 is the nose.
    pub fn movie_state(&self) -> i32 {
        let nose = self.value < 0.0;
        match (self.mode, nose) {
            (Mode::Off, _) => 1,
            (Mode::Rollover, true) => 2,
            (Mode::Rollover, false) => 4,
            (_, true) => 3,
            (_, false) => 5,
        }
    }

    /// `_global.MeterForManualing.Update`'s argument: the value times 100, truncated toward zero.
    pub fn movie_value(&self) -> i32 {
        (self.value * 100.0) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manual(y: f32) -> Input {
        Input { stick_y: y, manual: true, airborne: false }
    }

    #[test]
    fn a_held_manual_turns_on_after_a_fifth_of_a_second() {
        let mut m = ManualMeter::default();
        assert_eq!(m.step(manual(0.5)), None);
        assert_eq!((m.mode, m.movie_state(), m.movie_value()), (Mode::Rollover, 2, -50));
        let ticks = (1..60).find(|_| m.step(manual(0.5)) == Some(Cue::Enter)).unwrap();
        assert!((12..=13).contains(&ticks), "{ticks}");
        assert_eq!((m.mode, m.movie_state()), (Mode::On, 3));
        m.step(manual(-0.5));
        assert_eq!((m.movie_state(), m.movie_value()), (5, 50), "the other side is the tail");
    }

    #[test]
    fn past_the_edge_it_is_lost_and_ending_the_manual_is_silent() {
        let on = ManualMeter { value: 0.0, mode: Mode::On, timer: 0.3 };
        let mut m = on;
        assert_eq!(m.step(manual(1.0)), Some(Cue::Lost));
        assert_eq!((m.mode, m.timer), (Mode::Off, 0.0));
        let mut m = on;
        assert_eq!(m.step(Input::default()), None);
        assert_eq!(m.mode, Mode::Off);
        let mut m = on;
        assert_eq!(m.step(manual(EDGE)), None, "exactly on the edge: off without the event");
        assert_eq!(m.mode, Mode::Off);
    }

    #[test]
    fn a_primed_stick_shows_its_side_and_starts_the_rollover_on_contact() {
        let mut m = ManualMeter::default();
        let primed = Input { stick_y: 0.4, manual: false, airborne: true };
        m.step(primed);
        assert_eq!((m.mode, m.movie_state()), (Mode::Primed, 3));
        m.step(manual(0.4));
        assert_eq!(m.mode, Mode::Rollover);
        m.step(Input { stick_y: 0.0, ..primed });
        assert_eq!(m.mode, Mode::Off);
    }
}
