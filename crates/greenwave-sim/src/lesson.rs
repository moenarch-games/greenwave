//! Lessons: small places made for one idea each. A lesson is a district like any other with a goal
//! of its own, passed when the same people lose so much less, and by nothing else. The words are
//! the client's.

use std::sync::Arc;

use serde::Deserialize;

use crate::demand::{Demand, Hour};
use crate::plan::District;
use crate::scenario::Goal;
use crate::sketch::Sketch;

/// A lesson that comes with the game.
#[derive(Clone, Copy, Debug)]
pub struct Lesson {
    /// What saves and progress call it.
    pub id: &'static str,
    file: &'static str,
}

/// In the order they are taught.
pub const LESSONS: [Lesson; 7] = [
    lesson("stop", include_str!("../lessons/stop.json")),
    lesson("bend", include_str!("../lessons/bend.json")),
    lesson("first", include_str!("../lessons/first.json")),
    lesson("count", include_str!("../lessons/count.json")),
    lesson("wave", include_str!("../lessons/wave.json")),
    lesson("night", include_str!("../lessons/night.json")),
    lesson("full", include_str!("../lessons/full.json")),
];

const fn lesson(id: &'static str, file: &'static str) -> Lesson {
    Lesson { id, file }
}

/// The file of a lesson.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    pub hour: Hour,
    /// Minutes in which people set out, and after which the lesson is judged.
    pub minutes: u64,
    pub judged: u64,
    pub goal: Goal,
    pub place: Sketch,
}

impl Lesson {
    /// A lesson that is not in the game yet, to try it out.
    #[must_use]
    pub const fn draft(id: &'static str, file: &'static str) -> Self {
        lesson(id, file)
    }

    #[must_use]
    pub fn find(id: &str) -> Option<&'static Self> {
        LESSONS.iter().find(|lesson| lesson.id == id)
    }

    /// # Panics
    ///
    /// If the file is wrong, which a test rules out.
    #[must_use]
    pub fn book(&self) -> Book {
        serde_json::from_str(self.file).unwrap_or_else(|why| panic!("lesson {}: {why}", self.id))
    }

    /// # Panics
    ///
    /// If the place cannot be opened, which a test rules out.
    #[must_use]
    pub fn open(&self) -> Arc<District> {
        let place = self.book().place.open();
        Arc::new(place.unwrap_or_else(|why| panic!("lesson {}: {why}", self.id)))
    }

    #[must_use]
    pub fn goal(&self) -> Goal {
        self.book().goal
    }

    #[must_use]
    pub fn demand(&self, district: &District, seed: u64) -> Arc<Demand> {
        let book = self.book();
        Arc::new(Demand::streams(
            district,
            &book.place,
            book.hour,
            [book.minutes * 60, book.judged * 60],
            seed,
        ))
    }
}
