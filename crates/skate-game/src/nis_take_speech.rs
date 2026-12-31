//! The lines a cutscene take speaks (8267DF58, 82482E28; doc 43 "Cutscene look channels and speech").
use crate::presentation_run::{NIS_FIRST_ID, Presenter};
use crate::world_audio::{AnnouncerLine, AnnouncerSpeechEvent, LivingWorldAudio};
use bevy::prelude::*;
use skate_audio::world::cameraman::{ANNOUNCERS, NO_CHARACTER};
use skate_data::ice_camera::{SPEECH_PLAY, SpeechPoint, speech_points};

/// Retail's constants as defaults (a mod may change them).
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct NisSpeechTuning {
    /// Script id to announcer event, for the ids the takes use (8224ED38).
    pub announcer_lines: Vec<(u32, u16)>,
    /// With character 0, stands for the challenge's own line (82482E28).
    pub challenge_line: u32,
    /// The scene's end stops its line (8282B348, 824A6850).
    pub stops_with_scene: bool,
}

impl Default for NisSpeechTuning {
    fn default() -> Self {
        Self { announcer_lines: vec![(491, 0x6098)], challenge_line: 7257, stops_with_scene: true }
    }
}

/// The running scene's speech segments per take and how far they have been read.
#[derive(Default)]
pub(crate) struct Speech {
    takes: Vec<Vec<SpeechPoint>>,
    /// The take and its segment read last.
    cursor: Option<(usize, usize)>,
    fired: Vec<(usize, usize)>,
    /// The scene's line started last (`Presenter::stop_line`).
    line: Option<u64>,
    /// Its sting (`Presenter::stop_sting`).
    sting: Option<u64>,
}

/// Who says a line and where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Line {
    /// The nis.big lines (ids from 5000).
    Nis(u32, u32),
    Announcer(u16),
    /// The living world's and the main cast's script lines.
    Script(u32, u32),
    None,
}

/// `announcer` and `own`: the running challenge's character, for character 0, and its own line.
fn resolve(p: &SpeechPoint, announcer: Option<u32>, own: Option<u32>, tuning: &NisSpeechTuning) -> Line {
    let id = if p.character == 0 && p.id == tuning.challenge_line { own.unwrap_or(0) } else { p.id };
    if id == 0 {
        return Line::None;
    }
    let character = match p.character {
        0 => announcer.filter(|&c| c != NO_CHARACTER).unwrap_or(0),
        c => c,
    };
    if id >= NIS_FIRST_ID {
        Line::Nis(character, id)
    } else if ANNOUNCERS.contains(&character) {
        tuning.announcer_lines.iter().find(|l| l.0 == id).map_or(Line::None, |l| Line::Announcer(l.1))
    } else {
        Line::Script(character, id)
    }
}

impl Speech {
    pub(crate) fn read(ice: &[u8], scene: u32) -> Self {
        Self { takes: speech_points(ice, scene).unwrap_or_default(), ..default() }
    }

    /// Plays a nis.big line as the scene's own: it stops with the scene.
    pub(crate) fn play(&mut self, world: &World, line: (u32, u32)) -> bool {
        let played = world.get_resource::<Presenter>().and_then(|p| p.play_scene_line(line));
        if played.is_some() {
            let own = if line.0 == crate::presentation_run::SFX_POST { &mut self.sting } else { &mut self.line };
            *own = played;
        }
        played.is_some()
    }

    /// The scene went back to `at` in `take`: the lines after it play again (8267DF58).
    pub(crate) fn rewind(&mut self, take: usize, at: f32) {
        let Some(points) = self.takes.get(take) else { return };
        self.fired.retain(|&(t, i)| t != take || points.get(i).is_some_and(|p| p.at <= at));
        self.cursor = points.iter().rposition(|p| p.at <= at).map(|i| (take, i));
    }

    /// The play commands reached at `at` (normalized take time), each once per scene. A take is entered at its current
    /// segment; after that no crossed segment is left out.
    fn due(&mut self, take: usize, at: f32) -> Vec<SpeechPoint> {
        let Some(points) = self.takes.get(take) else { return Vec::new() };
        let Some(now) = points.iter().rposition(|p| p.at <= at) else { return Vec::new() };
        let from = match self.cursor {
            Some((t, last)) if t == take => last + 1,
            _ => now,
        };
        self.cursor = Some((take, now));
        let mut due = Vec::new();
        for i in from..=now {
            if points[i].command == SPEECH_PLAY && !self.fired.contains(&(take, i)) {
                self.fired.push((take, i));
                due.push(points[i]);
            }
        }
        due
    }
}

/// Plays the lines the take reached (nis_player.rs, each frame of a scene).
pub(crate) fn speak(world: &mut World, speech: &mut Speech, take: usize, at: f32) {
    let due = speech.due(take, at);
    if due.is_empty() {
        return;
    }
    let tuning = world.get_resource::<NisSpeechTuning>().cloned().unwrap_or_default();
    let (announcer, own) = world.get_resource::<LivingWorldAudio>().map_or((None, None), |a| (a.announcer_character(), a.challenge_line));
    for p in due {
        let line = resolve(&p, announcer, own, &tuning);
        let played = match line {
            Line::Nis(character, id) => speech.play(world, (character, id)),
            Line::Announcer(event) => {
                world.write_message(AnnouncerSpeechEvent { event: AnnouncerLine::Id(event), pro: None, words: Vec::new() }).is_some()
            }
            Line::Script(character, id) => match world.get_resource_mut::<crate::game_audio::WorldSpeech>() {
                Some(mut w) => crate::game_audio::speech_play(&mut w, character, id, 0) != skate_audio::world::cameraman::Route::None,
                None => false,
            },
            Line::None => false,
        };
        info!("NIS_SPEECH take {take} at {at:.3} ({}, {}) {line:?} played {played}", p.character, p.id);
    }
}

/// The scene ended, however it did.
pub(crate) fn end(world: &World, speech: &Speech) {
    let stops = world.get_resource::<NisSpeechTuning>().is_none_or(|t| t.stops_with_scene);
    let Some(presenter) = world.get_resource::<Presenter>().filter(|_| stops) else { return };
    if let Some(line) = speech.line {
        presenter.stop_line(line);
    }
    if let Some(sting) = speech.sting {
        presenter.stop_sting(sting);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(at: f32, command: u32, id: u32) -> SpeechPoint {
        SpeechPoint { at, command, character: 40, id }
    }

    fn ids(speech: &mut Speech, take: usize, at: f32) -> Vec<u32> {
        speech.due(take, at).iter().map(|p| p.id).collect()
    }

    #[test]
    fn a_line_plays_once_when_its_segment_starts() {
        let mut s = Speech { takes: vec![vec![point(0.0, 0, 0), point(0.2, 2, 5001), point(0.4, 1, 5002), point(0.6, 2, 5003), point(0.7, 2, 5004)]], ..default() };
        // A slowed scene crosses the point in many small steps.
        let mut played = Vec::new();
        for i in 0..=590 {
            played.extend(ids(&mut s, 0, i as f32 / 1000.0));
        }
        assert_eq!(played, [5001], "the queue command plays nothing");
        assert_eq!(ids(&mut s, 0, 0.9), [5003, 5004], "a long frame leaves none out");
        assert!(ids(&mut s, 0, 0.1).is_empty() && ids(&mut s, 0, 1.0).is_empty(), "back and forth plays nothing again");
    }

    #[test]
    fn a_take_entered_in_the_middle_starts_with_its_current_segment() {
        let mut s = Speech { takes: vec![vec![point(0.0, 2, 5001), point(0.5, 2, 5002)], vec![point(0.0, 2, 5003)]], ..default() };
        assert_eq!(ids(&mut s, 0, 0.6), [5002]);
        assert_eq!(ids(&mut s, 1, 0.3), [5003]);
        assert!(ids(&mut s, 0, 0.7).is_empty() && ids(&mut s, 1, 0.4).is_empty() && ids(&mut s, 9, 0.5).is_empty());
    }

    #[test]
    fn character_0_is_the_challenges_announcer() {
        let t = NisSpeechTuning::default();
        let line = |character, id, announcer| resolve(&SpeechPoint { at: 0.0, command: 2, character, id }, announcer, None, &t);
        assert_eq!(line(0, 7258, Some(36)), Line::Nis(36, 7258));
        assert_eq!(line(0, 7258, None), Line::Nis(0, 7258));
        assert_eq!(line(0, 7258, Some(104)), Line::Nis(0, 7258));
        assert_eq!(line(0, 491, Some(35)), Line::Announcer(0x6098));
        assert_eq!(line(0, 492, Some(35)), Line::None);
        assert_eq!(line(39, 910, Some(35)), Line::Script(39, 910));
        assert_eq!(line(40, 5011, Some(35)), Line::Nis(40, 5011));
        assert_eq!((line(0, 7257, Some(35)), line(40, 0, None)), (Line::None, Line::None));
        assert_eq!(resolve(&SpeechPoint { at: 0.0, command: 2, character: 0, id: 7257 }, Some(35), Some(7279), &t), Line::Nis(35, 7279));
    }

    #[test]
    fn a_scenes_line_stops_with_the_scene_and_another_line_does_not() {
        let mut world = World::new();
        let presenter = Presenter::default();
        presenter.speech.lock().unwrap().lines.insert((40, 5011), vec!["40_5011_X".into()]);
        world.insert_resource(presenter);
        let mut s = Speech { takes: vec![vec![point(0.0, 2, 5011)]], ..default() };
        let playing = |world: &World, v: Option<f32>| {
            let p = world.resource::<Presenter>();
            let mut lines = p.speech.lock().unwrap();
            if let Some(v) = v {
                lines.playing = v;
            }
            lines.playing
        };
        speak(&mut world, &mut s, 0, 0.0);
        assert!(s.line.is_some());
        playing(&world, Some(3.0));
        end(&world, &Speech { line: s.line.map(|l| l + 1), ..default() });
        assert_eq!(playing(&world, None), 3.0, "not this scene's line");
        end(&world, &s);
        assert_eq!(playing(&world, None), 0.0);
    }
}
