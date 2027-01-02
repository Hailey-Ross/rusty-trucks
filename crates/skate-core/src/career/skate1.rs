//! The first Skate's career: points on two sides, cash, and which challenges that opens
//! (docs/hails-additions/65-other-skate-games.md).
use std::collections::BTreeSet;

/// One record of the disc's `progress.sp`. Pairs are [hero, anti-hero].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: String,
    /// One of these must be finished (none named: no such rule).
    pub any_of: Vec<String>,
    pub and: Option<String>,
    pub needs: [i64; 2],
    pub gives: [i64; 2],
    pub cash: i64,
    /// Riders who skate the city once this is finished (lower case).
    pub brings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub finished: BTreeSet<String>,
    pub points: [i64; 2],
    pub cash: i64,
}

/// What finishing a challenge gave.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reward {
    pub first: bool,
    pub points: [i64; 2],
    pub cash: i64,
}

impl Progress {
    /// A named challenge without a record counts as no rule, like the original's lookup (823FABC0).
    fn allowed(&self, e: &Entry, all: &[Entry]) -> bool {
        let known = |id: &&String| all.iter().any(|o| o.id.eq_ignore_ascii_case(id));
        let done = |id: &String| self.is_finished(id);
        let mut any = e.any_of.iter().filter(known).peekable();
        let and = e.and.as_ref().filter(known);
        (any.peek().is_none() || any.any(done)) && and.is_none_or(done)
    }

    pub fn is_finished(&self, id: &str) -> bool {
        self.finished.contains(&id.to_ascii_lowercase())
    }

    /// The story challenges open now and not finished yet, in the disc's order (823F9FB0).
    pub fn open<'a>(&'a self, all: &'a [Entry]) -> impl Iterator<Item = &'a Entry> {
        all.iter().filter(move |e| {
            !self.is_finished(&e.id) && self.points[0] >= e.needs[0] && self.points[1] >= e.needs[1] && self.allowed(e, all)
        })
    }

    pub fn riders<'a>(&'a self, all: &'a [Entry]) -> impl Iterator<Item = &'a String> {
        all.iter().filter(|e| self.is_finished(&e.id)).flat_map(|e| &e.brings)
    }

    /// Cash comes with every win, points only with the first (823F8F38, 823F8C38).
    pub fn finish(&mut self, id: &str, all: &[Entry]) -> Option<Reward> {
        let e = all.iter().find(|e| e.id.eq_ignore_ascii_case(id))?;
        let first = self.finished.insert(e.id.to_ascii_lowercase());
        self.cash += e.cash;
        if first {
            self.points[0] += e.gives[0];
            self.points[1] += e.gives[1];
        }
        Some(Reward { first, points: if first { e.gives } else { [0; 2] }, cash: e.cash })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, any_of: &[&str], and: Option<&str>, needs: [i64; 2], gives: [i64; 2]) -> Entry {
        Entry { id: id.into(), any_of: any_of.iter().map(|s| s.to_string()).collect(), and: and.map(Into::into), needs, gives, cash: 50, brings: vec![] }
    }

    fn open(p: &Progress, all: &[Entry]) -> Vec<String> {
        p.open(all).map(|e| e.id.clone()).collect()
    }

    #[test]
    fn points_and_earlier_wins_open_challenges() {
        let all = [
            entry("lesson", &[], None, [0, 0], [0, 0]),
            entry("film", &["Lesson"], None, [0, 0], [5, 0]),
            entry("photo", &[], None, [5, 0], [5, 0]),
            entry("dark", &[], None, [0, 5], [0, 5]),
            entry("games", &["photo", "dark"], Some("film"), [0, 0], [0, 0]),
            entry("odd", &["not_on_the_disc"], None, [0, 0], [0, 0]),
        ];
        let mut p = Progress::default();
        assert_eq!(open(&p, &all), ["lesson", "odd"]);
        p.finish("lesson", &all);
        assert_eq!(open(&p, &all), ["film", "odd"]);
        p.finish("FILM", &all);
        assert_eq!(open(&p, &all), ["photo", "odd"], "five points open the photo");
        p.finish("photo", &all);
        assert_eq!(open(&p, &all), ["games", "odd"], "either side opens the games once the film is done");
    }

    #[test]
    fn points_come_once_and_cash_every_time() {
        let all = [entry("a", &[], None, [0, 0], [5, 2])];
        let mut p = Progress::default();
        assert_eq!(p.finish("a", &all), Some(Reward { first: true, points: [5, 2], cash: 50 }));
        assert_eq!(p.finish("a", &all), Some(Reward { first: false, points: [0, 0], cash: 50 }));
        assert_eq!((p.points, p.cash), ([5, 2], 100));
        assert_eq!(p.finish("b", &all), None);
    }
}
