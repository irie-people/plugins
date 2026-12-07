//! The life of a grant, stage by stage: what happens, and the checklist a
//! grant starts with, which differs between public money and private.
//! The sources behind each line are in docs/SOURCES.md.

use crate::model::{Kind, Stage};

/// What one stage is about, for the guide and the grant page.
pub struct Guide {
    pub stage: Stage,
    /// What happens, in a sentence or two.
    pub what: &'static str,
    /// Advice that holds for most funders.
    pub tips: &'static [&'static str],
}

pub const GUIDES: [Guide; 9] = [
    Guide {
        stage: Stage::Prospect,
        what: "Something that might fit. Collect a few before committing to any: most of the work of grant seeking is saying no to the wrong ones early.",
        tips: &[
            "Track the opportunity as soon as you see it, so its dates are on the calendar.",
            "For federal money, forecasts give months of warning before a notice is posted.",
            "For foundations, the grants a funder actually made (on its 990-PF) say more than its website.",
        ],
    },
    Guide {
        stage: Stage::Qualify,
        what: "Read the full guidelines, check eligibility, and decide go or no-go with the scorecard before any writing starts.",
        tips: &[
            "Eligibility is a gate: if you aren't eligible, nothing else matters.",
            "Program officers answer questions before the deadline. Ask them; it is part of their job.",
            "Federal applicants need an active SAM.gov registration and a UEI. Allow weeks for a new one.",
        ],
    },
    Guide {
        stage: Stage::Loi,
        what: "Many foundations want a short letter of inquiry first and invite full proposals from it. Some federal programs ask for a letter of intent or a pre-application.",
        tips: &[
            "A letter of inquiry is one or two pages: who you are, the need, what you will do, what it costs, and the ask.",
            "Not every grant has this step. Skip straight to Writing when it doesn't.",
        ],
    },
    Guide {
        stage: Stage::Write,
        what: "The full application: the narrative, the budget and its justification, the forms and the attachments.",
        tips: &[
            "Follow the funder's outline and headings exactly: reviewers score against them.",
            "Plan back from the deadline, with internal due dates for drafts, letters and sign-offs.",
            "Keep reusable text (mission, history, staff, numbers served) in one place and update it.",
            "Submit days early. Systems slow down near deadlines, and a rejected upload needs time to fix.",
        ],
    },
    Guide {
        stage: Stage::Submitted,
        what: "Sent. Keep the confirmation, watch for questions, and note when a decision is due.",
        tips: &[
            "On Grants.gov, a submission is only received once it passes validation: watch the emails.",
            "Funders may ask for more before deciding: a budget revision, a site visit, documents.",
        ],
    },
    Guide {
        stage: Stage::Awarded,
        what: "Won. Accept the award, set up how money is drawn, and keep to its terms: spending, records and reports.",
        tips: &[
            "Put every report due date on the calendar the day the award arrives.",
            "Ask before changing the budget, scope or key people: many changes need the funder's approval.",
            "Thank the funder, and keep the program officer posted, good news and bad.",
        ],
    },
    Guide {
        stage: Stage::Closed,
        what: "The final reports are in and the money is accounted for.",
        tips: &[
            "Federal awards: final reports are due within 120 days of the end of the period of performance.",
            "Keep the records for at least three years after the final report, longer if the funder says so.",
        ],
    },
    Guide {
        stage: Stage::Declined,
        what: "The funder said no this time.",
        tips: &[
            "Ask for the reviewers' comments or a short call: most funders will say why.",
            "Many funded applications were declined once and improved.",
        ],
    },
    Guide {
        stage: Stage::Passed,
        what: "You decided not to apply, or withdrew. Saying no to a poor fit is a good outcome.",
        tips: &["Note why, so the same opportunity is quicker to judge next year."],
    },
];

pub fn guide(stage: Stage) -> &'static Guide {
    GUIDES
        .iter()
        .find(|g| g.stage == stage)
        .unwrap_or(&GUIDES[0])
}

const PUBLIC: &[(Stage, &str)] = &[
    (
        Stage::Prospect,
        "Read the synopsis and skim the full notice of funding opportunity (NOFO)",
    ),
    (
        Stage::Prospect,
        "Note the deadline, the award range and how many awards are expected",
    ),
    (
        Stage::Qualify,
        "Read the whole notice: eligibility, priorities and how applications are scored",
    ),
    (
        Stage::Qualify,
        "Check eligibility, including any cost share or match",
    ),
    (
        Stage::Qualify,
        "Check registrations: SAM.gov active (renewed yearly), UEI, Grants.gov roles",
    ),
    (
        Stage::Qualify,
        "Ask the program officer anything the notice leaves unclear",
    ),
    (Stage::Qualify, "Score it on the go/no-go card, then decide"),
    (
        Stage::Loi,
        "Check whether the notice asks for a letter of intent or pre-application",
    ),
    (Stage::Loi, "Write and send it by its own deadline"),
    (
        Stage::Write,
        "Make a timeline back from the deadline, with internal due dates",
    ),
    (
        Stage::Write,
        "Open the application package in Grants.gov Workspace, or the agency's own system",
    ),
    (
        Stage::Write,
        "Outline the narrative in the order of the notice's review criteria",
    ),
    (
        Stage::Write,
        "Write the narrative: need, goals and objectives, approach, evaluation, capacity",
    ),
    (
        Stage::Write,
        "Build the budget (SF-424A or the agency's form) and the budget justification",
    ),
    (
        Stage::Write,
        "Indirect costs: your negotiated rate (NICRA), or the de minimis rate of up to 15% of modified total direct costs",
    ),
    (
        Stage::Write,
        "Gather letters of support or commitment from partners",
    ),
    (
        Stage::Write,
        "Fill in the SF-424 and the other required forms",
    ),
    (
        Stage::Write,
        "Check page limits, required headings and formatting: agencies return proposals that break them unread",
    ),
    (
        Stage::Write,
        "Name attachments in 50 characters or fewer, without spaces or special characters, or Grants.gov rejects them",
    ),
    (
        Stage::Write,
        "Have someone who didn't write it check it against the notice",
    ),
    (
        Stage::Write,
        "Submit two or three days early; the authorized representative submits",
    ),
    (
        Stage::Submitted,
        "Keep the tracking number and confirmation emails",
    ),
    (
        Stage::Submitted,
        "Check that it passed validation and the agency received it",
    ),
    (Stage::Submitted, "Note when decisions are expected"),
    (
        Stage::Awarded,
        "Read the notice of award and its terms; accept it",
    ),
    (
        Stage::Awarded,
        "Set up drawing the funds (ASAP, PMS or the agency's system)",
    ),
    (
        Stage::Awarded,
        "Add each report due date as a deadline: performance and financial (SF-425)",
    ),
    (
        Stage::Awarded,
        "Track costs by award, with time and effort records",
    ),
    (
        Stage::Awarded,
        "Ask for approval before changing the budget, scope or key people",
    ),
    (
        Stage::Awarded,
        "Plan for a single audit if you spend $1,000,000 or more of federal awards in a year",
    ),
    (
        Stage::Closed,
        "Send the final performance and financial reports within 120 days of the end date",
    ),
    (
        Stage::Closed,
        "Draw the last funds and return what is unspent",
    ),
    (
        Stage::Closed,
        "Keep the records for three years after the final report",
    ),
];

const PRIVATE: &[(Stage, &str)] = &[
    (
        Stage::Prospect,
        "Read the funder's guidelines and the grants it made recently",
    ),
    (
        Stage::Prospect,
        "Note how it takes applications: open, letter of inquiry first, or by invitation only",
    ),
    (
        Stage::Qualify,
        "Check fit: focus areas, geography, grant sizes and the kinds of support it gives",
    ),
    (
        Stage::Qualify,
        "Check eligibility: most foundations need 501(c)(3) status or a fiscal sponsor",
    ),
    (
        Stage::Qualify,
        "Look at whom it funded before, and for how much (its 990-PF lists them)",
    ),
    (
        Stage::Qualify,
        "Talk to the program officer, if the funder welcomes it",
    ),
    (Stage::Qualify, "Score it on the go/no-go card, then decide"),
    (
        Stage::Loi,
        "Write a one- or two-page letter of inquiry: who you are, the need, the plan, the ask",
    ),
    (Stage::Loi, "Send it, and note when they expect to reply"),
    (
        Stage::Write,
        "Get the funder's application, or the common application it accepts",
    ),
    (
        Stage::Write,
        "Write the proposal: need, goals, approach, evaluation, organization, sustainability",
    ),
    (
        Stage::Write,
        "Make the project budget, with the other funders and in-kind support",
    ),
    (
        Stage::Write,
        "Gather attachments: IRS determination letter, board list, budgets, financial statements",
    ),
    (Stage::Write, "Have someone who didn't write it read it"),
    (Stage::Write, "Submit before the deadline"),
    (Stage::Submitted, "Keep a copy and the confirmation"),
    (Stage::Submitted, "Be ready for questions or a site visit"),
    (Stage::Submitted, "Note when the decision is due"),
    (Stage::Awarded, "Sign and return the grant agreement"),
    (Stage::Awarded, "Thank the funder"),
    (Stage::Awarded, "Add each report due date as a deadline"),
    (
        Stage::Awarded,
        "Track spending against the budget you proposed",
    ),
    (
        Stage::Awarded,
        "Keep the program officer posted, good news and bad",
    ),
    (Stage::Closed, "Send the final report"),
    (
        Stage::Closed,
        "Ask about renewal, or what to apply for next",
    ),
];

/// The checklist a new grant of `kind` starts with, in order.
pub fn tasks_for(kind: Kind) -> Vec<(Stage, &'static str)> {
    if kind.is_public() {
        PUBLIC.to_vec()
    } else {
        PRIVATE.to_vec()
    }
}

/// The documents funders ask for again and again: having them ready makes
/// each application faster.
pub const DOCUMENTS: [(&str, &str); 11] = [
    (
        "determination",
        "IRS determination letter, or your fiscal sponsor's",
    ),
    (
        "budget",
        "This year's organization budget, approved by the board",
    ),
    (
        "financials",
        "Latest financial statements, audited if you have them",
    ),
    ("form990", "Latest Form 990"),
    ("board", "Board list with their affiliations"),
    ("governing", "Articles of incorporation and bylaws"),
    (
        "policies",
        "Conflict of interest, whistleblower and nondiscrimination policies",
    ),
    ("w9", "A signed W-9"),
    (
        "logic",
        "A logic model or theory of change for your main programs",
    ),
    (
        "boilerplate",
        "Reusable text: mission, history, programs, people, numbers served",
    ),
    (
        "nicra",
        "Negotiated indirect cost rate agreement, if you have one",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stage_has_a_guide() {
        for s in Stage::ALL {
            assert_eq!(guide(s).stage, s);
        }
    }

    #[test]
    fn checklists_cover_the_open_stages() {
        for kind in Kind::ALL {
            let tasks = tasks_for(kind);
            for s in [
                Stage::Prospect,
                Stage::Qualify,
                Stage::Write,
                Stage::Awarded,
            ] {
                assert!(
                    tasks.iter().any(|(t, _)| *t == s),
                    "{kind:?} has no {s:?} task"
                );
            }
        }
        assert!(
            tasks_for(Kind::Federal)
                .iter()
                .any(|(_, t)| t.contains("SAM.gov"))
        );
        assert!(
            !tasks_for(Kind::Foundation)
                .iter()
                .any(|(_, t)| t.contains("SAM.gov"))
        );
    }
}
