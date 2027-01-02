//! Goes through the log after a run and finds the wrong answers.

use std::collections::HashMap;
use std::time::Instant;

use super::world::{Request, Thing};

/// One request and what came of it.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub request: Request,
    /// The number of the server that got it.
    pub server: usize,
    pub sent: Instant,
    /// When we had the whole answer, or gave up.
    pub ended: Instant,
    /// `None` if the request failed.
    pub answer: Option<Answer>,
}

/// The answers that the API contract allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Done,
    Allowed(bool),
}

/// The wrong answers that a system gave.
#[derive(Debug)]
pub struct Mistakes {
    /// The check that got the first wrong answer.
    pub first: Entry,
    /// The change that made that answer wrong, or `None` if it was never right.
    pub missed: Option<Entry>,
    /// How many people were let in after losing access.
    pub leaks: usize,
    /// How many people were refused after getting access.
    pub lockouts: usize,
}

/// Everything that happened to each link: the thing, then what it's in.
type History = HashMap<Thing, HashMap<Thing, Vec<Turn>>>;

/// One change to one link.
struct Turn {
    on: bool,
    sent: Instant,
    /// When it was certain that this had happened, if it ever was.
    settled: Option<Instant>,
}

/// Looks for answers that were wrong however you look at them. Returns `None`
/// if there are none.
///
/// A check must reflect every change that was confirmed before it was sent.
/// Changes that overlap with it may or may not show.
pub fn audit(mut log: Vec<Entry>) -> Option<Mistakes> {
    log.sort_by_key(|entry| entry.ended);
    let history = history(&log);

    let wrong = log
        .iter()
        .enumerate()
        .filter(|(_, entry)| !right(entry, &history, entry.sent));
    let wrong: Vec<_> = wrong.collect();
    let (i, first) = *wrong.first()?;
    // The last change before which that answer was still right.
    let missed = log[..i].iter().rfind(|change| {
        change.answer == Some(Answer::Done) && right(first, &history, change.ended)
    });
    let leaks = wrong
        .iter()
        .filter(|(_, entry)| entry.answer == Some(Answer::Allowed(true)))
        .count();
    Some(Mistakes {
        first: *first,
        missed: missed.copied(),
        leaks,
        lockouts: wrong.len() - leaks,
    })
}

fn history(log: &[Entry]) -> History {
    let mut history = History::new();
    for entry in log {
        let Request::Change(change) = entry.request else {
            continue;
        };
        for (link, on) in change.effects() {
            let holders = history.entry(link.thing).or_default();
            let turns = holders.entry(link.holder).or_default();
            // A late copy of a failed change can still arrive and undo a newer
            // one, so after a failure nothing about this link is certain again.
            let certain = turns.last().is_none_or(|last| last.settled.is_some());
            turns.push(Turn {
                on,
                sent: entry.sent,
                settled: (certain && entry.answer.is_some()).then_some(entry.ended),
            });
        }
    }
    history
}

/// Whether an answer was right at any moment from `from` until we had it.
/// Requests without an answer can't be wrong.
fn right(entry: &Entry, history: &History, from: Instant) -> bool {
    let Request::Check { person, file } = entry.request else {
        return true;
    };
    let could_be = |on, turns: &[Turn]| could_be(on, turns, from, entry.ended);
    match entry.answer {
        Some(Answer::Allowed(true)) => way_in(person, file, history, |turns| could_be(true, turns)),
        Some(Answer::Allowed(false)) => {
            !way_in(person, file, history, |turns| !could_be(false, turns))
        }
        _ => true,
    }
}

/// Whether a person can get to a file through links that are `open`.
fn way_in(person: Thing, file: Thing, history: &History, open: impl Fn(&[Turn]) -> bool) -> bool {
    let holders = |thing| {
        let links = history.get(&thing).into_iter().flatten();
        links
            .filter(|(_, turns)| open(turns))
            .map(|(holder, _)| *holder)
    };
    let folders: Vec<_> = holders(file).collect();
    let mut inside = vec![person];
    while let Some(thing) = inside.pop() {
        if folders.contains(&thing) {
            return true;
        }
        inside.extend(holders(thing));
    }
    false
}

/// Whether a link could have been in place (`on`) or absent (`!on`) at any
/// moment between `from` and `until`.
fn could_be(on: bool, turns: &[Turn], from: Instant, until: Instant) -> bool {
    for turn in turns.iter().rev().filter(|turn| turn.sent <= until) {
        if turn.on == on {
            return true;
        }
        // Anything older was over before we started looking.
        if turn.settled.is_some_and(|settled| settled < from) {
            return false;
        }
    }
    // Nothing is in place until somebody puts it there.
    !on
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::world::{Change, Link};
    use super::*;
    use Thing::{File, Folder, Group, Person};

    const BOB: Thing = Person(1);
    const ALICE: Thing = Person(2);
    const LEADS: Thing = Group(1);
    const MANAGERS: Thing = Group(2);
    const LEADERSHIP: Thing = Folder(1);
    const ARCHIVE: Thing = Folder(2);
    const LAYOFFS: Thing = File(1);

    const YES: Option<Answer> = Some(Answer::Allowed(true));
    const NO: Option<Answer> = Some(Answer::Allowed(false));
    const DONE: Option<Answer> = Some(Answer::Done);
    const FAILED: Option<Answer> = None;

    /// When it was sent, when it ended (both in ms), what we asked and the answer.
    type Line = (u64, u64, Request, Option<Answer>);

    #[test]
    fn a_confirmed_change_must_show() {
        let removal = (10, 20, remove(BOB, LEADS), DONE);

        assert_eq!(says(&[removal, (5, 9, can_see(BOB), YES)]), "fine");
        assert_eq!(says(&[removal, (5, 9, can_see(BOB), NO)]), "lockout");
        assert_eq!(says(&[removal, (21, 30, can_see(BOB), YES)]), "leak");
        assert_eq!(says(&[removal, (21, 30, can_see(BOB), NO)]), "fine");
    }

    #[test]
    fn a_change_may_or_may_not_show_while_it_happens() {
        let removal = (10, 20, remove(BOB, LEADS), DONE);

        for (sent, ended) in [(5, 15), (12, 18), (15, 30), (5, 30)] {
            for answer in [YES, NO] {
                assert_eq!(
                    says(&[removal, (sent, ended, can_see(BOB), answer)]),
                    "fine"
                );
            }
        }
    }

    #[test]
    fn nothing_is_certain_about_a_link_after_a_failed_change() {
        let changes = [
            (10, 20, remove(BOB, LEADS), FAILED),
            (30, 40, add(BOB, LEADS), DONE),
            (50, 60, remove(BOB, LEADS), DONE),
        ];
        let after = |line| says(&[&changes[..], &[line]].concat());

        for (sent, ended) in [(25, 28), (45, 48), (65, 68)] {
            for answer in [YES, NO] {
                assert_eq!(after((sent, ended, can_see(BOB), answer)), "fine");
            }
        }
        // It doesn't excuse what came before, or anyone else.
        assert_eq!(after((5, 9, can_see(BOB), NO)), "lockout");
        assert_eq!(after((65, 68, can_see(ALICE), YES)), "leak");
    }

    #[test]
    fn a_second_way_in_still_counts() {
        let changes = [
            (2, 5, add(BOB, LEADERSHIP), DONE),
            (10, 20, remove(BOB, LEADS), DONE),
        ];
        let after = |line| says(&[&changes[..], &[line]].concat());

        // The removal never mattered, so not even overlapping with it is an excuse.
        for (sent, ended) in [(12, 18), (21, 30)] {
            assert_eq!(after((sent, ended, can_see(BOB), YES)), "fine");
            assert_eq!(after((sent, ended, can_see(BOB), NO)), "lockout");
        }
    }

    #[test]
    fn a_file_leaves_its_old_folder_when_it_moves() {
        let changes = [
            (2, 5, add(ALICE, ARCHIVE), DONE),
            (
                10,
                20,
                Request::Change(Change::Move {
                    file: LAYOFFS,
                    from: LEADERSHIP,
                    to: ARCHIVE,
                }),
                DONE,
            ),
        ];
        let after = |line| says(&[&changes[..], &[line]].concat());

        assert_eq!(after((6, 9, can_see(ALICE), YES)), "leak");
        assert_eq!(after((21, 30, can_see(ALICE), NO)), "lockout");
        assert_eq!(after((21, 30, can_see(BOB), YES)), "leak");
    }

    #[test]
    fn names_the_change_that_the_answer_missed() {
        let removal = (30, 40, remove(MANAGERS, LEADERSHIP), DONE);
        let missed = |lines: &[Line]| mistakes(lines).unwrap().missed.map(|entry| entry.request);

        let lines = [
            (10, 20, remove(ALICE, LEADS), DONE),
            removal,
            (50, 60, add(ALICE, LEADS), DONE),
            (70, 80, can_see(BOB), YES),
        ];
        assert_eq!(missed(&lines), Some(removal.2));
        // Alice never had any access to lose.
        assert_eq!(missed(&[(10, 20, can_see(ALICE), YES)]), None);
    }

    fn add(thing: Thing, holder: Thing) -> Request {
        Request::Change(Change::Add(Link { thing, holder }))
    }

    fn remove(thing: Thing, holder: Thing) -> Request {
        Request::Change(Change::Remove(Link { thing, holder }))
    }

    fn can_see(person: Thing) -> Request {
        let file = LAYOFFS;
        Request::Check { person, file }
    }

    fn says(lines: &[Line]) -> &'static str {
        match mistakes(lines) {
            None => "fine",
            Some(mistakes) if mistakes.leaks > 0 => "leak",
            Some(_) => "lockout",
        }
    }

    /// Audits these lines, in a company where Bob is a lead, leads are
    /// managers, and managers can see the folder with the layoffs list.
    fn mistakes(lines: &[Line]) -> Option<Mistakes> {
        let start = [
            (0, 1, add(BOB, LEADS), DONE),
            (0, 1, add(LEADS, MANAGERS), DONE),
            (0, 1, add(MANAGERS, LEADERSHIP), DONE),
            (0, 1, add(LAYOFFS, LEADERSHIP), DONE),
        ];
        let zero = Instant::now();
        let at = |ms| zero + Duration::from_millis(ms);
        // The log comes in no particular order.
        let log = lines.iter().chain(&start);
        audit(
            log.map(|&(sent, ended, request, answer)| Entry {
                request,
                server: 0,
                sent: at(sent),
                ended: at(ended),
                answer,
            })
            .collect(),
        )
    }
}
