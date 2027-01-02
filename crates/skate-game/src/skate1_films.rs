//! The first Skate's film menu: RB lists the films still to do, RB again shows the next one and Y films the shown one
//! where the skater is (docs/hails-additions/65-other-skate-games.md#films).
use crate::ftl_host::{FollowTheLeader, FtlData};
use crate::hud_challenge::{ChallengeHudState, Component, FilmPick, ObjectiveRow};
use bevy::prelude::*;

const RB: u16 = 0x0200;
const Y: u16 = 0x8000;

#[derive(Resource)]
pub(crate) struct FilmMenu {
    /// The menu closes this long after the last press (82369128: 5000 ms).
    pub seconds: f32,
    open: Option<Open>,
    held: u16,
    /// The film Y chose, for the challenge host.
    pub wanted: Option<String>,
}

struct Open {
    films: Vec<String>,
    at: usize,
    left: f32,
}

impl Default for FilmMenu {
    fn default() -> Self {
        Self { seconds: 5.0, open: None, held: 0, wanted: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Show,
    Close,
    Film,
}

impl FilmMenu {
    fn step(&mut self, pressed: u16, seconds: f32, films: impl FnOnce() -> Vec<String>) -> Option<Step> {
        let Some(open) = self.open.as_mut() else {
            if pressed & RB == 0 {
                return None;
            }
            let films = films();
            if films.is_empty() {
                return None;
            }
            self.open = Some(Open { films, at: 0, left: self.seconds });
            return Some(Step::Show);
        };
        open.left -= seconds;
        if pressed & Y != 0 {
            self.wanted = Some(open.films[open.at].clone());
            self.open = None;
            return Some(Step::Film);
        }
        if pressed & RB != 0 {
            open.at = (open.at + 1) % open.films.len();
            open.left = self.seconds;
            return Some(Step::Show);
        }
        if open.left <= 0.0 {
            self.open = None;
            return Some(Step::Close);
        }
        None
    }
}

/// The films to offer: not finished, those the story has open first. Retail offers only those; the others come after
/// them while parts of the story are missing.
fn to_do<'a>(rows: &'a [FtlData], career: &crate::skate1_career::Skate1Career) -> Vec<&'a FtlData> {
    let open: std::collections::BTreeSet<&str> = career.progress.open(&career.entries).map(|e| e.id.as_str()).collect();
    let mut films: Vec<&FtlData> = rows.iter()
        .filter(|r| r.film_timer && !career.progress.finished.contains(&r.id.to_ascii_lowercase())).collect();
    films.sort_by_key(|r| !open.contains(r.id.as_str()));
    films
}

/// The shop whose sign a film shows, by its side of the story.
fn icon(id: &str) -> &'static str {
    if id.starts_with("ah_") { "Icon_slappys_film" } else { "Icon_regs_film" }
}

/// Test runs: `SKATE_FILM_MENU=20,22,24` presses RB at each of these seconds and Y at the last.
fn scripted(now: f32, before: f32) -> u16 {
    static AT: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    let at = AT.get_or_init(|| std::env::var("SKATE_FILM_MENU").unwrap_or_default().split(',').filter_map(|s| s.trim().parse().ok()).collect());
    let due = at.iter().position(|t| (before..now).contains(t));
    due.map_or(0, |i| if i + 1 == at.len() { Y } else { RB })
}

fn update(mut menu: ResMut<FilmMenu>, career: Option<Res<crate::skate1_career::Skate1Career>>, ftl: Res<FollowTheLeader>,
    challenges: Option<Res<crate::challenges::Challenges>>, mut input: ResMut<crate::input::ControllerInput>,
    mut hud: ResMut<ChallengeHudState>, pause: Option<Res<crate::pause_man::ThePauseMan>>, time: Res<Time>) {
    let Some(career) = career else { return };
    let buttons = input.raw_input().buttons;
    let now = time.elapsed_secs();
    let pressed = buttons & !std::mem::replace(&mut menu.held, buttons) | scripted(now, now - time.delta_secs());
    let busy = ftl.busy()
        || challenges.is_some_and(|c| c.run.is_some() || c.tutorial.is_some());
    let paused = !crate::pause_man::world_steps(pause.as_deref());
    if busy || paused {
        if menu.open.take().is_some() {
            hud.film_pick = None;
            if !busy {
                hud.show(Component::Objective, false);
            }
        }
        return;
    }
    let step = menu.step(pressed, time.delta_secs(), || to_do(&ftl.rows, &career).iter().map(|r| r.id.clone()).collect());
    match step {
        Some(Step::Show) => {
            let Some(open) = menu.open.as_ref() else { return };
            let Some(film) = ftl.rows.iter().find(|r| r.id == open.films[open.at]) else { return };
            info!("SKATE_FILMS {} of {}: {}", open.at + 1, open.films.len(), film.id);
            hud.film_pick = Some(FilmPick { index: open.at, total: open.films.len() });
            hud.film_icon = icon(&film.id).into();
            hud.activity_title = film.title_id.clone();
            hud.objectives = film.objectives.owned.iter().map(|o| ObjectiveRow {
                state: 3,
                kind: crate::hud_challenge::CHECK_ROW,
                title: o.title_id.clone().unwrap_or_default(),
                value: String::new(),
                title_arg: o.title_arg.clone(),
            }).collect();
            hud.show(Component::Objective, true);
        }
        Some(Step::Film) => {
            info!("SKATE_FILMS film {:?}", menu.wanted);
            input.hold_back(Y);
            hud.film_pick = None;
        }
        Some(Step::Close) => {
            hud.film_pick = None;
            hud.show(Component::Objective, false);
        }
        None => {}
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<FilmMenu>()
        .add_systems(Update, update.before(crate::ftl_host::FilmRunSet).run_if(crate::challenges::opted_in));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rb_opens_and_cycles_y_films_and_the_menu_closes_by_itself() {
        let mut m = FilmMenu::default();
        let films = || vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(m.step(Y, 0.1, films), None, "Y alone opens nothing");
        assert_eq!(m.step(RB, 0.1, Vec::new), None, "nothing left to film");
        assert_eq!(m.step(RB, 0.1, films), Some(Step::Show));
        assert_eq!(m.step(RB, 0.1, films), Some(Step::Show));
        assert_eq!(m.step(Y, 0.1, films), Some(Step::Film));
        assert_eq!(m.wanted.take().as_deref(), Some("b"));
        m.step(RB, 0.1, films);
        m.step(RB, 0.1, films);
        assert_eq!(m.step(RB, 0.1, films), Some(Step::Show));
        assert_eq!(m.open.as_ref().unwrap().at, 0, "the list starts over");
        assert_eq!(m.step(0, 4.9, films), None);
        assert_eq!(m.step(0, 0.2, films), Some(Step::Close));
    }
}
