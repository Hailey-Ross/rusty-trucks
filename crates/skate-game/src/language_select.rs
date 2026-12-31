//! FE 47 LanguageSelect (template LanguageSelect, `languages/languageselect`; research b1198): retail opens it on every
//! cold boot (BootFlow 826FDD70; only a self-relaunch skips it), preselected to the start language. Its input (82639440):
//! Up / Down move the row with wrap-around and set it as the screen state, A sets the row's language (table 0x821FC8D4,
//! SetLanguage 82D08330) and closes; any key restarts the 10 s timer, and the update (82639400) closes it after 10 s
//! without input, keeping the language. The choice is not saved. Details: docs/hails-additions/52-languages.md
//! NOT RETAIL YET: the row the screen starts on (the enter is not read: ours starts on the current language).

use bevy::prelude::*;

pub(crate) const TEMPLATE: &str = "LanguageSelect";
/// Row -> language (table 0x821FC8D4: language ids 0, 1, 3, 2, 4, 5).
pub(crate) const ROWS: [&str; 6] = ["english", "french", "italian", "german", "spanish", "dutch"];
/// 82639400: closes after this long without input.
pub(crate) const TIMEOUT_SECONDS: f32 = 10.0;
const KEY_NEXT: u32 = 2;
const KEY_UP: u32 = 12;
const KEY_DOWN: u32 = 13;

#[derive(Resource, Default, Debug, PartialEq)]
pub(crate) struct LanguageSelect {
    pub open: bool,
    pub row: u8,
    /// Seconds since the last key.
    pub idle: f32,
    /// Opened once this run (the boot flow's step is done).
    pub done: bool,
    /// The menu stage has the screen up.
    pub shown: bool,
}

/// The start waits on the screen: retail's boot flow asks the language (826FDD70) before the logo movie (826FDEF0) and
/// before the world loads. Set when the screen opens at start, cleared when it closes.
static HOLDS_START: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn holds_start() -> bool {
    HOLDS_START.load(std::sync::atomic::Ordering::Relaxed)
}

/// True once, on the frame the screen that held the start is gone.
pub(crate) fn released(select: Res<LanguageSelect>) -> bool {
    !select.open && HOLDS_START.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// Without a working menu stage the screen never shows: the start goes on after this long.
const SHOW_WAIT: f32 = 5.0;

fn give_up(time: Res<Time<Real>>, mut select: ResMut<LanguageSelect>, mut waited: Local<f32>) {
    if !select.open || select.shown {
        return;
    }
    // One long loading frame does not use up the wait.
    *waited += time.delta_secs().min(0.1);
    if *waited > SHOW_WAIT {
        warn!("LANGUAGE_SELECT did not show in {SHOW_WAIT} s: skipped");
        select.open = false;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    /// The row moved: the screen state.
    Select(u8),
    /// A: set this language and close.
    Pick(&'static str),
}

impl LanguageSelect {
    pub(crate) fn open_on(&mut self, language: &str) {
        self.open = true;
        self.done = true;
        self.idle = 0.0;
        self.row = ROWS.iter().position(|l| *l == language).unwrap_or(0) as u8;
    }

    pub(crate) fn key(&mut self, key: u32) -> Option<Effect> {
        self.idle = 0.0;
        let n = ROWS.len() as u8;
        match key {
            KEY_DOWN => {
                self.row = (self.row + 1) % n;
                Some(Effect::Select(self.row))
            }
            KEY_UP => {
                self.row = (self.row + n - 1) % n;
                Some(Effect::Select(self.row))
            }
            KEY_NEXT => {
                self.open = false;
                Some(Effect::Pick(ROWS[self.row as usize % ROWS.len()]))
            }
            _ => None,
        }
    }

    /// The idle timer; true when it closed the screen.
    pub(crate) fn tick(&mut self, seconds: f32) -> bool {
        if !self.open {
            return false;
        }
        self.idle += seconds;
        if self.idle >= TIMEOUT_SECONDS {
            self.open = false;
            return true;
        }
        false
    }
}

/// The boot step: open once at start, unless `SKATE_LANGUAGE_SELECT=0` (ours: automated runs and players who skip it).
pub(crate) fn boot(mut select: ResMut<LanguageSelect>) {
    if select.done {
        return;
    }
    select.done = true;
    if std::env::var("SKATE_LANGUAGE_SELECT").is_ok_and(|v| v.trim() == "0") || std::env::var("SKATE_AUTOPILOT").is_ok_and(|v| v.trim() == "1") {
        info!("LANGUAGE_SELECT skipped (SKATE_LANGUAGE_SELECT=0 or autopilot)");
        return;
    }
    select.open_on(crate::language::id());
    HOLDS_START.store(true, std::sync::atomic::Ordering::Relaxed);
    info!("LANGUAGE_SELECT open on {}", crate::language::id());
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<LanguageSelect>().add_systems(Startup, boot).add_systems(Update, give_up);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_that_never_shows_is_given_up_and_a_shown_one_is_not() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>().init_resource::<LanguageSelect>().add_systems(Update, give_up);
        let mut run = |shown: bool, frames: usize| {
            let mut s = app.world_mut().resource_mut::<LanguageSelect>();
            s.open_on("english");
            s.shown = shown;
            for _ in 0..frames {
                app.world_mut().resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_secs(20));
                app.update();
            }
            app.world().resource::<LanguageSelect>().open
        };
        assert!(run(true, 80));
        assert!(run(false, 10), "long loading frames do not use up the wait");
        assert!(!run(false, 60));
    }

    #[test]
    fn rows_wrap_a_picks_and_ten_idle_seconds_close() {
        let mut s = LanguageSelect::default();
        s.open_on("german");
        assert_eq!(s.row, 3);
        assert_eq!(s.key(KEY_DOWN), Some(Effect::Select(4)));
        assert_eq!(s.key(KEY_DOWN), Some(Effect::Select(5)));
        assert_eq!(s.key(KEY_DOWN), Some(Effect::Select(0)), "wraps past the last row");
        assert_eq!(s.key(KEY_UP), Some(Effect::Select(5)), "and back");
        s.tick(9.0);
        assert_eq!(s.key(7), None);
        assert!(!s.tick(9.0), "any key restarts the timer");
        assert!(s.tick(1.0) && !s.open);
        s.open_on("english");
        s.key(KEY_DOWN);
        assert_eq!(s.key(KEY_NEXT), Some(Effect::Pick("french")));
        assert!(!s.open);
        s.open_on("klingon");
        assert_eq!(s.row, 0);
    }
}
