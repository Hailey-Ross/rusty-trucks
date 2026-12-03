//! The Skate 101 lesson card (template 37 Challenge101, `tutorials/skate101`, FE 30; research b866 §3, b1076):
//! `Notifications101.Show101(title, description)` (827D0040) stores the texts and pushes FE 30; the movie shows the
//! description (`Mission.GetChallenge101DescriptionString`) under "Coach Frank Says..."; A closes it and the waiting
//! graph gets `hudcomplete`. Mods reach it through the career graphs' `show_101` op (their own text ids).

use bevy::prelude::*;
use std::collections::VecDeque;

/// Template name of the card (menu tables).
pub(crate) const TEMPLATE: &str = "Challenge101";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Card {
    pub title: String,
    pub description: String,
}

#[derive(Resource, Default, Debug)]
pub(crate) struct LessonCards {
    /// Cards to show, oldest first; the front one is the one up.
    pub queue: VecDeque<Card>,
    /// Cards closed since the career last looked (each answers one `hudcomplete`).
    pub closed: u32,
}

impl LessonCards {
    pub(crate) fn shown(&self) -> Option<&Card> {
        self.queue.front()
    }

    /// The front card closes (A, or no card movie in the install).
    pub(crate) fn close(&mut self) {
        if self.queue.pop_front().is_some() {
            self.closed += 1;
        }
    }

    pub(crate) fn take_closed(&mut self) -> u32 {
        std::mem::take(&mut self.closed)
    }
}

/// The movie's natives while a card is up (825BE350 / 825BE320 return the stored texts).
pub(crate) fn natives(card: &Card, object: &str, method: &str) -> Option<crate::apt_vm::Value> {
    match (object, method) {
        ("Mission", "GetChallenge101TitleString") => Some(crate::apt_vm::Value::Text(card.title.clone())),
        ("Mission", "GetChallenge101DescriptionString") => Some(crate::apt_vm::Value::Text(card.description.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(n: &str) -> Card {
        Card { title: format!("ID_{n}_101_TITLE"), description: format!("ID_{n}_101_DESCRIPTION") }
    }

    #[test]
    fn cards_show_in_order_and_each_close_answers_once() {
        let mut cards = LessonCards::default();
        cards.queue.extend([card("A"), card("B")]);
        assert_eq!(cards.shown(), Some(&card("A")));
        cards.close();
        assert_eq!(cards.shown(), Some(&card("B")));
        cards.close();
        cards.close();
        assert_eq!(cards.take_closed(), 2, "closing with nothing up answers nothing");
        assert_eq!(cards.take_closed(), 0);
    }

    #[test]
    fn natives_answer_the_shown_texts() {
        let c = card("TUT_SKSC_01");
        assert!(matches!(natives(&c, "Mission", "GetChallenge101DescriptionString"),
            Some(crate::apt_vm::Value::Text(t)) if t == "ID_TUT_SKSC_01_101_DESCRIPTION"));
        assert!(natives(&c, "Mission", "Other").is_none());
    }
}
