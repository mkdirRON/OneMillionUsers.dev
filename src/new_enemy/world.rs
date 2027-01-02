//! The company in The New Enemy: who is in what, what keeps changing, and what
//! its people ask.

use std::fmt;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher, Hash};

use reqwest::Method;

use crate::load::MAX_LAG;
use crate::probe::TIME_LIMIT;

/// How many groups are inside each other, counting the outer one. One more can
/// join at the bottom, which makes 10: the most that the API contract allows.
pub const LEVELS: u32 = 9;

/// One request in this many is a change. The rest are checks.
const CHANGE_EVERY: u64 = 20;

/// How many people in each group never leave it.
const REGULARS: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Thing {
    Person(u32),
    Group(u32),
    Folder(u32),
    File(u32),
}
use Thing::{File, Folder, Group, Person};

/// One thing inside another: a member of a group, a viewer of a folder, or a
/// file in a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Link {
    pub thing: Thing,
    pub holder: Thing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Change {
    Add(Link),
    Remove(Link),
    /// Putting a file in one folder takes it out of the other.
    Move {
        file: Thing,
        from: Thing,
        to: Thing,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Change(Change),
    /// Can this person see this file?
    Check {
        person: Thing,
        file: Thing,
    },
}

pub struct World {
    /// Puts everything in its place before the traffic starts.
    pub start: Vec<Change>,
    stories: Vec<Story>,
    levels: u32,
    groups: u32,
}

/// Two changes that undo each other, and a check whose answer depends on them.
struct Story {
    changes: [Change; 2],
    person: Thing,
    file: Thing,
}

impl World {
    /// Builds a company with this many levels of groups. It needs at least two.
    pub fn new(levels: u32) -> World {
        let groups = 2_u32.pow(levels) - 1;
        let mut start = Vec::new();
        let mut stories = Vec::new();

        for g in 0..groups {
            let (group, folder, file) = (Group(g), Folder(g), File(g));
            let nth_person = |i| Person(i * groups + g);

            // This part never changes. Each group can see its own folder, and
            // is inside another group, so its people can also see the folders
            // of every group above it.
            start.extend((0..REGULARS).map(|i| add(nth_person(i), group)));
            start.extend([add(group, folder), add(file, folder)]);
            if g > 0 {
                start.push(add(group, Group(above(g, 1))));
            }

            // This part does. The team has two ways into the folder, so losing
            // one doesn't always mean that its member loses access.
            let newcomer = nth_person(REGULARS);
            let guest = nth_person(REGULARS + 1);
            let member = nth_person(REGULARS + 2);
            let team = Group(groups + g);
            start.push(add(member, team));
            let file_above = File(above(g, pick((g, "above"), levels)));
            // What joins where, who notices, and on which file.
            let switches = [
                (newcomer, group, newcomer, file_above),
                (team, group, member, file_above),
                (guest, folder, guest, file),
                (team, folder, member, file),
            ];
            for (i, (thing, holder, person, file)) in (0..).zip(switches) {
                let link = Link { thing, holder };
                let mut changes = [Change::Add(link), Change::Remove(link)];
                // Half of them start with the removal, so the company doesn't
                // grow or shrink over time.
                changes.rotate_left((g + i) as usize % 2);
                stories.push(Story {
                    changes,
                    person,
                    file,
                });
            }

            let (report, next) = (File(groups + g), Folder((g + 1) % groups));
            stories.push(Story {
                changes: [(folder, next), (next, folder)].map(|(from, to)| Change::Move {
                    file: report,
                    from,
                    to,
                }),
                person: nth_person(0),
                file: report,
            });
        }

        // A story starts the way its second change leaves it. We send even the
        // removals, so a system that is still full from the last run will do.
        start.extend(stories.iter().map(|story| story.changes[1]));
        // Shuffled, so that changes happen all over the company.
        stories.sort_by_cached_key(|story| pick(story.changes, u32::MAX));
        World {
            start,
            stories,
            levels,
            groups,
        }
    }

    /// The most requests a second we can send without ever changing the same
    /// link twice at once. A change can take a second, and go out a bit late.
    pub fn top_rate(&self) -> u32 {
        let round = self.stories.len() as u64 * CHANGE_EVERY;
        (round as f64 / (MAX_LAG + TIME_LIMIT).as_secs_f64()) as u32
    }

    /// Request number `n` in a run with `rate` requests a second. It's always
    /// the same one, so every entry faces the same traffic.
    pub fn request(&self, n: u64, rate: u32) -> Request {
        let latest = n / CHANGE_EVERY;
        if n.is_multiple_of(CHANGE_EVERY) {
            let round = latest / self.stories.len() as u64;
            return Request::Change(self.story(latest).changes[round as usize % 2]);
        }

        let someone = pick((n, "person"), REGULARS * self.groups);
        let (person, file) = match pick((n, "kind"), 4) {
            // Somebody whose access changed in the last second hits refresh.
            0 => {
                let recent = (u64::from(rate) / CHANGE_EVERY).min(latest) as u32 + 1;
                let story = self.story(latest - u64::from(pick((n, "change"), recent)));
                (story.person, story.file)
            }
            // One file has gone viral. Everyone can see it.
            1 => (Person(someone), File(0)),
            // Somebody opens a file from a group they're in.
            2 => {
                let levels = pick((n, "above"), self.levels);
                (Person(someone), File(above(someone % self.groups, levels)))
            }
            // Somebody tries any file at all, and can rarely see it.
            _ => (Person(someone), File(pick((n, "file"), 2 * self.groups))),
        };
        Request::Check { person, file }
    }

    /// The story that change number `n` belongs to. They take turns.
    fn story(&self, n: u64) -> &Story {
        &self.stories[n as usize % self.stories.len()]
    }
}

fn add(thing: Thing, holder: Thing) -> Change {
    Change::Add(Link { thing, holder })
}

/// The group this many levels above `group`, or the top one.
fn above(mut group: u32, levels: u32) -> u32 {
    for _ in 0..levels {
        group = group.saturating_sub(1) / 2;
    }
    group
}

/// Picks a number below `limit`. It looks random, but the same `reason` always
/// gives the same number.
// shortcut: a new version of Rust may pick other numbers. Use a hash of our own
// before we compare runs from different builds of the simulator.
pub fn pick(reason: impl Hash, limit: u32) -> u32 {
    let random = BuildHasherDefault::<DefaultHasher>::new().hash_one(reason);
    (random % u64::from(limit)) as u32
}

impl Change {
    /// The links that this puts in place (`true`) or takes away (`false`).
    pub fn effects(&self) -> Vec<(Link, bool)> {
        match *self {
            Change::Add(link) => vec![(link, true)],
            Change::Remove(link) => vec![(link, false)],
            Change::Move { file, from, to } => [(from, false), (to, true)]
                .map(|(holder, on)| {
                    (
                        Link {
                            thing: file,
                            holder,
                        },
                        on,
                    )
                })
                .to_vec(),
        }
    }
}

impl Request {
    /// The method and path, as the API contract describes them.
    pub fn parts(&self) -> (Method, String) {
        match *self {
            Request::Change(Change::Add(link)) => (Method::PUT, link.to_string()),
            Request::Change(Change::Remove(link)) => (Method::DELETE, link.to_string()),
            Request::Change(Change::Move { file, to, .. }) => {
                let place = Link {
                    thing: file,
                    holder: to,
                };
                (Method::PUT, place.to_string())
            }
            Request::Check { person, file } => {
                (Method::GET, format!("/check?person={person}&file={file}"))
            }
        }
    }
}

/// The path of a link.
impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Link { thing, holder } = self;
        match holder {
            Group(_) => write!(f, "/groups/{holder}/members/")?,
            _ if matches!(thing, File(_)) => write!(f, "/folders/{holder}/files/")?,
            _ => write!(f, "/folders/{holder}/viewers/")?,
        }
        match thing {
            Person(_) => write!(f, "person:{thing}"),
            Group(_) => write!(f, "group:{thing}"),
            _ => write!(f, "{thing}"),
        }
    }
}

impl fmt::Display for Thing {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Person(n) => write!(f, "person-{n}"),
            Group(n) => write!(f, "group-{n}"),
            Folder(n) => write!(f, "folder-{n}"),
            File(n) => write!(f, "file-{n}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;

    /// The audit relies on these promises. If we broke one, it would blame the
    /// system for our mistake.
    #[test]
    fn the_traffic_keeps_the_promises_in_the_api_contract() {
        let (world, twin) = (World::new(LEVELS), World::new(LEVELS));
        let rate = world.top_rate();
        let mut links = HashSet::new();
        for (link, on) in world.start.iter().flat_map(Change::effects) {
            if on {
                links.insert(link);
            }
        }
        let mut ever = links.clone();
        let mut last_changed = HashMap::new();

        for n in (0..3 * world.stories.len() as u64).map(|change| change * CHANGE_EVERY) {
            assert_eq!(world.request(n + 1, rate), twin.request(n + 1, rate));
            let Request::Change(change) = world.request(n, rate) else {
                panic!("request {n} should be a change");
            };
            for (link, on) in change.effects() {
                let changed = if on {
                    links.insert(link)
                } else {
                    links.remove(&link)
                };
                assert!(changed, "{change:?} changes nothing");
                ever.insert(link);

                let before = last_changed.insert(link, n);
                let apart = before.map(|before| (n - before) as f64 / f64::from(rate));
                assert!(
                    apart.is_none_or(|seconds| seconds >= 1.05),
                    "{link:?} changes twice in {apart:?} s"
                );
            }
        }

        // Also proves that no group is ever inside itself, or this never ends.
        fn depth(group: Thing, links: &HashSet<Link>) -> u32 {
            let parents = links.iter().filter(|link| link.thing == group);
            let groups = parents.filter(|link| matches!(link.holder, Group(_)));
            1 + groups
                .map(|link| depth(link.holder, links))
                .max()
                .unwrap_or(0)
        }
        // The last group is the team that joins the last of the lowest groups.
        assert_eq!(depth(Group(2 * world.groups - 1), &ever), 10);
    }
}
