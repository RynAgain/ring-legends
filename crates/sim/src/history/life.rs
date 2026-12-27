//! One person's life as a list of steps: their birth, homes, battles and
//! children, the records of the world's history that name them, and their
//! death. Nothing is stored for it beyond what history and the register
//! already keep; this only joins them in order of year.

use super::*;
use crate::known::Known;
use crate::people::Gone;

/// A step of a life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<'a> {
    Born {
        year: i32,
        at: Home,
    },
    /// A move or a battle the history keeps for single lives.
    Done(Trace),
    Child {
        year: i32,
        child: PersonId,
    },
    /// A record of the world's history that names them.
    Record(&'a Entry),
    Died {
        year: i32,
        age: i32,
        cause: Option<DeathCause>,
        at: Home,
    },
    /// A child who never came back.
    Taken {
        year: i32,
    },
}

impl Step<'_> {
    pub fn year(&self) -> i32 {
        match *self {
            Step::Born { year, .. }
            | Step::Child { year, .. }
            | Step::Died { year, .. }
            | Step::Taken { year } => year,
            Step::Done(t) => t.year,
            Step::Record(e) => e.year,
        }
    }

    /// Where a step falls among the steps of its year: a life begins before
    /// anything else of that year and ends after it.
    fn rank(&self) -> u8 {
        match self {
            Step::Born { .. } => 0,
            Step::Died { .. } | Step::Taken { .. } => 2,
            _ => 1,
        }
    }

    /// The places, people and works a step names.
    pub fn subjects(&self) -> Vec<Subject> {
        let home = |h: Home| match h {
            Home::Town(t) => vec![Subject::Place(t)],
            Home::Colony => vec![Subject::Colony],
            Home::Road => Vec::new(),
        };
        match *self {
            Step::Born { at, .. } | Step::Died { at, .. } => home(at),
            Step::Done(Trace {
                what: Mark::Moved { from, to },
                ..
            }) => [home(from), home(to)].concat(),
            Step::Done(Trace {
                what: Mark::Fought {
                    attacker, defender, ..
                },
                ..
            }) => vec![Subject::Place(attacker), Subject::Place(defender)],
            Step::Child { child, .. } => vec![Subject::Person(child)],
            Step::Record(e) => e.what.subjects(),
            Step::Taken { .. } => Vec::new(),
        }
    }

    /// Whether the viewer is told of the step: a record by what it names,
    /// the rest unless they name a place the viewer has not heard of.
    pub fn seen_by(&self, known: &Known) -> bool {
        match self {
            Step::Record(e) => known.sees(e),
            _ => self.subjects().iter().all(|s| match *s {
                Subject::Place(p) => known.place(p),
                _ => true,
            }),
        }
    }

    /// The step as a sentence of `who`'s life, in pieces so names can be
    /// clicked.
    pub fn sentence(&self, names: &Names, who: PersonId) -> Vec<Seg> {
        let line = Line(Vec::new()).text(format!("Year {}:", self.year()));
        match *self {
            Step::Record(e) => return e.sentence(names),
            Step::Born { at, .. } => {
                let p = names.person(who);
                let line = line.person(names, who, None).text("was born").at(names, at);
                let line = match p.mother {
                    Some(m) => line.text("to").person(names, m, None),
                    None => line,
                };
                match p.father {
                    Some(f) => line
                        .text(if p.mother.is_some() { "and" } else { "to" })
                        .person(names, f, None),
                    None => line,
                }
                .text(".")
            }
            Step::Done(Trace {
                what: Mark::Moved { from, to },
                ..
            }) => {
                let line = line.person(names, who, None);
                match (from, to) {
                    (_, Home::Road) => line.text("took to the road"),
                    (_, Home::Colony) => line.text("joined the").link("colony", Subject::Colony),
                    (Home::Town(a), Home::Town(b)) => line
                        .text("moved from")
                        .place(names, a)
                        .text("to")
                        .place(names, b),
                    (Home::Colony, Home::Town(b)) => {
                        line.text("left the colony for").place(names, b)
                    }
                    (Home::Road, Home::Town(b)) => line.text("settled in").place(names, b),
                }
                .text(".")
            }
            Step::Done(Trace {
                what:
                    Mark::Fought {
                        attacker,
                        defender,
                        attacked,
                        won,
                        fell,
                        led,
                    },
                ..
            }) => {
                let line =
                    line.person(names, who, None)
                        .text(if led { "led the host" } else { "fought" });
                let line = if attacked {
                    line.text("in the attack from")
                        .place(names, attacker)
                        .text("on")
                        .place(names, defender)
                } else {
                    line.text("in the defence of")
                        .place(names, defender)
                        .text("against")
                        .place(names, attacker)
                };
                line.text(match (won, fell) {
                    (true, true) => "and fell on the winning side.",
                    (true, false) => "and won the day.",
                    (false, true) => "and fell on the losing side.",
                    (false, false) => "and lost the day.",
                })
            }
            Step::Child { child, .. } => {
                let son = names.person(child).sex == Sex::Male;
                line.person(names, who, None)
                    .text(match (names.people.ear_of(who, child), son) {
                        (None, true) => "had a son named",
                        (None, false) => "had a daughter named",
                        (Some(1), true) => "gave an ear for a son named",
                        (Some(1), false) => "gave an ear for a daughter named",
                        (Some(_), true) => "gave the last ear for a son named",
                        (Some(_), false) => "gave the last ear for a daughter named",
                    })
                    .person(names, child, None)
                    .text(".")
            }
            Step::Died { age, cause, at, .. } => {
                let line = line.person(names, who, None);
                let line = match cause {
                    Some(c) => cause_phrase(line, names, c),
                    None => line.text("died"),
                };
                let line = line.text(format!("at the age of {age}"));
                match cause {
                    Some(DeathCause::Colony(_)) => line,
                    _ => line.at(names, at),
                }
                .text(".")
            }
            Step::Taken { .. } => line
                .person(names, who, None)
                .text("was spirited away as a child."),
        }
        .0
    }
}

impl Line {
    fn at(self, names: &Names, home: Home) -> Line {
        match home {
            Home::Town(t) => self.text("in").place(names, t),
            Home::Colony => self.text("in the").link("colony", Subject::Colony),
            Home::Road => self.text("on the road"),
        }
    }
}

/// `who`'s life, oldest step first.
pub fn life_of<'a>(names: &'a Names, who: PersonId) -> Vec<Step<'a>> {
    let p = names.person(who);
    let history = &names.people.history;
    let born_at = history
        .traces_of(who)
        .find_map(|t| match t.what {
            Mark::Moved { from, .. } => Some(from),
            Mark::Fought { .. } => None,
        })
        .unwrap_or(p.home);
    let mut steps = vec![Step::Born {
        year: p.born,
        at: born_at,
    }];
    steps.extend(history.traces_of(who).copied().map(Step::Done));
    steps.extend(names.people.children(who).map(|child| Step::Child {
        year: names.person(child).born,
        child,
    }));
    steps.extend(
        history
            .about(Subject::Person(who), |q| names.faction_of(q))
            .into_iter()
            .filter(|e| match e.what {
                Happened::Died { person, .. } => person != who,
                Happened::Battle { .. } => false,
                _ => true,
            })
            .map(Step::Record),
    );
    if let Some((year, how)) = p.gone {
        steps.push(match how {
            Gone::Died => Step::Died {
                year,
                age: p.age(year),
                cause: p.cause,
                at: p.home,
            },
            Gone::SpiritedAway => Step::Taken { year },
        });
    }
    steps.sort_by_key(|s| (s.year(), s.rank()));
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_life_begins_before_and_ends_after_what_else_happened_that_year() {
        let born = Step::Born {
            year: 5,
            at: Home::Road,
        };
        let died = Step::Died {
            year: 5,
            age: 1,
            cause: None,
            at: Home::Road,
        };
        let mid = Step::Child { year: 5, child: 1 };
        assert_eq!((born.rank(), mid.rank(), died.rank()), (0, 1, 2));
        assert_eq!(Step::Taken { year: 5 }.rank(), 2);
    }
}
