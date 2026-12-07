//! The go/no-go scorecard: a few honest questions before the writing starts.
//! Grant professionals score an opportunity before committing weeks to it;
//! these questions follow the usual ones (see docs/SOURCES.md).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One question of the scorecard.
pub struct Criterion {
    pub key: &'static str,
    pub question: &'static str,
    pub help: &'static str,
    /// A "no" here ends it, whatever the rest says.
    pub gate: bool,
}

pub const CRITERIA: [Criterion; 8] = [
    Criterion {
        key: "eligible",
        question: "Are we eligible?",
        help: "Organization type, location, size and registrations, as the guidelines say. For federal money that includes an active SAM.gov registration.",
        gate: true,
    },
    Criterion {
        key: "mission",
        question: "Does it fit our mission and plans?",
        help: "Money that pulls a program away from the mission costs more than it brings.",
        gate: false,
    },
    Criterion {
        key: "program",
        question: "Do we have, or can we run, what it pays for?",
        help: "Staff, partners and a plan that would work even if the funder asked tomorrow.",
        gate: false,
    },
    Criterion {
        key: "time",
        question: "Can we write a strong application by the deadline?",
        help: "Count the attachments, letters and sign-offs, not just the narrative.",
        gate: false,
    },
    Criterion {
        key: "capacity",
        question: "Can we manage it if we win?",
        help: "Reporting, tracking time and costs, audits, any match or cost share.",
        gate: false,
    },
    Criterion {
        key: "worth",
        question: "Is the amount worth the effort?",
        help: "Weigh the award against the hours to write it and the hours to report on it.",
        gate: false,
    },
    Criterion {
        key: "odds",
        question: "Do we have a real chance?",
        help: "How many awards, who won before, and whether groups like ours are among them.",
        gate: false,
    },
    Criterion {
        key: "relationship",
        question: "Do we know the funder?",
        help: "A talk with the program officer, a past grant, or someone who can introduce us.",
        gate: false,
    },
];

/// An answer: no, partly or yes.
pub const ANSWERS: [(u8, &str); 3] = [(0, "No"), (1, "Partly"), (2, "Yes")];

/// The answers given so far, by criterion key: 0 no, 1 partly, 2 yes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Scorecard(pub BTreeMap<String, u8>);

/// What the scorecard says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing answered yet.
    Unscored,
    /// Some questions still open.
    Unfinished {
        answered: usize,
    },
    Go {
        percent: u8,
    },
    Maybe {
        percent: u8,
    },
    NoGo {
        percent: u8,
    },
    /// A gate answered no.
    NotEligible,
}

impl Scorecard {
    pub fn answer(&self, key: &str) -> Option<u8> {
        self.0.get(key).copied()
    }

    /// Keeps only answers to real questions, each 0 to 2.
    pub fn from_answers<'a>(answers: impl IntoIterator<Item = (&'a str, u8)>) -> Scorecard {
        let mut m = BTreeMap::new();
        for (k, v) in answers {
            if v <= 2 && CRITERIA.iter().any(|c| c.key == k) {
                m.insert(k.to_string(), v);
            }
        }
        Scorecard(m)
    }

    /// The share of the best possible score, over the questions answered.
    pub fn percent(&self) -> Option<u8> {
        let answered: Vec<u8> = CRITERIA.iter().filter_map(|c| self.answer(c.key)).collect();
        if answered.is_empty() {
            return None;
        }
        let got: u32 = answered.iter().map(|&v| u32::from(v)).sum();
        let best = 2 * answered.len() as u32;
        Some(((got * 100 + best / 2) / best) as u8)
    }

    pub fn verdict(&self) -> Verdict {
        if CRITERIA
            .iter()
            .any(|c| c.gate && self.answer(c.key) == Some(0))
        {
            return Verdict::NotEligible;
        }
        let answered = CRITERIA
            .iter()
            .filter(|c| self.answer(c.key).is_some())
            .count();
        if answered == 0 {
            return Verdict::Unscored;
        }
        if answered < CRITERIA.len() {
            return Verdict::Unfinished { answered };
        }
        let percent = self.percent().unwrap_or(0);
        if percent >= 75 {
            Verdict::Go { percent }
        } else if percent >= 50 {
            Verdict::Maybe { percent }
        } else {
            Verdict::NoGo { percent }
        }
    }
}

impl Verdict {
    /// A word or two for a card.
    pub fn label(self) -> String {
        match self {
            Verdict::Unscored => String::new(),
            Verdict::Unfinished { answered } => {
                format!("Scoring {answered}/{}", CRITERIA.len())
            }
            Verdict::Go { percent } => format!("Go · {percent}%"),
            Verdict::Maybe { percent } => format!("Maybe · {percent}%"),
            Verdict::NoGo { percent } => format!("No-go · {percent}%"),
            Verdict::NotEligible => "Not eligible".into(),
        }
    }

    /// The style a label takes: go, maybe, nogo or plain.
    pub fn tone(self) -> &'static str {
        match self {
            Verdict::Go { .. } => "go",
            Verdict::Maybe { .. } => "maybe",
            Verdict::NoGo { .. } | Verdict::NotEligible => "nogo",
            Verdict::Unscored | Verdict::Unfinished { .. } => "plain",
        }
    }

    /// What it means, in a sentence.
    pub fn advice(self) -> &'static str {
        match self {
            Verdict::Unscored => "Answer each question to see whether it's worth applying.",
            Verdict::Unfinished { .. } => "Answer the rest to see the verdict.",
            Verdict::Go { .. } => "A strong fit: worth the work of applying.",
            Verdict::Maybe { .. } => {
                "Mixed: talk to the program officer, or fix the weak spots, before committing."
            }
            Verdict::NoGo { .. } => "A poor fit for now. Passing frees the time for a better one.",
            Verdict::NotEligible => {
                "Not eligible as things stand: pass, or find a partner or fiscal sponsor who is."
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(v: u8) -> Scorecard {
        Scorecard::from_answers(CRITERIA.iter().map(|c| (c.key, v)))
    }

    #[test]
    fn verdicts() {
        assert_eq!(Scorecard::default().verdict(), Verdict::Unscored);
        assert_eq!(all(2).verdict(), Verdict::Go { percent: 100 });
        assert_eq!(all(1).verdict(), Verdict::Maybe { percent: 50 });
        let mut low = all(0);
        low.0.insert("eligible".into(), 2);
        assert_eq!(low.verdict(), Verdict::NoGo { percent: 13 });
        let one = Scorecard::from_answers([("mission", 2)]);
        assert_eq!(one.verdict(), Verdict::Unfinished { answered: 1 });
    }

    #[test]
    fn a_no_on_eligibility_ends_it() {
        let mut s = all(2);
        s.0.insert("eligible".into(), 0);
        assert_eq!(s.verdict(), Verdict::NotEligible);
        let early = Scorecard::from_answers([("eligible", 0)]);
        assert_eq!(early.verdict(), Verdict::NotEligible);
    }

    #[test]
    fn only_real_questions_and_answers_count() {
        let s = Scorecard::from_answers([("mission", 2), ("nonsense", 2), ("odds", 7)]);
        assert_eq!(s.0.len(), 1);
        assert_eq!(s.percent(), Some(100));
    }

    #[test]
    fn it_keeps_as_json() {
        let s = Scorecard::from_answers([("mission", 2), ("odds", 1)]);
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(j, r#"{"mission":2,"odds":1}"#);
        assert_eq!(serde_json::from_str::<Scorecard>(&j).unwrap(), s);
    }
}
