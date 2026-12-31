//! Where each figure of the standings comes from.
//!
//! Pointing at Poland's Science opens a list of what makes it: the Campuses and
//! their adjacency, the Libraries, the city-states, the wonders. Every line is
//! read off the calculation that makes the figure (`game/notes.rs`), so the
//! lines of a box add up to the figure it stands beside, whatever rule is added
//! next. What cannot be named is shown as "Everything else" and never left out.
//!
//! It is worked out for one civilization when somebody asks, not for every
//! civilization every turn.

use super::notes::{CityNotes, PaidBy, Speeds};
use super::*;
use crate::pedia::title;
use crate::shared_sort::SharedSort;

/// A figure, taken apart.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct StatSources {
    pub(crate) total: f64,
    /// What it is made of. The amounts add up to `total`.
    pub(crate) lines: Vec<StatLine>,
    /// What helps to read it, each a name and what is said of it.
    pub(crate) facts: Vec<(String, String)>,
    /// A second list, of things the figure counts rather than adds up.
    pub(crate) list: Option<StatList>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct StatLine {
    pub(crate) label: String,
    /// How many of them pay, where that is more than one.
    pub(crate) count: usize,
    pub(crate) amount: f64,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct StatList {
    pub(crate) title: &'static str,
    pub(crate) rows: Vec<(String, String)>,
}

/// Which words fit: a city's citizens make Science, and need Amenities.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Figure {
    Yield,
    Amenities,
    Loyalty,
    Tourism,
}

type YieldOf = fn(&Yields) -> f64;

/// The yields a reader may point at, each with the districts it is made in.
const YIELDS: [(&str, YieldOf, &[&str]); 5] = [
    ("food", |ys| ys.food, &[]),
    ("gold", |ys| ys.gold, &["commercial_hub", "harbor"]),
    ("science", |ys| ys.science, &["campus"]),
    ("culture", |ys| ys.culture, &["theater_square"]),
    ("faith", |ys| ys.faith, &["holy_site"]),
];
const PRODUCTION: YieldOf = |ys| ys.production;

/// Longest list of cities, city-states or wonders a box holds.
const LONGEST_LIST: usize = 10;
/// Less than this is what adding fractions leaves behind.
const NOTHING: f64 = 1e-6;

/// `value` to a tenth, as the page writes it: "3.2", "12", "−0.5".
fn figure(value: f64) -> String {
    let tenths = (value * 10.0).round() / 10.0;
    let size = tenths.abs();
    let sign = if tenths < 0.0 { "−" } else { "" };
    if size.fract() == 0.0 {
        format!("{sign}{size:.0}")
    } else {
        format!("{sign}{size:.1}")
    }
}

fn signed(value: f64) -> String {
    let plus = if value >= 0.05 { "+" } else { "" };
    format!("{plus}{}", figure(value))
}

fn words(by: PaidBy, of: Figure) -> String {
    let named = match by {
        PaidBy::Base => match of {
            Figure::Loyalty => "Always loyal",
            _ => "Every city",
        },
        PaidBy::CityCenter => "City Centers",
        PaidBy::Tiles => "Other worked tiles",
        PaidBy::Improvement(name) => return format!("{} tiles", title(name.as_str())),
        PaidBy::Improvements => "Improvements and features",
        PaidBy::Specialists => "Specialists",
        PaidBy::Population => match of {
            Figure::Amenities => "Needed by citizens",
            Figure::Loyalty => "Citizens nearby",
            _ => "Citizens",
        },
        PaidBy::Unemployed => "Citizens without a tile",
        PaidBy::Palace => "Palace",
        PaidBy::District(name) => return format!("{} adjacency", title(name.as_str())),
        PaidBy::Districts => "Districts",
        PaidBy::Building(name) | PaidBy::Wonder(name) => return title(name.as_str()),
        PaidBy::Regional(name) => return format!("{} in reach", title(name.as_str())),
        PaidBy::Buildings => "Buildings",
        PaidBy::FarBuildings => "Buildings in reach",
        PaidBy::Wonders => "Wonders",
        PaidBy::FarWonders => "Wonders elsewhere",
        PaidBy::NaturalWonders => "Natural wonders",
        PaidBy::NationalParks => "National Parks",
        PaidBy::GreatWorks => "Great Works",
        PaidBy::GreatPeople => "Great People",
        PaidBy::UnclaimedPeople => "Unclaimed Great People points",
        PaidBy::HolyCity => "Holy City",
        PaidBy::Products => "Industries and products",
        PaidBy::TradeRoutes => "Trade routes",
        PaidBy::Envoys => "City-state envoys",
        PaidBy::Suzerain => "Suzerain bonuses",
        PaidBy::Policies => "Policy cards",
        PaidBy::Government => "Government",
        PaidBy::Governors => "Governors",
        PaidBy::Civilization => "Civilization and leader",
        PaidBy::Beliefs => "Religious beliefs",
        PaidBy::Dedications => "Dedications",
        PaidBy::Alliances => "Alliances",
        PaidBy::EmpirePercent => "Empire-wide percentages",
        PaidBy::Emergencies => "Emergencies",
        PaidBy::Congress => "World Congress",
        PaidBy::Project => "City projects",
        PaidBy::Happiness => "Happiness",
        PaidBy::Loyalty => "Low loyalty",
        PaidBy::Water => "Fresh water and coast",
        PaidBy::Era => "Starting era",
        PaidBy::Garrison => "Garrisons",
        PaidBy::Occupation => "Occupation and grievances",
        PaidBy::Starvation => "Starvation",
        PaidBy::Luxuries => "Luxury resources",
        PaidBy::WarWeariness => "War weariness",
        PaidBy::Bankruptcy => "Bankruptcy",
        PaidBy::Difficulty => "Difficulty bonus",
        PaidBy::Order => "Governors toward the build",
        PaidBy::Host => "Reported by Civilization VI",
        PaidBy::Other => "Everything else",
    };
    named.to_string()
}

/// The lines of one figure while they are gathered from city after city.
#[derive(Default)]
struct Lines {
    paid: BTreeMap<PaidBy, (f64, usize)>,
}

impl Lines {
    fn add(&mut self, by: PaidBy, amount: f64) {
        if amount.abs() > NOTHING {
            let line = self.paid.entry(by).or_default();
            line.0 += amount;
            line.1 += 1;
        }
    }

    fn sum(&self) -> f64 {
        self.paid.values().map(|(amount, _)| amount).sum()
    }

    /// The box: what paid most first and what took from it last. What the lines
    /// leave of `total` is a line of its own.
    fn told(mut self, of: Figure, total: f64) -> StatSources {
        self.add(PaidBy::Other, total - self.sum());
        self.shared_out(of, total, 1.0)
    }

    /// The same for an average over `cities`.
    fn shared_out(self, of: Figure, total: f64, cities: f64) -> StatSources {
        // Only what stands on the map is worth counting: "Library ×6".
        let counts = |by: PaidBy| {
            matches!(
                by,
                PaidBy::District(_) | PaidBy::Building(_) | PaidBy::Regional(_)
            )
        };
        let paid = self.paid.into_iter();
        let mut lines: Vec<StatLine> = paid
            .filter(|(_, (amount, _))| amount.abs() > NOTHING)
            .map(|(by, (amount, times))| StatLine {
                label: words(by, of),
                count: if counts(by) { times } else { 1 },
                amount: amount / cities,
            })
            .collect();
        lines.sort_by_shared(|a, b| b.amount.total_cmp(&a.amount));
        StatSources {
            total,
            lines,
            ..StatSources::default()
        }
    }
}

/// What a city makes and who paid for it, for all six yields at once.
struct CityBooks {
    notes: CityNotes,
    yields: Yields,
}

impl CityBooks {
    /// Adds the lines of one yield to `lines`.
    fn tell(&self, of: YieldOf, lines: &mut Lines) {
        let base = of(&self.notes.of);
        let before = lines.sum();
        for (by, paid) in &self.notes.flat {
            lines.add(*by, of(paid));
        }
        for (by, percent) in &self.notes.percent {
            lines.add(*by, base * of(percent) / 100.0);
        }
        for (by, paid) in &self.notes.after {
            lines.add(*by, of(paid));
        }
        // A city that loses more than all of a yield makes none, not less.
        let left = of(&self.yields) - (lines.sum() - before);
        lines.add(PaidBy::Other, left);
    }

    /// What the city makes, but for what a Governor adds toward the build at
    /// hand.
    fn own_production(&self) -> f64 {
        let mut lines = Lines::default();
        self.tell_own_production(&mut lines);
        lines.sum()
    }

    fn tell_own_production(&self, lines: &mut Lines) {
        let before = lines.sum();
        let mut flat = 0.0;
        for (by, paid) in &self.notes.flat {
            flat += paid.production;
            lines.add(*by, paid.production);
        }
        let mut percent = 0.0;
        for (by, paid) in (self.notes.percent.iter()).filter(|(by, _)| *by != PaidBy::Order) {
            percent += paid.production;
            lines.add(*by, flat * paid.production / 100.0);
        }
        let mut made = flat * (1.0 + percent / 100.0).max(0.0);
        for (by, paid) in &self.notes.after {
            made += paid.production;
            lines.add(*by, paid.production);
        }
        lines.add(PaidBy::Other, made - (lines.sum() - before));
    }
}

/// Whether what `by` adds toward one kind of build is there to stay. Envoys, a
/// wonder, a building, a belief and the civilization's own ability are. What the
/// player can change around, or the World Congress for it, is not.
fn stays(by: PaidBy) -> bool {
    !matches!(
        by,
        PaidBy::Policies
            | PaidBy::Government
            | PaidBy::Governors
            | PaidBy::Order
            | PaidBy::Dedications
            | PaidBy::Alliances
            | PaidBy::Congress
    )
}

/// What a city makes a turn with all that stays as it is, and what goes into the
/// build at hand with what the player has set up for it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ProductionRates {
    pub(crate) base: f64,
    pub(crate) effective: f64,
}

impl ProductionRates {
    pub(crate) fn add(&mut self, other: Self) {
        self.base += other.base;
        self.effective += other.effective;
    }
}

impl Game {
    fn city_books(&self, cid: u32) -> CityBooks {
        let mut notes = CityNotes::default();
        let yields = self.city_yields_noted(cid, None, true, &mut notes);
        CityBooks { notes, yields }
    }

    pub(crate) fn diag_city_notes(&self, cid: u32) -> Vec<String> {
        let books = self.city_books(cid);
        let lines = |of: &str, list: &[(PaidBy, Yields)]| {
            list.iter()
                .map(|(by, paid)| {
                    format!(
                        "{of} {by:?} science {:.4} culture {:.4}",
                        paid.science, paid.culture
                    )
                })
                .collect::<Vec<_>>()
        };
        let mut told = lines("flat", &books.notes.flat);
        told.extend(lines("percent", &books.notes.percent));
        told.extend(lines("after", &books.notes.after));
        told
    }

    /// A city with 6 Production and a card for +100% toward the Galley it is
    /// building makes 6 and puts 12 into it. Were the +100% its civilization's own,
    /// it would make 12 ([`stays`]). `made` is its Production as `city_yields` has it.
    pub(crate) fn city_production_rates(&self, city: &City, made: f64) -> ProductionRates {
        let order = city.queue.first();
        let mut toward = Speeds::default();
        let times = self.item_prod_mult_noted(city.owner, city.id, order, &mut toward);
        let mut of_order = Speeds::default();
        self.order_production_pct_noted(city, OrderKind::of(order), &mut of_order);
        let own = if of_order.added.iter().all(|(by, _)| stays(*by)) {
            made
        } else {
            self.city_books(city.id).own_production()
        };
        let (added, multiplied) = toward.rates(stays);
        ProductionRates {
            base: own * added * multiplied,
            effective: made * times,
        }
    }

    /// Every figure of `pid`'s row in the standings, taken apart.
    pub(crate) fn stat_sources(&self, pid: usize) -> BTreeMap<&'static str, StatSources> {
        let _memo = self.query_memo();
        let mut told = BTreeMap::new();
        let ids = self.player_city_ids(pid);
        let cities: Vec<&City> = ids.iter().map(|id| &self.cities[id]).collect();
        let books: Vec<CityBooks> = ids.iter().map(|id| self.city_books(*id)).collect();

        self.tell_yields(pid, &cities, &books, &mut told);
        self.tell_production(pid, &cities, &books, &mut told);
        self.tell_averages(&cities, &mut told);
        self.tell_tourism(pid, &mut told);
        self.tell_counts(pid, &cities, &mut told);
        self.tell_armies(pid, &mut told);
        told.insert("score", self.score_sources(pid));
        told
    }

    /// The figures of one city's own row.
    pub(crate) fn city_stat_sources(&self, city: &City) -> BTreeMap<&'static str, StatSources> {
        let _memo = self.query_memo();
        let mut told = BTreeMap::new();
        let books = [self.city_books(city.id)];
        for (key, of, districts) in YIELDS {
            let mut lines = Lines::default();
            books[0].tell(of, &mut lines);
            let mut sources = lines.told(Figure::Yield, of(&books[0].yields));
            self.tell_districts(&[city], &books, of, districts, &mut sources);
            told.insert(key, sources);
        }
        self.production_sources(&[city], &books, Yields::default(), &mut told);
        self.tell_averages(&[city], &mut told);
        // Beside a city stands all the Food it makes, not what is left.
        let mut lines = Lines::default();
        books[0].tell(|ys| ys.food, &mut lines);
        told.insert("food", lines.told(Figure::Yield, books[0].yields.food));
        let mut people = StatSources {
            total: f64::from(city.pop),
            ..StatSources::default()
        };
        people.facts.push((
            "Housing".to_string(),
            format!("room for {}", figure(self.city_housing(city))),
        ));
        told.insert("population", people);
        told
    }

    /// What the empire collects that no city makes.
    fn tell_player_income(&self, pid: usize, of: YieldOf, lines: &mut Lines) {
        let founder = self.founder_belief_yields(pid);
        lines.add(PaidBy::Beliefs, of(&founder));
        lines.add(PaidBy::Policies, of(&self.player_policy_yields(pid)));
        lines.add(PaidBy::EmpirePercent, of(&self.empire_percent_yields(pid)));
        lines.add(PaidBy::Base, of(&self.arena_side_yields(pid)));
        if let Some(adjustment) = self.yield_correction(pid) {
            lines.add(PaidBy::Host, of(&adjustment));
        }
    }

    fn tell_yields(
        &self,
        pid: usize,
        cities: &[&City],
        books: &[CityBooks],
        told: &mut BTreeMap<&'static str, StatSources>,
    ) {
        let output = crate::obs::empire_output(self, pid);
        for (key, of, districts) in YIELDS {
            let mut lines = Lines::default();
            books.iter().for_each(|book| book.tell(of, &mut lines));
            self.tell_player_income(pid, of, &mut lines);
            match key {
                "faith" => {
                    let points = self.unused_great_person_faith(pid);
                    lines.add(PaidBy::UnclaimedPeople, points);
                    let peace = self.leader_peaceful_founder_faith(pid);
                    lines.add(PaidBy::Civilization, peace);
                    lines.add(PaidBy::Alliances, self.faith_from_an_allys_religion(pid));
                }
                "gold" => {
                    told.insert(key, self.gold_sources(pid, cities, books, lines));
                    continue;
                }
                "food" => {
                    told.insert(key, self.food_sources(cities, books, lines, output.food));
                    continue;
                }
                _ => {}
            }
            let mut sources = lines.told(Figure::Yield, of(&output));
            self.tell_districts(cities, books, of, districts, &mut sources);
            if key == "faith" {
                let saved = format!("{} Faith", figure(self.players[pid].faith));
                sources.facts.push(("Saved".to_string(), saved));
            }
            tell_best_city(cities, |at| of(&books[at].yields), &mut sources);
            told.insert(key, sources);
        }
    }

    /// How many Campuses there are and what the average one draws from what is
    /// beside it.
    fn tell_districts(
        &self,
        cities: &[&City],
        books: &[CityBooks],
        of: YieldOf,
        families: &[&'static str],
        sources: &mut StatSources,
    ) {
        for &family in families {
            let mut standing: BTreeMap<Name, usize> = BTreeMap::new();
            for city in cities {
                for (district, places) in &city.districts.0 {
                    if self.district_is_family(*district, Name::new(family)) {
                        *standing.entry(*district).or_default() += places.len();
                    }
                }
            }
            for (district, many) in standing {
                let paid: f64 = books
                    .iter()
                    .flat_map(|book| &book.notes.flat)
                    .filter(|(by, _)| *by == PaidBy::District(district))
                    .map(|(_, paid)| of(paid))
                    .sum();
                let average = signed(paid / many.max(1) as f64);
                let said = if many == 1 {
                    format!("1, adjacency {average}")
                } else {
                    format!("{many}, average adjacency {average}")
                };
                sources.facts.push((title(district.as_str()), said));
            }
        }
    }

    /// What is left to grow on, averaged over the cities.
    fn food_sources(
        &self,
        cities: &[&City],
        books: &[CityBooks],
        mut lines: Lines,
        made: f64,
    ) -> StatSources {
        let people: f64 = cities.iter().map(|city| f64::from(city.pop)).sum();
        let many = cities.len().max(1) as f64;
        let left = made - 2.0 * people;
        lines.add(PaidBy::Other, made - lines.sum());
        let mut sources = lines.shared_out(Figure::Yield, left / many, many);
        if people > 0.0 {
            sources.lines.push(StatLine {
                label: "Eaten by citizens".to_string(),
                count: 1,
                amount: -2.0 * people / many,
            });
        }
        let made = format!("{} a turn in all", figure(made));
        sources.facts.push(("Food made".to_string(), made));
        tell_worst_city(
            cities,
            |at| books[at].yields.food - 2.0 * f64::from(cities[at].pop),
            &mut sources,
        );
        sources
    }

    /// Gold a turn is what the last turn settled on, so what has changed since
    /// is a line of its own.
    fn gold_sources(
        &self,
        pid: usize,
        cities: &[&City],
        books: &[CityBooks],
        mut lines: Lines,
    ) -> StatSources {
        let player = &self.players[pid];
        let earned = lines.sum();
        let mut costs = vec![
            ("Unit upkeep", -self.unit_gold_maintenance(pid)),
            (
                "Building and district upkeep",
                -self.infrastructure_gold_maintenance(pid),
            ),
            ("Nuclear weapon upkeep", -self.nuclear_gold_maintenance(pid)),
            ("Trade deals", self.contracted_gold_per_turn(pid)),
        ];
        if self.in_anarchy(pid) {
            costs.push(("Lost to anarchy", -earned));
        } else {
            lines.add(PaidBy::Products, self.monopoly_bonuses(pid).0);
        }
        let mut sources = lines.shared_out(Figure::Yield, player.gold_per_turn, 1.0);
        let spent: f64 = costs.iter().map(|(_, amount)| amount).sum();
        let now: f64 = sources.lines.iter().map(|line| line.amount).sum::<f64>() + spent;
        costs.push((
            if self.observed_by.is_some() {
                "Reported by Civilization VI"
            } else {
                "Changed since the turn began"
            },
            player.gold_per_turn - now,
        ));
        costs.retain(|(_, amount)| amount.abs() > NOTHING);
        for (label, amount) in costs {
            sources.lines.push(StatLine {
                label: label.to_string(),
                count: 1,
                amount,
            });
        }
        sources
            .lines
            .sort_by_shared(|a, b| b.amount.total_cmp(&a.amount));
        let districts = ["commercial_hub", "harbor"];
        self.tell_districts(cities, books, |ys| ys.gold, &districts, &mut sources);
        let saved = format!("{} Gold", figure(player.gold));
        sources.facts.push(("Saved".to_string(), saved));
        sources
    }

    fn tell_production(
        &self,
        pid: usize,
        cities: &[&City],
        books: &[CityBooks],
        told: &mut BTreeMap<&'static str, StatSources>,
    ) {
        let mut beside = crate::obs::empire_output(self, pid);
        for book in books {
            beside.production -= book.yields.production;
        }
        self.production_sources(cities, books, beside, told);
    }

    /// The two of [`ProductionRates`]. `beside` is what the empire makes outside
    /// its `cities`.
    fn production_sources(
        &self,
        cities: &[&City],
        books: &[CityBooks],
        beside: Yields,
        told: &mut BTreeMap<&'static str, StatSources>,
    ) {
        let mut base = Lines::default();
        let mut extra = Lines::default();
        let mut made = 0.0;
        let mut effective = 0.0;
        let mut builds = Vec::new();
        let mut owns = Vec::new();
        for (city, book) in cities.iter().zip(books) {
            let order = city.queue.first();
            let mut toward = Speeds::default();
            let times = self.item_prod_mult_noted(city.owner, city.id, order, &mut toward);
            let (of_city, rate) = (book.own_production(), book.yields.production);
            let (added, multiplied) = toward.rates(stays);
            let own = of_city * added * multiplied;
            book.tell_own_production(&mut base);
            // What stays, and then what the rest puts on top of it.
            extra.add(PaidBy::Governors, (rate - of_city) * added * multiplied);
            let (_, all_multiplied) = toward.rates(|_| true);
            for (by, percent) in toward.added {
                if stays(by) {
                    base.add(by, of_city * percent / 100.0 * multiplied);
                } else {
                    extra.add(by, rate * percent / 100.0 * all_multiplied);
                }
            }
            for (by, percent) in toward.times {
                if stays(by) {
                    base.add(by, of_city * percent / 100.0);
                } else {
                    extra.add(by, rate * percent / 100.0 * added);
                }
            }
            made += own;
            owns.push(own);
            effective += rate * times;
            let building = order.map_or_else(|| "nothing".to_string(), build_name);
            let shown = if (rate * times - own).abs() < 0.05 {
                figure(own)
            } else {
                format!("{} → {}", figure(own), figure(rate * times))
            };
            let row = (format!("{} · {building}", city.name), shown);
            builds.push((rate * times - own, rate * times, row));
        }
        base.add(PaidBy::Host, beside.production);
        let made = made + beside.production;
        let effective = effective + beside.production;
        let mut sources = base.told(Figure::Yield, made);
        let production: YieldOf = PRODUCTION;
        self.tell_districts(
            cities,
            books,
            production,
            &["industrial_zone"],
            &mut sources,
        );
        if cities.len() > 1 {
            tell_best_city(cities, |at| owns[at], &mut sources);
        }
        told.insert("production", sources);

        let mut sources = extra.told(Figure::Yield, effective - made);
        sources.total = effective;
        sources.lines.insert(
            0,
            StatLine {
                label: "Base production".to_string(),
                count: 1,
                amount: made,
            },
        );
        builds.sort_by_shared(|a, b| b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1)));
        sources.list = list(
            if cities.len() == 1 {
                "Building now"
            } else {
                "Building now, base → effective"
            },
            builds.into_iter().map(|(_, _, row)| row).collect(),
            ("city", "cities"),
        );
        told.insert("production_effective", sources);
    }

    /// Loyalty, spare Housing and Happiness, each averaged over the cities.
    fn tell_averages(&self, cities: &[&City], told: &mut BTreeMap<&'static str, StatSources>) {
        if cities.is_empty() {
            return;
        }
        let many = cities.len() as f64;
        let average = |of: Figure,
                       paid: &dyn Fn(&City) -> Vec<(PaidBy, f64)>,
                       worth: &dyn Fn(&City) -> f64| {
            let mut lines = Lines::default();
            for city in cities {
                for (by, amount) in paid(city) {
                    lines.add(by, amount);
                }
            }
            let total: f64 = cities.iter().map(|city| worth(city)).sum();
            lines.add(PaidBy::Other, total - lines.sum());
            let mut sources = lines.shared_out(of, total / many, many);
            tell_worst_city(cities, |at| worth(cities[at]), &mut sources);
            sources
        };
        let loyalty = average(
            Figure::Loyalty,
            &|city| self.city_loyalty_sources(city),
            &|city| self.city_loyalty_per_turn(city),
        );
        told.insert("loyalty", loyalty);

        let happiness = average(
            Figure::Amenities,
            &|city| self.city_amenity_sources(city),
            &|city| self.city_amenity_surplus(city) as f64,
        );
        let mut least: Vec<&&City> = cities.iter().collect();
        least.sort_by_key_shared(|city| (self.city_amenity_surplus(city), city.id));
        let row = |city: &&&City| {
            let surplus = self.city_amenity_surplus(city);
            let mood = self.rules.parameters.happiness_at(surplus).name.as_str();
            let mood = title(mood).to_lowercase();
            let amount = signed(surplus as f64);
            (city.name.clone(), format!("{amount} · {mood}"))
        };
        let readings = cities
            .iter()
            .map(|city| (city.id, self.city_amenity_surplus(city)));
        let p10 = StatSources {
            total: crate::obs::tenth_percentile(readings.collect()).map_or(0.0, |(_, p10)| p10),
            list: list(
                "Least happy cities",
                least.iter().map(row).collect(),
                ("city", "cities"),
            ),
            ..StatSources::default()
        };
        told.insert("p10_happiness", p10);
        told.insert("happiness", happiness);

        let housing = average(
            Figure::Yield,
            &|city| {
                let from = self.city_housing_sources(city);
                let known = from.total();
                vec![
                    (PaidBy::Water, from.water),
                    (PaidBy::Buildings, from.buildings),
                    (PaidBy::Districts, from.districts),
                    (PaidBy::Improvements, from.improvements),
                    (PaidBy::Policies, from.civics),
                    (PaidBy::GreatPeople, from.great_people),
                    (PaidBy::GreatWorks, from.great_works),
                    (PaidBy::Era, from.starting_era),
                    (PaidBy::Government, from.other),
                    (PaidBy::Host, self.city_housing(city) - known),
                    (PaidBy::Population, -f64::from(city.pop)),
                ]
            },
            &|city| self.city_housing_headroom(city),
        );
        told.insert("housing", housing);
    }

    fn tell_tourism(&self, pid: usize, told: &mut BTreeMap<&'static str, StatSources>) {
        let (paid, _) = self.tourism_by_source(pid);
        let mut lines = Lines::default();
        for (by, amount) in paid {
            lines.add(by, amount);
        }
        let model = self.tourism_per_turn_model(pid);
        lines.add(PaidBy::EmpirePercent, model - lines.sum());
        let shown = self.tourism_per_turn(pid);
        lines.add(PaidBy::Host, shown - model);
        let mut sources = lines.told(Figure::Tourism, shown);
        for (who, many) in [
            ("Visiting tourists", self.foreign_tourists(pid)),
            ("Domestic tourists", self.domestic_tourists(pid)),
        ] {
            let many = many.to_string();
            sources.facts.push((who.to_string(), many));
        }
        told.insert("tourism", sources);
    }

    /// The figures that count something: cities, citizens, wonders and
    /// city-states.
    fn tell_counts(
        &self,
        pid: usize,
        cities: &[&City],
        told: &mut BTreeMap<&'static str, StatSources>,
    ) {
        let citizens: i32 = cities.iter().map(|city| city.pop).sum();
        let mut by_size: Vec<&&City> = cities.iter().collect();
        by_size.sort_by_key_shared(|city| (Reverse(city.pop), city.id));

        let taken = |city: &&&City| city.original_owner != pid;
        let captured = by_size.iter().filter(|city| taken(city)).count();
        let mut sources = StatSources {
            total: cities.len() as f64,
            ..StatSources::default()
        };
        for (label, many) in [
            ("Founded", cities.len() - captured),
            ("Taken from others", captured),
        ] {
            if many > 0 {
                sources.lines.push(plain_line(label, many as f64));
            }
        }
        let row = |city: &&&City| {
            let mut said = format!("size {}", city.pop);
            if self.city_has_palace(city) {
                said.push_str(" · capital");
            } else if taken(city) {
                let from = &self.players[city.original_owner].civ;
                said.push_str(&format!(" · from {from}"));
            }
            (city.name.clone(), said)
        };
        let rows = by_size.iter().map(row).collect();
        sources.list = list("Largest first", rows, ("city", "cities"));
        told.insert("cities", sources);

        let mut sources = StatSources {
            total: f64::from(citizens),
            ..StatSources::default()
        };
        if !cities.is_empty() {
            let average = f64::from(citizens) / cities.len() as f64;
            let average = format!("{} citizens", figure(average));
            sources.facts.push(("Average city".to_string(), average));
        }
        let row = |city: &&&City| (city.name.clone(), city.pop.to_string());
        let rows = by_size.iter().map(row).collect();
        sources.list = list("Citizens by city", rows, ("city", "cities"));
        told.insert("population", sources);

        let mut rows = Vec::new();
        for city in cities {
            for wonder in city.wonders.keys() {
                rows.push((title(wonder.as_str()), city.name.clone()));
            }
        }
        let sources = StatSources {
            total: rows.len() as f64,
            list: list("World wonders", rows, ("wonder", "wonders")),
            ..StatSources::default()
        };
        told.insert("wonders", sources);

        let mut rows = Vec::new();
        let follows = |minor: &&Player| {
            minor.is_city_state() && minor.alive && self.suzerain_of(minor.id) == Some(pid)
        };
        for minor in self.players.iter().filter(follows) {
            let kind = title(self.cs_type(&minor.civ));
            let envoys = self.envoys_at(pid, minor.id).max(0) as usize;
            let envoys = match envoys {
                1 => "1 envoy".to_string(),
                many => format!("{many} envoys"),
            };
            rows.push((minor.civ.clone(), format!("{kind} · {envoys}")));
        }
        let sources = StatSources {
            total: rows.len() as f64,
            list: list("City-states", rows, ("city-state", "city-states")),
            ..StatSources::default()
        };
        told.insert("suzerain", sources);
    }

    /// Units, military strength and nuclear weapons.
    fn tell_armies(&self, pid: usize, told: &mut BTreeMap<&'static str, StatSources>) {
        let power_table = UnitPowerTable::get(&self.rules);
        let mut kinds: BTreeMap<(Name, u8), (usize, f64)> = BTreeMap::new();
        for unit in self.units.values().filter(|unit| unit.owner == pid) {
            let kind = kinds.entry((unit.kind, unit.formation)).or_default();
            kind.0 += 1;
            kind.1 += self.unit_military_power(power_table, unit);
        }
        let name = |(kind, formation): (Name, u8)| match formation {
            0 => title(kind.as_str()),
            1 => format!("{} Corps", title(kind.as_str())),
            _ => format!("{} Army", title(kind.as_str())),
        };
        let mut units = StatSources::default();
        let mut strength = StatSources {
            total: self.military_power(pid),
            ..StatSources::default()
        };
        for (kind, (many, power)) in kinds {
            units.total += many as f64;
            units.lines.push(plain_line(&name(kind), many as f64));
            if power > NOTHING {
                let mut line = plain_line(&name(kind), power);
                line.count = many;
                strength.lines.push(line);
            }
        }
        let treasury = self.players[pid].gold.max(0.0) * MILITARY_TREASURY_SHARE;
        let known: f64 = strength.lines.iter().map(|line| line.amount).sum();
        let left = strength.total - known;
        let from_gold = treasury.min(left.max(0.0));
        for (label, amount) in [
            ("Gold in the treasury", from_gold),
            ("Reported by Civilization VI", left - from_gold),
        ] {
            if amount.abs() > NOTHING {
                strength.lines.push(plain_line(label, amount));
            }
        }
        for sources in [&mut units, &mut strength] {
            sources
                .lines
                .sort_by_shared(|a, b| b.amount.total_cmp(&a.amount));
        }
        told.insert("units", units);
        told.insert("military", strength);

        let held = |key: &str| {
            let counters = &self.players[pid].counters;
            counters.get(key).copied().unwrap_or(0).max(0) as f64
        };
        let mut nukes = StatSources::default();
        for (label, key) in [
            ("Nuclear devices", "project_effect:nuclear_devices"),
            (
                "Thermonuclear devices",
                "project_effect:thermonuclear_devices",
            ),
        ] {
            nukes.total += held(key);
            if held(key) > 0.0 {
                nukes.lines.push(plain_line(label, held(key)));
            }
        }
        told.insert("nukes", nukes);
    }

    /// The lines of the score, which every civilization can read of any other
    /// it has met, as in the game.
    pub(crate) fn score_sources(&self, pid: usize) -> StatSources {
        let mut sources = StatSources {
            total: self.score(pid) as f64,
            ..StatSources::default()
        };
        let labels: [&str; 11] = if self.is_arena() {
            ["Army", "Units", "", "", "", "", "", "", "", "", ""]
        } else {
            [
                "Buildings",
                "Foreign cities of its religion",
                "Era Score",
                "Civics",
                "Cities",
                "Districts",
                "Citizens",
                "Great People",
                "Religious beliefs",
                "Technologies",
                "Wonders",
            ]
        };
        let mut left = sources.total;
        for (label, points) in labels.into_iter().zip(self.score_lines(pid)) {
            left -= points as f64;
            if points != 0 {
                sources.lines.push(plain_line(label, points as f64));
            }
        }
        sources
            .lines
            .sort_by_shared(|a, b| b.amount.total_cmp(&a.amount));
        if left != 0.0 {
            sources
                .lines
                .push(plain_line("Reported by Civilization VI", left));
        }
        sources
    }
}

fn plain_line(label: &str, amount: f64) -> StatLine {
    StatLine {
        label: label.to_string(),
        count: 1,
        amount,
    }
}

/// `rows` as a list a box can hold, with how many are left out.
fn list(
    title: &'static str,
    mut rows: Vec<(String, String)>,
    (one, more): (&str, &str),
) -> Option<StatList> {
    if rows.is_empty() {
        return None;
    }
    if rows.len() > LONGEST_LIST {
        let left_out = rows.len() - (LONGEST_LIST - 1);
        rows.truncate(LONGEST_LIST - 1);
        let what = if left_out == 1 { one } else { more };
        rows.push((format!("and {left_out} more {what}"), String::new()));
    }
    Some(StatList { title, rows })
}

/// Names the city that makes most, where there is a choice.
fn tell_best_city(cities: &[&City], worth: impl Fn(usize) -> f64, sources: &mut StatSources) {
    if cities.len() < 2 {
        return;
    }
    let best = (0..cities.len()).max_by(|&a, &b| worth(a).total_cmp(&worth(b)).then(b.cmp(&a)));
    if let Some(best) = best.filter(|&best| worth(best) > NOTHING) {
        let said = format!("{} {}", cities[best].name, figure(worth(best)));
        sources.facts.push(("Best city".to_string(), said));
    }
}

fn tell_worst_city(cities: &[&City], worth: impl Fn(usize) -> f64, sources: &mut StatSources) {
    if cities.len() < 2 {
        return;
    }
    let worst = (0..cities.len()).min_by(|&a, &b| worth(a).total_cmp(&worth(b)).then(a.cmp(&b)));
    if let Some(worst) = worst {
        let said = format!("{} {}", cities[worst].name, signed(worth(worst)));
        sources.facts.push(("Lowest city".to_string(), said));
    }
}

/// What a city is building, by the name the game gives it.
fn build_name(item: &Item) -> String {
    match item {
        Item::Unit { unit } => title(unit.as_str()),
        Item::Formation { unit, formation } => {
            let size = if *formation >= 2 { "Army" } else { "Corps" };
            format!("{} {size}", title(unit.as_str()))
        }
        Item::Building { building } => title(building.as_str()),
        Item::District { district, .. } => title(district.as_str()),
        Item::Wonder { wonder, .. } => title(wonder.as_str()),
        Item::Repair { repair, .. } => format!("Repair {}", title(repair.as_str())),
        Item::Project { project } => title(project.as_str()),
        Item::Product { product } => title(product.as_str()),
    }
}

#[cfg(test)]
#[path = "stat_sources/tests.rs"]
mod tests;
