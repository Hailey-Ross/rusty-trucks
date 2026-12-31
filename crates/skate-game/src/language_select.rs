//! FE 47 LanguageSelect (template LanguageSelect, `languages/languageselect`; research b1198): retail opens it on every
//! cold boot (BootFlow 826FDD70; only a self-relaunch skips it), preselected to the start language. Its input (82639440):
//! Up / Down move the row with wrap-around and set it as the screen state, A sets the row's language (table 0x821FC8D4,
//! SetLanguage 82D08330) and closes; any key restarts the 10 s timer, and the update (82639400) closes it after 10 s
//! without input, keeping the language. The choice is not saved. Details: docs/hails-additions/52-languages.md
//! FE 5 ESRB (`bootflow/esrb`) follows it and holds the start for 4 s (BootFlow 826FDE48, update 82608E38).
//! NOT RETAIL YET: the row the screen starts on (the enter is not read: ours starts on the current language).

use bevy::prelude::*;

pub(crate) const TEMPLATE: &str = "LanguageSelect";
/// Row -> language (table 0x821FC8D4: language ids 0, 1, 3, 2, 4, 5).
pub(crate) const ROWS: [&str; 6] = ["english", "french", "italian", "german", "spanish", "dutch"];
/// 82639400: closes after this long without input.
pub(crate) const TIMEOUT_SECONDS: f32 = 10.0;
/// FE 5's template.
pub(crate) const ESRB_TEMPLATE: &str = "ESRB";
/// 82608E38: the boot flow goes on once the screen has been up this long.
pub(crate) const ESRB_SECONDS: f32 = 4.0;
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
    /// Closed, its outro still plays: 826FDD70 goes on once FE 47 left the stack (82D09A40).
    pub leaving: bool,
}

/// FE 5, the ratings and copyright screen between the language screen and the logo movie.
#[derive(Resource, Default, Debug, PartialEq)]
pub(crate) struct EsrbScreen {
    pub open: bool,
    /// The menu stage has the screen up.
    pub shown: bool,
    /// Opened once this run.
    pub done: bool,
    pub seconds: f32,
}

impl EsrbScreen {
    /// True when the time is up and the screen closed.
    pub(crate) fn tick(&mut self, seconds: f32) -> bool {
        if !self.open || !self.shown {
            return false;
        }
        self.seconds += seconds;
        self.open = self.seconds < ESRB_SECONDS;
        !self.open
    }
}

/// The language screen that held the start is gone: FE 5 is next.
fn open_esrb(select: Res<LanguageSelect>, mut esrb: ResMut<EsrbScreen>) {
    if holds_start() && !select.open && !select.leaving && !esrb.done {
        *esrb = EsrbScreen { open: true, done: true, ..default() };
    }
}

/// The start waits on both screens: retail's boot flow asks the language (826FDD70) and shows FE 5 (826FDE48) before the
/// logo movie (826FDEF0) and before the world loads. Set when the language screen opens at start, cleared when FE 5 closes.
static HOLDS_START: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn holds_start() -> bool {
    HOLDS_START.load(std::sync::atomic::Ordering::Relaxed)
}

/// True once, on the frame the last screen that held the start is gone.
pub(crate) fn released(select: Res<LanguageSelect>, esrb: Res<EsrbScreen>) -> bool {
    !select.open && esrb.done && !esrb.open && HOLDS_START.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// Without a working menu stage the screen never shows: the start goes on after this long.
const SHOW_WAIT: f32 = 5.0;

fn give_up(time: Res<Time<Real>>, mut select: ResMut<LanguageSelect>, mut esrb: ResMut<EsrbScreen>, mut waited: Local<f32>) {
    if !(select.open && !select.shown || select.leaving || esrb.open && !esrb.shown) {
        *waited = 0.0;
        return;
    }
    // One long loading frame does not use up the wait.
    *waited += time.delta_secs().min(0.1);
    if *waited > SHOW_WAIT && select.leaving {
        warn!("BOOT_SCREEN {TEMPLATE} did not finish its outro in {SHOW_WAIT} s");
        select.leaving = false;
    } else if *waited > SHOW_WAIT {
        warn!("BOOT_SCREEN {} did not show in {SHOW_WAIT} s: skipped", if select.open { TEMPLATE } else { ESRB_TEMPLATE });
        (select.open, esrb.open) = (false, false);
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
                (self.open, self.leaving) = (false, self.shown);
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
            (self.open, self.leaving) = (false, self.shown);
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
    app.init_resource::<LanguageSelect>().init_resource::<EsrbScreen>().add_systems(Startup, boot)
        .add_systems(Update, (give_up, open_esrb.after(crate::retail_menu_stage::MenuStageSet)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_that_never_shows_is_given_up_and_a_shown_one_is_not() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>().init_resource::<LanguageSelect>().init_resource::<EsrbScreen>().add_systems(Update, give_up);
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
    fn the_ratings_screen_counts_four_seconds_once_shown() {
        let mut s = EsrbScreen { open: true, done: true, ..default() };
        assert!(!s.tick(9.0) && s.open, "not up yet: no time runs");
        s.shown = true;
        assert!(!s.tick(3.9) && s.open);
        assert!(s.tick(0.1) && !s.open);
        assert!(!s.tick(1.0), "closed once");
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
        s.shown = true;
        assert_eq!(s.key(KEY_NEXT), Some(Effect::Pick("french")));
        assert!(!s.open && s.leaving, "FE 5 waits for its outro");
        s.open_on("klingon");
        assert_eq!(s.row, 0);
    }
}
