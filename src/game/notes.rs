//! Notes on where a sum comes from, taken while the sum is made.
//!
//! The standings say how much Science a civilization makes, and a reader who
//! points at the figure wants to know what makes it. A second calculation of
//! each part would drift from the first with the next rule somebody adds. So
//! the calculation itself takes the notes: after each source it hands the sum
//! so far to a [`Notes`], and what it grew by is what that source pays.
//!
//! Every caller but one passes [`NoNotes`], whose methods are empty, and the
//! compiler leaves nothing of them. `game/stat_sources.rs` reads the rest.

use crate::name::Name;
use crate::rules::Yields;

/// Who or what pays a part of a figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PaidBy {
    Base,
    CityCenter,
    Tiles,
    Improvement(Name),
    Improvements,
    Specialists,
    Population,
    Unemployed,
    Palace,
    District(Name),
    Districts,
    Building(Name),
    Buildings,
    /// A building of another city, or of this one, that pays every city in reach.
    Regional(Name),
    FarBuildings,
    Wonder(Name),
    Wonders,
    FarWonders,
    NaturalWonders,
    NationalParks,
    GreatWorks,
    GreatPeople,
    UnclaimedPeople,
    HolyCity,
    Products,
    TradeRoutes,
    Envoys,
    Suzerain,
    Policies,
    Government,
    Governors,
    Civilization,
    Beliefs,
    Dedications,
    Alliances,
    /// A percentage on the whole empire's Science or Culture.
    EmpirePercent,
    Emergencies,
    Congress,
    Project,
    Happiness,
    Loyalty,
    Water,
    Era,
    Garrison,
    Occupation,
    Starvation,
    Luxuries,
    WarWeariness,
    Bankruptcy,
    Difficulty,
    /// A Governor's percentage toward the kind of thing the city is making.
    Order,
    /// What a live game of Civilization VI reports beyond what is modeled.
    Host,
    Other,
}

/// What a calculation of yields tells about itself as it goes.
pub(in crate::game) trait Notes {
    /// Whether anybody reads them. What only the notes need is worked out
    /// behind this.
    const KEPT: bool = false;
    /// The sum has reached `so_far`, and `by` paid what it grew by.
    #[inline(always)]
    fn flat(&mut self, _by: PaidBy, _so_far: &Yields) {}
    /// Of what the sum grew by since the last note, `by` paid this much.
    #[inline(always)]
    fn part(&mut self, _by: PaidBy, _paid: Yields) {}
    /// The same two for the percentages.
    #[inline(always)]
    fn percent(&mut self, _by: PaidBy, _so_far: &Yields) {}
    #[inline(always)]
    fn percent_part(&mut self, _by: PaidBy, _paid: Yields) {}
    /// The percentages have been applied to these yields, and `so_far` is what
    /// that made of the sum. Nobody new has paid.
    #[inline(always)]
    fn applied(&mut self, _to: AppliedTo, _so_far: &Yields) {}
    /// Paid after the percentages.
    #[inline(always)]
    fn after(&mut self, _by: PaidBy, _paid: Yields) {}
}

/// The yields that take their percentages together. What comes in between is
/// worked out from the ones already done.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum AppliedTo {
    Production,
    FoodGoldAndFaith,
    ScienceAndCulture,
}

/// Nobody asked.
pub(in crate::game) struct NoNotes;
impl Notes for NoNotes {}

/// The notes on one city.
#[derive(Clone, Debug, Default)]
pub(in crate::game) struct CityNotes {
    seen: Yields,
    seen_percent: Yields,
    /// What the percentages were percentages of.
    pub(in crate::game) of: Yields,
    pub(in crate::game) flat: Vec<(PaidBy, Yields)>,
    pub(in crate::game) percent: Vec<(PaidBy, Yields)>,
    pub(in crate::game) after: Vec<(PaidBy, Yields)>,
}

/// Less than this is what adding fractions leaves behind, and nobody's pay.
const NOTHING: f64 = 1e-7;

fn grown(now: &Yields, before: &Yields) -> Yields {
    Yields {
        food: now.food - before.food,
        production: now.production - before.production,
        gold: now.gold - before.gold,
        science: now.science - before.science,
        culture: now.culture - before.culture,
        faith: now.faith - before.faith,
    }
}

fn note(list: &mut Vec<(PaidBy, Yields)>, by: PaidBy, paid: Yields) {
    let paid_anything = [
        paid.food,
        paid.production,
        paid.gold,
        paid.science,
        paid.culture,
        paid.faith,
    ]
    .into_iter()
    .any(|amount| amount.abs() > NOTHING);
    if paid_anything {
        list.push((by, paid));
    }
}

impl Notes for CityNotes {
    const KEPT: bool = true;

    fn flat(&mut self, by: PaidBy, so_far: &Yields) {
        note(&mut self.flat, by, grown(so_far, &self.seen));
        self.seen = *so_far;
    }

    fn part(&mut self, by: PaidBy, paid: Yields) {
        note(&mut self.flat, by, paid);
        self.seen.add(paid);
    }

    fn percent(&mut self, by: PaidBy, so_far: &Yields) {
        note(&mut self.percent, by, grown(so_far, &self.seen_percent));
        self.seen_percent = *so_far;
    }

    fn percent_part(&mut self, by: PaidBy, paid: Yields) {
        note(&mut self.percent, by, paid);
        self.seen_percent.add(paid);
    }

    fn applied(&mut self, to: AppliedTo, so_far: &Yields) {
        let (of, seen) = (&mut self.of, &self.seen);
        match to {
            AppliedTo::Production => of.production = seen.production,
            AppliedTo::FoodGoldAndFaith => {
                (of.food, of.gold, of.faith) = (seen.food, seen.gold, seen.faith);
            }
            AppliedTo::ScienceAndCulture => {
                (of.science, of.culture) = (seen.science, seen.culture);
            }
        }
        self.seen = *so_far;
    }

    fn after(&mut self, by: PaidBy, paid: Yields) {
        note(&mut self.after, by, paid);
    }
}

/// The same for a sum of one number: a city's Loyalty, or the percentages
/// toward what it builds.
pub(in crate::game) trait Tally {
    #[inline(always)]
    fn reach(&mut self, _by: PaidBy, _so_far: f64) {}
    #[inline(always)]
    fn part(&mut self, _by: PaidBy, _paid: f64) {}
    /// A percentage of what the others come to together, after them.
    #[inline(always)]
    fn times(&mut self, _by: PaidBy, _percent: f64) {}
}

impl Tally for NoNotes {}

/// The percentages toward the build at hand.
#[derive(Clone, Debug, Default)]
pub(in crate::game) struct Speeds {
    /// In one sum.
    pub(in crate::game) added: Vec<(PaidBy, f64)>,
    /// In a second one, that multiplies the first.
    pub(in crate::game) times: Vec<(PaidBy, f64)>,
}

impl Speeds {
    /// How many times its Production a city puts into the build, going by the
    /// sources `counts` names: their two sums, multiplied.
    pub(in crate::game) fn rates(&self, counts: impl Fn(PaidBy) -> bool) -> (f64, f64) {
        let of = |list: &[(PaidBy, f64)]| {
            let counted = list.iter().filter(|(by, _)| counts(*by));
            1.0 + counted.map(|(_, percent)| percent).sum::<f64>() / 100.0
        };
        (of(&self.added), of(&self.times))
    }
}

impl Tally for Speeds {
    fn part(&mut self, by: PaidBy, paid: f64) {
        if paid.abs() > NOTHING {
            self.added.push((by, paid));
        }
    }

    fn times(&mut self, by: PaidBy, percent: f64) {
        if percent.abs() > NOTHING {
            self.times.push((by, percent));
        }
    }
}

/// Who paid what of one number.
#[derive(Clone, Debug, Default)]
pub(in crate::game) struct Paid {
    seen: f64,
    pub(in crate::game) lines: Vec<(PaidBy, f64)>,
}

impl Tally for Paid {
    fn reach(&mut self, by: PaidBy, so_far: f64) {
        let paid = so_far - self.seen;
        if paid.abs() > NOTHING {
            self.lines.push((by, paid));
        }
        self.seen = so_far;
    }

    fn part(&mut self, by: PaidBy, paid: f64) {
        if paid.abs() > NOTHING {
            self.lines.push((by, paid));
        }
        self.seen += paid;
    }
}
