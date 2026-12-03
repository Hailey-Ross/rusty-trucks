//! The map tutorial video (FE 71, template FMV_tutorial_map, `tutorial_videos/map_tutorial`; research b1076):
//! ShowMapTutorial (PresHudGroup_Start) and the Lua binding OpenMapTutorial (828546E0) push FE 71. Its enter
//! (8263F538) loads speech line 0x2158 of speaker 0x1E, its update (8263F5A0) opens the movie once the line is loaded,
//! and the movie's `Progression.TriggerMapTutorialSpeech` (825B0F50) plays it. The movie steps its frames and stops on
//! the last one; its UpdateInput is empty, so the screen host closes it, and FE 71 pops itself when it shows again
//! (Open, slot 26 8263F670).
//! Details: docs/hails-additions/43-career.md#the-map-tutorial-video

use bevy::prelude::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Template name of the movie (menu tables).
pub(crate) const TEMPLATE: &str = "FMV_tutorial_map";
/// The line the movie plays (speaker 0x1E, id 0x2158).
pub(crate) const SPEECH: (u32, u32) = (0x1E, 0x2158);

#[derive(Resource, Default, Debug)]
pub(crate) struct MapTutorial {
    /// Pushes waiting (a request while the video is up queues behind it, as FE pushes stack).
    pub pending: u32,
    /// The movie asked for its line (TriggerMapTutorialSpeech; set by the native, taken by `sync`).
    pub speech: Arc<AtomicBool>,
}

impl MapTutorial {
    pub(crate) fn wanted(&self) -> bool {
        self.pending > 0
    }

    /// The video closes (A or B, or no movie in the install).
    pub(crate) fn close(&mut self) {
        self.pending = self.pending.saturating_sub(1);
    }
}

/// The movie's native while the video is up; `speech` records the line request.
pub(crate) fn natives(object: &str, method: &str, speech: &AtomicBool) -> Option<crate::apt_vm::Value> {
    match (object, method) {
        ("Progression", "TriggerMapTutorialSpeech") => {
            speech.store(true, Ordering::Relaxed);
            Some(crate::apt_vm::Value::Undefined)
        }
        _ => None,
    }
}

/// Takes the presentation's requests and plays the line the movie asked for. `SKATE_MAP_TUTORIAL_AT=<seconds>` (a test
/// switch) requests the video once at that time, so it can be checked without reaching photo_univ_05.
pub(crate) fn sync(presenter: Option<Res<crate::presentation_run::Presenter>>, mut tutorial: ResMut<MapTutorial>,
    time: Res<Time>, mut test_done: Local<bool>) {
    static TEST_AT: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    let test_at = *TEST_AT.get_or_init(|| std::env::var("SKATE_MAP_TUTORIAL_AT").ok().and_then(|v| v.trim().parse().ok()));
    if let Some(at) = test_at.filter(|at| !*test_done && time.elapsed_secs() >= *at) {
        *test_done = true;
        info!("MAP_TUTORIAL requested by SKATE_MAP_TUTORIAL_AT={at}");
        tutorial.pending += 1;
    }
    let Some(presenter) = presenter else { return };
    if let Ok(mut n) = presenter.map_tutorial.lock() {
        tutorial.pending += std::mem::take(&mut *n);
    }
    if tutorial.speech.swap(false, Ordering::Relaxed) {
        let played = presenter.play_line(SPEECH);
        info!("MAP_TUTORIAL speech {:?}: {}", SPEECH, if played { "playing" } else { "not played (a line is playing or none exported)" });
    }
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<MapTutorial>().add_systems(Update, sync);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_queue_and_each_close_takes_one() {
        let mut t = MapTutorial { pending: 2, ..Default::default() };
        assert!(t.wanted());
        t.close();
        assert!(t.wanted());
        t.close();
        t.close();
        assert!(!t.wanted());
    }

    #[test]
    fn the_speech_native_records_the_request() {
        let speech = AtomicBool::new(false);
        assert!(natives("Progression", "TriggerMapTutorialSpeech", &speech).is_some());
        assert!(speech.load(Ordering::Relaxed));
        assert!(natives("Progression", "Other", &speech).is_none());
    }

    #[test]
    fn show_map_tutorial_reaches_the_screen_and_ends_at_once() {
        use skate_core::presentation::{Event, Group, Out};
        let mut p = crate::presentation_run::Presenter::default();
        p.manager.start(Group { id: "photo_univ_05/initial".into(), owner: "t".into(),
            events: vec![Event { kind: "ShowMapTutorial".into(), args: [None, None], mask: 0 }] });
        assert_eq!(p.update(0.016), [Out::GroupFinished("photo_univ_05/initial".into())]);
        assert_eq!(*p.map_tutorial.lock().unwrap(), 1);
    }
}
