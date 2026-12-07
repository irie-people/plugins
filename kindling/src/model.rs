//! What Kindling keeps: grants in a pipeline, their deadlines and tasks,
//! and the organization's profile.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::money::Cents;
use crate::scorecard::Scorecard;

/// Where a grant is in its life, from first sight to closeout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Found, and worth a closer look.
    Prospect,
    /// Reading the guidelines and deciding go or no-go.
    Qualify,
    /// A letter of inquiry, concept paper or pre-application.
    Loi,
    /// Writing the full application.
    Write,
    /// Sent, waiting for the decision.
    Submitted,
    /// Won: managing the money and reporting.
    Awarded,
    /// Reported and closed out.
    Closed,
    /// The funder said no.
    Declined,
    /// We decided not to apply, or withdrew.
    Passed,
}

impl Stage {
    pub const ALL: [Stage; 9] = [
        Stage::Prospect,
        Stage::Qualify,
        Stage::Loi,
        Stage::Write,
        Stage::Submitted,
        Stage::Awarded,
        Stage::Closed,
        Stage::Declined,
        Stage::Passed,
    ];

    /// The stages a grant moves through while it is open, in order.
    pub const OPEN: [Stage; 6] = [
        Stage::Prospect,
        Stage::Qualify,
        Stage::Loi,
        Stage::Write,
        Stage::Submitted,
        Stage::Awarded,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Stage::Prospect => "prospect",
            Stage::Qualify => "qualify",
            Stage::Loi => "loi",
            Stage::Write => "write",
            Stage::Submitted => "submitted",
            Stage::Awarded => "awarded",
            Stage::Closed => "closed",
            Stage::Declined => "declined",
            Stage::Passed => "passed",
        }
    }

    pub fn parse(s: &str) -> Option<Stage> {
        Stage::ALL.into_iter().find(|x| x.key() == s)
    }

    pub fn title(self) -> &'static str {
        match self {
            Stage::Prospect => "Prospect",
            Stage::Qualify => "Go / no-go",
            Stage::Loi => "Letter of inquiry",
            Stage::Write => "Writing",
            Stage::Submitted => "Submitted",
            Stage::Awarded => "Awarded",
            Stage::Closed => "Closed out",
            Stage::Declined => "Declined",
            Stage::Passed => "Passed",
        }
    }

    /// Whether the grant still needs work or a decision.
    pub fn is_open(self) -> bool {
        Stage::OPEN.contains(&self)
    }

    /// The stage after this one on the usual path, if any. A grant with no
    /// letter of inquiry skips that stage by moving straight to Writing.
    pub fn next(self) -> Option<Stage> {
        match self {
            Stage::Prospect => Some(Stage::Qualify),
            Stage::Qualify => Some(Stage::Write),
            Stage::Loi => Some(Stage::Write),
            Stage::Write => Some(Stage::Submitted),
            Stage::Submitted => Some(Stage::Awarded),
            Stage::Awarded => Some(Stage::Closed),
            Stage::Closed | Stage::Declined | Stage::Passed => None,
        }
    }
}

/// Who gives the money, which decides the checklist a grant starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Federal,
    State,
    Foundation,
    Corporate,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Federal,
        Kind::State,
        Kind::Foundation,
        Kind::Corporate,
        Kind::Other,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Federal => "federal",
            Kind::State => "state",
            Kind::Foundation => "foundation",
            Kind::Corporate => "corporate",
            Kind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|x| x.key() == s)
    }

    pub fn title(self) -> &'static str {
        match self {
            Kind::Federal => "Federal",
            Kind::State => "State or local government",
            Kind::Foundation => "Foundation",
            Kind::Corporate => "Corporate",
            Kind::Other => "Other",
        }
    }

    /// Whether public money comes with the Uniform Guidance's rules: the
    /// registrations, the forms and the reporting of 2 CFR 200.
    pub fn is_public(self) -> bool {
        matches!(self, Kind::Federal | Kind::State)
    }
}

/// A grant in the pipeline.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Grant {
    pub id: i64,
    pub title: String,
    pub funder: String,
    pub kind: Kind,
    /// Where it was found: `grants.gov`, `funders` (Kindling's list of
    /// funders), or empty when typed in by hand.
    pub source: String,
    /// Its id at the source, such as a Grants.gov opportunity id.
    pub source_id: String,
    /// The funder's number for it, such as a funding opportunity number.
    pub number: String,
    pub url: String,
    pub stage: Stage,
    pub ask: Option<Cents>,
    pub award: Option<Cents>,
    pub ceiling: Option<Cents>,
    pub floor: Option<Cents>,
    pub period_start: Option<Date>,
    pub period_end: Option<Date>,
    pub scorecard: Scorecard,
    pub notes: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// What it takes to put a grant in the pipeline.
#[derive(Clone, Debug, Default)]
pub struct NewGrant {
    pub title: String,
    pub funder: String,
    pub kind: Option<Kind>,
    pub source: String,
    pub source_id: String,
    pub number: String,
    pub url: String,
    pub ask: Option<Cents>,
    pub ceiling: Option<Cents>,
    pub floor: Option<Cents>,
    pub notes: String,
    pub deadlines: Vec<NewDeadline>,
}

/// The kinds of date a grant has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeadlineKind {
    Loi,
    Application,
    Decision,
    Report,
    Other,
}

impl DeadlineKind {
    pub const ALL: [DeadlineKind; 5] = [
        DeadlineKind::Loi,
        DeadlineKind::Application,
        DeadlineKind::Decision,
        DeadlineKind::Report,
        DeadlineKind::Other,
    ];

    pub fn key(self) -> &'static str {
        match self {
            DeadlineKind::Loi => "loi",
            DeadlineKind::Application => "application",
            DeadlineKind::Decision => "decision",
            DeadlineKind::Report => "report",
            DeadlineKind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<DeadlineKind> {
        DeadlineKind::ALL.into_iter().find(|x| x.key() == s)
    }

    pub fn title(self) -> &'static str {
        match self {
            DeadlineKind::Loi => "Letter of inquiry due",
            DeadlineKind::Application => "Application due",
            DeadlineKind::Decision => "Decision expected",
            DeadlineKind::Report => "Report due",
            DeadlineKind::Other => "Date",
        }
    }
}

/// A date that matters to a grant.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Deadline {
    pub id: i64,
    pub grant_id: i64,
    pub kind: DeadlineKind,
    /// A few words of its own, such as "Year 1 progress report".
    pub label: String,
    pub due: Date,
    pub done: bool,
}

impl Deadline {
    /// Its name: the label when there is one, else its kind's.
    pub fn name(&self) -> String {
        if self.label.is_empty() {
            self.kind.title().to_string()
        } else {
            self.label.clone()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewDeadline {
    pub kind: DeadlineKind,
    pub label: String,
    pub due: Date,
}

/// One step of a grant's checklist.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Task {
    pub id: i64,
    pub grant_id: i64,
    pub stage: Stage,
    pub text: String,
    pub done: bool,
}

/// A line of a grant's history.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Event {
    pub at: i64,
    pub what: String,
}

/// The kinds of organization, as funders sort applicants. Each maps to the
/// eligibility codes Grants.gov files opportunities under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrgType {
    Nonprofit501c3,
    NonprofitOther,
    FiscallySponsored,
    PublicHigherEd,
    PrivateHigherEd,
    TribalGovernment,
    TribalOrganization,
    StateGovernment,
    CountyGovernment,
    CityGovernment,
    SpecialDistrict,
    SchoolDistrict,
    HousingAuthority,
    SmallBusiness,
    Business,
    Individual,
    Any,
}

impl OrgType {
    pub const ALL: [OrgType; 17] = [
        OrgType::Nonprofit501c3,
        OrgType::NonprofitOther,
        OrgType::FiscallySponsored,
        OrgType::PublicHigherEd,
        OrgType::PrivateHigherEd,
        OrgType::TribalGovernment,
        OrgType::TribalOrganization,
        OrgType::StateGovernment,
        OrgType::CountyGovernment,
        OrgType::CityGovernment,
        OrgType::SpecialDistrict,
        OrgType::SchoolDistrict,
        OrgType::HousingAuthority,
        OrgType::SmallBusiness,
        OrgType::Business,
        OrgType::Individual,
        OrgType::Any,
    ];

    pub fn key(self) -> &'static str {
        match self {
            OrgType::Nonprofit501c3 => "nonprofit_501c3",
            OrgType::NonprofitOther => "nonprofit_other",
            OrgType::FiscallySponsored => "fiscally_sponsored",
            OrgType::PublicHigherEd => "public_higher_ed",
            OrgType::PrivateHigherEd => "private_higher_ed",
            OrgType::TribalGovernment => "tribal_government",
            OrgType::TribalOrganization => "tribal_organization",
            OrgType::StateGovernment => "state_government",
            OrgType::CountyGovernment => "county_government",
            OrgType::CityGovernment => "city_government",
            OrgType::SpecialDistrict => "special_district",
            OrgType::SchoolDistrict => "school_district",
            OrgType::HousingAuthority => "housing_authority",
            OrgType::SmallBusiness => "small_business",
            OrgType::Business => "business",
            OrgType::Individual => "individual",
            OrgType::Any => "any",
        }
    }

    pub fn parse(s: &str) -> Option<OrgType> {
        OrgType::ALL.into_iter().find(|x| x.key() == s)
    }

    pub fn title(self) -> &'static str {
        match self {
            OrgType::Nonprofit501c3 => "Nonprofit with 501(c)(3) status",
            OrgType::NonprofitOther => "Nonprofit without 501(c)(3) status",
            OrgType::FiscallySponsored => "Project with a fiscal sponsor",
            OrgType::PublicHigherEd => "Public college or university",
            OrgType::PrivateHigherEd => "Private college or university",
            OrgType::TribalGovernment => "Federally recognized tribal government",
            OrgType::TribalOrganization => "Tribal organization",
            OrgType::StateGovernment => "State government",
            OrgType::CountyGovernment => "County government",
            OrgType::CityGovernment => "City or township government",
            OrgType::SpecialDistrict => "Special district government",
            OrgType::SchoolDistrict => "Independent school district",
            OrgType::HousingAuthority => "Public or Indian housing authority",
            OrgType::SmallBusiness => "Small business",
            OrgType::Business => "Business (not small)",
            OrgType::Individual => "Individual",
            OrgType::Any => "Show every opportunity",
        }
    }

    /// Grants.gov's eligibility codes this type applies under: its own,
    /// plus 25 ("Others", which the text says who) and 99
    /// ("Unrestricted"). A fiscally sponsored project applies through its
    /// sponsor, a 501(c)(3). Empty for Any: no filter.
    pub fn eligibility_codes(self) -> &'static [&'static str] {
        match self {
            OrgType::Nonprofit501c3 | OrgType::FiscallySponsored => &["12", "25", "99"],
            OrgType::NonprofitOther => &["13", "25", "99"],
            OrgType::PublicHigherEd => &["06", "25", "99"],
            OrgType::PrivateHigherEd => &["20", "25", "99"],
            OrgType::TribalGovernment => &["07", "25", "99"],
            OrgType::TribalOrganization => &["11", "25", "99"],
            OrgType::StateGovernment => &["00", "25", "99"],
            OrgType::CountyGovernment => &["01", "25", "99"],
            OrgType::CityGovernment => &["02", "25", "99"],
            OrgType::SpecialDistrict => &["04", "25", "99"],
            OrgType::SchoolDistrict => &["05", "25", "99"],
            OrgType::HousingAuthority => &["08", "25", "99"],
            OrgType::SmallBusiness => &["23", "25", "99"],
            OrgType::Business => &["22", "25", "99"],
            OrgType::Individual => &["21", "25", "99"],
            OrgType::Any => &[],
        }
    }
}

/// Grants.gov's categories of funding activity, by code.
pub const CATEGORIES: [(&str, &str); 26] = [
    ("ACA", "Affordable Care Act"),
    ("AG", "Agriculture"),
    ("AR", "Arts"),
    ("BC", "Business and Commerce"),
    ("CD", "Community Development"),
    ("CP", "Consumer Protection"),
    ("DPR", "Disaster Prevention and Relief"),
    ("ED", "Education"),
    ("ELT", "Employment, Labor and Training"),
    ("EN", "Energy"),
    ("ENV", "Environment"),
    ("FN", "Food and Nutrition"),
    ("HL", "Health"),
    ("HO", "Housing"),
    ("HU", "Humanities"),
    ("IIJ", "Infrastructure Investment and Jobs Act"),
    ("IS", "Information and Statistics"),
    ("ISS", "Income Security and Social Services"),
    ("LJL", "Law, Justice and Legal Services"),
    ("NR", "Natural Resources"),
    ("O", "Other"),
    ("OZ", "Opportunity Zone Benefits"),
    ("RD", "Regional Development"),
    ("RT", "Recreation and Tourism"),
    (
        "ST",
        "Science, Technology and other Research and Development",
    ),
    ("T", "Transportation"),
];

/// The organization Kindling finds grants for.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Profile {
    pub name: String,
    pub mission: String,
    pub org_type: OrgType,
    /// Two letters, such as CA; empty when unset.
    pub state: String,
    pub budget: Option<Cents>,
    /// What to search for, one phrase a line.
    pub keywords: String,
    /// Grants.gov category codes.
    pub categories: Vec<String>,
    pub ein: String,
    pub uei: String,
    /// When the SAM.gov registration runs out; it must be renewed each year.
    pub sam_expires: Option<Date>,
    pub fiscal_sponsor: String,
    /// The documents funders ask for that are ready, by key (see
    /// lifecycle::DOCUMENTS).
    pub documents: Vec<String>,
    pub updated_at: i64,
}

impl Default for Profile {
    fn default() -> Profile {
        Profile {
            name: String::new(),
            mission: String::new(),
            org_type: OrgType::Nonprofit501c3,
            state: String::new(),
            budget: None,
            keywords: String::new(),
            categories: Vec::new(),
            ein: String::new(),
            uei: String::new(),
            sam_expires: None,
            fiscal_sponsor: String::new(),
            documents: Vec::new(),
            updated_at: 0,
        }
    }
}

impl Profile {
    /// The phrases to search for, one a line, blanks left out.
    pub fn keyword_list(&self) -> Vec<String> {
        self.keywords
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect()
    }
}

/// The US states, the District of Columbia and the territories, by code.
pub const STATES: [(&str, &str); 56] = [
    ("AL", "Alabama"),
    ("AK", "Alaska"),
    ("AS", "American Samoa"),
    ("AZ", "Arizona"),
    ("AR", "Arkansas"),
    ("CA", "California"),
    ("CO", "Colorado"),
    ("CT", "Connecticut"),
    ("DE", "Delaware"),
    ("DC", "District of Columbia"),
    ("FL", "Florida"),
    ("GA", "Georgia"),
    ("GU", "Guam"),
    ("HI", "Hawaii"),
    ("ID", "Idaho"),
    ("IL", "Illinois"),
    ("IN", "Indiana"),
    ("IA", "Iowa"),
    ("KS", "Kansas"),
    ("KY", "Kentucky"),
    ("LA", "Louisiana"),
    ("ME", "Maine"),
    ("MD", "Maryland"),
    ("MA", "Massachusetts"),
    ("MI", "Michigan"),
    ("MN", "Minnesota"),
    ("MS", "Mississippi"),
    ("MO", "Missouri"),
    ("MT", "Montana"),
    ("NE", "Nebraska"),
    ("NV", "Nevada"),
    ("NH", "New Hampshire"),
    ("NJ", "New Jersey"),
    ("NM", "New Mexico"),
    ("NY", "New York"),
    ("NC", "North Carolina"),
    ("ND", "North Dakota"),
    ("MP", "Northern Mariana Islands"),
    ("OH", "Ohio"),
    ("OK", "Oklahoma"),
    ("OR", "Oregon"),
    ("PA", "Pennsylvania"),
    ("PR", "Puerto Rico"),
    ("RI", "Rhode Island"),
    ("SC", "South Carolina"),
    ("SD", "South Dakota"),
    ("TN", "Tennessee"),
    ("TX", "Texas"),
    ("VI", "U.S. Virgin Islands"),
    ("UT", "Utah"),
    ("VT", "Vermont"),
    ("VA", "Virginia"),
    ("WA", "Washington"),
    ("WV", "West Virginia"),
    ("WI", "Wisconsin"),
    ("WY", "Wyoming"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_both_ways() {
        for s in Stage::ALL {
            assert_eq!(Stage::parse(s.key()), Some(s));
        }
        for k in Kind::ALL {
            assert_eq!(Kind::parse(k.key()), Some(k));
        }
        for k in DeadlineKind::ALL {
            assert_eq!(DeadlineKind::parse(k.key()), Some(k));
        }
        for t in OrgType::ALL {
            assert_eq!(OrgType::parse(t.key()), Some(t));
        }
        assert_eq!(Stage::parse("nope"), None);
    }

    #[test]
    fn the_usual_path_ends_at_closeout() {
        let mut s = Stage::Prospect;
        let mut path = vec![s];
        while let Some(n) = s.next() {
            path.push(n);
            s = n;
        }
        assert_eq!(
            path,
            [
                Stage::Prospect,
                Stage::Qualify,
                Stage::Write,
                Stage::Submitted,
                Stage::Awarded,
                Stage::Closed
            ]
        );
        assert!(!Stage::Declined.is_open());
        assert!(Stage::Awarded.is_open());
    }

    #[test]
    fn a_sponsored_project_applies_as_a_501c3() {
        assert_eq!(
            OrgType::FiscallySponsored.eligibility_codes(),
            OrgType::Nonprofit501c3.eligibility_codes()
        );
        assert!(OrgType::Any.eligibility_codes().is_empty());
        for t in OrgType::ALL {
            let codes = t.eligibility_codes();
            assert!(t == OrgType::Any || codes.contains(&"99"));
        }
    }

    #[test]
    fn keywords_are_one_a_line() {
        let p = Profile {
            keywords: "youth mentoring\n\n  digital literacy \n".into(),
            ..Profile::default()
        };
        assert_eq!(p.keyword_list(), ["youth mentoring", "digital literacy"]);
    }
}
