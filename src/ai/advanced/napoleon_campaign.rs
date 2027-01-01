//! Napoleon's campaign maxims: the second batch of opt-in genes, one per
//! maxim (operator, 2026-12-12: "add the next 20 best maxims as genes").
//!
//! The first batch (`napoleon_maxims.rs`) mostly re-scored single blows, and
//! five continuous batches (264,000 seats) read those genes near zero; the one
//! that earned its place on the default genome, `napoleon-war-needs-its-objective`,
//! decides a war rather than a blow. So this batch works on campaign decisions:
//!
//! - **Lent weights.** [`AdvancedAi::napoleon_lend_weights`] reads the campaign
//!   once a turn ([`CampaignRead`]) and lends the turn a few changed weights;
//!   [`AdvancedAi::napoleon_return_weights`] gives the genome's own back when
//!   the turn closes.
//!
//! In the three standard games this batch was probed on, 2 of 18 seats lost a
//! unit to a major, while every seat killed 15 to 106 hostile units, nearly
//! all barbarians' and city-states'. A maxim that spoke only in a major war
//! could hardly be told from zero there, so the tactical ones read *the field*: hostile soldiers in sight within six
//! tiles of a city or soldier of ours, whoever sent them, against our soldiers
//! within six tiles of those. "Outmatched by r" is a major at war with us
//! holding r times our power, or the field's hostile strength r times ours.
//!
//! | Maxim | Gene | When | What it lends |
//! |---|---|---|---|
//! | LVII | `napoleon-establishments-before-the-army` | at peace, no threat, no unfriendly neighbour over 1.5x our power | army floor x0.6 |
//! | XL | `napoleon-fortresses-spare-the-army` | at peace, no threat | army floor less 0.4 for the walled share of our cities |
//! | I | `napoleon-frontier-rests-on-nature` | at peace, rivals 10+ tiles off or behind water or mountains, first 60% of the game | army floor x0.5 |
//! | LIX | `napoleon-carries-the-entrenching-tool` | at peace, first 60% of the game | a Builder for every city |
//! | LVI | `napoleon-a-well-organised-system` | always | policy cards' production counts x1.5 |
//! | LXXVIII | `napoleon-studies-the-great-captains` | always | policy cards' science counts x1.5 |
//! | VI | `napoleon-sustains-the-offensive` | 1.3x the hostile strength in the field, or the power of the plan's target | muster at a third, more objective progress, less trade caution |
//! | X | `napoleon-inferior-avoids-the-battle` | outmatched by 1.25 | threatened tiles cost x2, more trade caution |
//! | XXIII | `napoleon-collects-when-surrounded` | two major wars, or a city threatened | muster at 0.9, cohesion x1.5 |
//! | XXVII | `napoleon-rallies-in-the-rear` | outmatched | wounded withdraw at 60, rejoin at 90 |
//! | XXX | `napoleon-makes-no-flank-march` | hostiles in the field | threatened tiles cost x1.8 |
//! | XXXIV | `napoleon-leaves-no-intervals` | hostiles in the field | cohesion x2 |
//! | XXXI | `napoleon-reserves-every-chance` | hostiles in the field, the odds between VI's and X's | a friend beside the soldier counts x3, more trade caution |
//! | XIX | `napoleon-turns-to-the-attack-with-care` | 16 Standard turns after a city was threatened | muster at 0.9, wounded withdraw at 60 and rejoin at 90 |
//! | XLII | `napoleon-sallies-from-the-lines` | a city threatened, not outmatched by 2 | half the threat cost, less trade and local-superiority caution |
//! | XLVII | `napoleon-arms-support-each-other` | hostiles in the field | screen x2, role spacing x1.5 |
//!
//! - **Ground.** XXXV `napoleon-camps-protect-each-other` credits a city site
//!   four or five tiles from a city of ours and debits one beyond six; XXIV
//!   `napoleon-camps-away-from-the-enemy` debits a site within seven tiles of
//!   an unfriendly major's city, twice as much at war, or within four of a
//!   hostile soldier in the field.
//! - **War.** XXXI also holds a declaration on a
//!   major below 1.5x its power or beside another major war; XIX holds one
//!   while a city of ours is threatened or was hit within 16 Standard turns.
//!   Neither holds a war against a rival about to win.
//! - **The plan.** XII `napoleon-keeps-one-line` keeps a strategy for 24
//!   Standard turns before another peaceful one replaces it; XVIII
//!   `napoleon-marches-to-meet-it` does not turn the plan to Recovery for a
//!   land threat the soldiers within four tiles of the city outweigh 1.3 to 1.
//!   That comparison cannot dismiss a warship in reach of the city.
//!
//! Every gene is off by default, and with all of them off nothing here runs.

use super::{AdvancedAi, GrandStrategy, StrategicPlan};
use crate::ai::Weights;
use crate::game::{Game, Unit};
use crate::think;
use crate::Pos;

/// A rival whose nearest city is this close is a neighbour.
pub(crate) const NEIGHBOUR_RADIUS: i32 = 10;
/// I: rivals no closer than this leave the frontier to the ground.
pub(crate) const FAR_FRONTIER: i32 = 10;
/// I: water or mountain tiles on the way to the nearest rival city that make
/// the frontier a natural one.
pub(crate) const BARRIER_TILES: usize = 2;
/// I, LIX: the share of the game in which they act.
pub(crate) const OPENING_SHARE: f64 = 0.6;
/// LIX: Builders wanted for every city.
pub(crate) const BUILDERS_PER_CITY: f64 = 1.0;
/// The field: how near a hostile soldier stands to a city or soldier of ours.
pub(crate) const FIELD_RADIUS: i32 = 6;
/// X: the strength over ours that outmatches us.
pub(crate) const OUTMATCHED: f64 = 1.25;
/// XLII: the strength over ours that keeps us inside the lines.
pub(crate) const BESIEGED_TOO_WELL: f64 = 2.0;
/// VI: our strength over the enemy's that sustains an offensive.
pub(crate) const OFFENSIVE_RATIO: f64 = 1.3;
/// LVI, LXXVIII: how much more a policy card's production and science count.
pub(crate) const ESTABLISHMENT_SHARE: f64 = 1.5;
/// XXIV: how near an unfriendly city makes a site a surprise waiting to happen.
pub(crate) const SURPRISE_RADIUS: i32 = 7;
/// XXIV: how near a hostile soldier in the field does.
pub(crate) const RAID_RADIUS: i32 = 4;
/// XXXI: our power over the target's before we declare.
pub(crate) const EVERY_CHANCE_RATIO: f64 = 1.5;
/// XXXI: reduced power ratio for an assigned Domination seat on planning
/// rules so committed conquerors do not hold declarations all game at
/// 1.35x-1.49x odds while avoiding outmatched wars against Immortal cheats.
pub(crate) const DOMINATION_CHANCE_RATIO: f64 = 1.35;
/// XXXI: staged Domination power ratio once the offensive army already stands
/// staged on the target city's border, preventing denounced armies from
/// idling while the target mobilizes.
pub(crate) const DOMINATION_STAGED_CHANCE_RATIO: f64 = 1.15;
/// XVIII: our soldiers near the city over the hostile ones.
pub(crate) const MEET_IT_RATIO: f64 = 1.3;
/// XVIII: how near the city counts.
pub(crate) const MEET_IT_RADIUS: i32 = 4;
/// XIX and XII: Standard-speed turns, scaled by `Game::standard_duration`.
pub(crate) const RECENT_BLOW_TURNS: u32 = 16;
pub(crate) const LINE_TURNS: u32 = 24;

/// One turn's reading of the campaign, from the seat's own observed board.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CampaignRead {
    pub(crate) cities: usize,
    /// Cities of ours whose outer defences stand.
    pub(crate) walled: usize,
    pub(crate) power: f64,
    /// The strongest unfriendly major with a city near ours, at peace with us.
    pub(crate) neighbour_power: f64,
    /// The frontier is far, or water or mountains cover it.
    pub(crate) natural_frontier: bool,
    /// Majors we are at war with, and the strongest one's power.
    pub(crate) enemies: usize,
    pub(crate) enemy_power: f64,
    /// Hostile soldiers' strength in the field, and that of ours near them.
    pub(crate) field_hostile: f64,
    pub(crate) field_ours: f64,
    /// Where those hostile soldiers stand.
    pub(crate) hostile_posts: Vec<Pos>,
    pub(crate) threatened: bool,
    /// A city of ours was threatened within [`RECENT_BLOW_TURNS`].
    pub(crate) lately_threatened: bool,
    /// The power of the owner of the plan's target city, at war with us.
    pub(crate) target_power: Option<f64>,
    pub(crate) turn: u32,
    pub(crate) max_turns: u32,
}

impl CampaignRead {
    fn at_peace(&self) -> bool {
        self.enemies == 0 && !self.threatened
    }

    fn in_the_field(&self) -> bool {
        self.field_hostile > 0.0
    }

    /// A major at war with us, or the hostile soldiers in the field, hold
    /// more than `ratio` times our strength.
    fn outmatched(&self, ratio: f64) -> bool {
        (self.enemies > 0 && self.enemy_power > ratio * self.power)
            || self.field_hostile > ratio * self.field_ours
    }

    /// We hold [`OFFENSIVE_RATIO`] times the hostile soldiers in the field, or
    /// the power of the plan's target, at war with us.
    fn on_the_offensive(&self) -> bool {
        (self.in_the_field() && self.field_ours >= OFFENSIVE_RATIO * self.field_hostile)
            || self
                .target_power
                .is_some_and(|theirs| self.power >= OFFENSIVE_RATIO * theirs)
    }

    fn opening(&self) -> bool {
        f64::from(self.turn) < OPENING_SHARE * f64::from(self.max_turns)
    }
}

/// What the campaign genes keep between turns.
#[derive(Clone, Debug, Default)]
pub(crate) struct CampaignState {
    /// The genome's own weights, while a turn plays lent ones.
    lent: Option<Box<Weights>>,
    /// XII: the strategy in force and the turn it took over.
    line: Option<(GrandStrategy, u32)>,
    /// XXIV: where the hostile soldiers in the field stand this turn.
    hostile_posts: Vec<Pos>,
    /// XIX: the last turn the plan named a threatened city.
    threatened_at: Option<u32>,
    /// The maxims that set the last turn's weights, for the journal.
    spoke: Vec<&'static str>,
}

impl AdvancedAi {
    fn napoleon_lends(&self) -> bool {
        self.victory_planning
            || self.napoleon_establishments_before_the_army
            || self.napoleon_fortresses_spare_the_army
            || self.napoleon_frontier_rests_on_nature
            || self.napoleon_carries_the_entrenching_tool
            || self.napoleon_sustains_the_offensive
            || self.napoleon_inferior_avoids_the_battle
            || self.napoleon_collects_when_surrounded
            || self.napoleon_rallies_in_the_rear
            || self.napoleon_makes_no_flank_march
            || self.napoleon_leaves_no_intervals
            || self.napoleon_sallies_from_the_lines
            || self.napoleon_arms_support_each_other
            || self.napoleon_a_well_organised_system
            || self.napoleon_studies_the_great_captains
            || self.napoleon_turns_to_the_attack_with_care
            || self.napoleon_reserves_every_chance
            || self.napoleon_camps_away_from_the_enemy
    }

    fn rival_majors(g: &Game, pid: usize) -> impl Iterator<Item = usize> + '_ {
        g.players
            .iter()
            .filter(move |other| {
                other.id != pid && other.alive && other.is_major() && g.has_met(pid, other.id)
            })
            .map(|other| other.id)
    }

    /// The nearest pair of a city at `own` and one of `other`'s (live or
    /// remembered by `pid`), as (distance, ours, theirs).
    fn nearest_cities(g: &Game, pid: usize, own: &[Pos], other: usize) -> Option<(i32, Pos, Pos)> {
        let mut theirs: Vec<Pos> = g
            .player_city_ids(other)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if let Some(seat) = g.players.get(pid) {
            for remembered in seat.remembered_cities.values() {
                if remembered.owner == other && !theirs.contains(&remembered.pos) {
                    theirs.push(remembered.pos);
                }
            }
        }
        let first = (*own.first()?, *theirs.first()?);
        let mut nearest = (g.wdist(first.0, first.1), first.0, first.1);
        for &ours in own {
            for &their in &theirs {
                // A pair farther apart is only told to be so, and loses either way.
                let distance = g.wdist_capped(ours, their, nearest.0);
                nearest = nearest.min((distance, ours, their));
            }
        }
        Some(nearest)
    }

    fn friendly(g: &Game, pid: usize, other: usize) -> bool {
        g.are_friends(pid, other) || g.alliance_with(pid, other).is_some()
    }

    /// Whether `other` has a visible land soldier within [`NEIGHBOUR_RADIUS`]
    /// of any city in `own_positions`.
    fn rival_soldier_near_cities(
        g: &Game,
        pid: usize,
        other: usize,
        own_positions: &[Pos],
        visible: &crate::world::TileBits,
    ) -> bool {
        g.units.values().any(|unit| {
            unit.owner == other
                && Self::napoleon_land_soldier(g, unit)
                && g.sees(visible, unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && own_positions.iter().any(|ours| {
                    g.wdist_capped(*ours, unit.pos, NEIGHBOUR_RADIUS + 1) <= NEIGHBOUR_RADIUS
                })
        })
    }

    /// I: water and impassable tiles on a straight walk from `from` to `to`.
    fn barrier_tiles(g: &Game, from: Pos, to: Pos) -> usize {
        let mut at = from;
        let mut barred = 0;
        for _ in 0..g.wdist(from, to).max(0) {
            let Some(next) = g
                .nbrs(at)
                .into_iter()
                .min_by_key(|pos| (g.wdist(*pos, to), *pos))
            else {
                break;
            };
            at = next;
            if at == to {
                break;
            }
            if g.map
                .get(at)
                .is_some_and(|tile| g.rules.is_water(tile) || !g.rules.is_passable(tile))
            {
                barred += 1;
            }
        }
        barred
    }

    pub(crate) fn napoleon_campaign_read(
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> CampaignRead {
        let own = g.player_city_ids(pid);
        let mut read = CampaignRead {
            cities: own.len(),
            walled: own.iter().filter(|cid| g.cities[cid].wall_hp > 0).count(),
            power: g.military_power(pid),
            natural_frontier: true,
            threatened: plan.threatened_city.is_some(),
            target_power: plan
                .target_city
                .and_then(|cid| g.cities.get(&cid))
                .filter(|city| city.owner != pid && g.is_at_war(pid, city.owner))
                .map(|city| g.military_power(city.owner)),
            turn: g.turn,
            max_turns: g.max_turns,
            ..CampaignRead::default()
        };
        let own_positions: Vec<Pos> = own.iter().map(|cid| g.cities[cid].pos).collect();
        let visible = g.player_vision_frame(pid);
        for other in Self::rival_majors(g, pid) {
            let power = g.military_power(other);
            let at_war = g.is_at_war(pid, other);
            if at_war {
                read.enemies += 1;
                read.enemy_power = read.enemy_power.max(power);
            }
            let friendly = Self::friendly(g, pid, other);
            let soldier_near = !at_war
                && !friendly
                && Self::rival_soldier_near_cities(g, pid, other, &own_positions, &visible);
            if soldier_near {
                read.neighbour_power = read.neighbour_power.max(power);
                read.natural_frontier = false;
            }
            let Some((distance, ours, theirs)) =
                Self::nearest_cities(g, pid, &own_positions, other)
            else {
                // On a live board a met rival's cities stay hidden under fog until
                // explored. Do not assume an uncharted non-friendly rival sits behind
                // a natural barrier, and count its power when it is hostile or met
                // before ocean-crossing (same-continent contact).
                if !friendly {
                    read.natural_frontier = false;
                    let pre_ocean_contact =
                        !crate::ai::BasicAi::naval_recon_can_cross_ocean(g, pid)
                            && !crate::ai::BasicAi::naval_recon_can_cross_ocean(g, other);
                    if !at_war && (Self::border_rival_hostile(g, pid, other) || pre_ocean_contact) {
                        read.neighbour_power = read.neighbour_power.max(power);
                    }
                }
                continue;
            };
            if distance <= NEIGHBOUR_RADIUS && !at_war && !friendly {
                read.neighbour_power = read.neighbour_power.max(power);
            }
            if distance < FAR_FRONTIER && Self::barrier_tiles(g, ours, theirs) < BARRIER_TILES {
                read.natural_frontier = false;
            }
        }
        (read.field_hostile, read.field_ours, read.hostile_posts) = Self::napoleon_field(g, pid);
        read
    }

    /// The strength of the hostile soldiers in sight within [`FIELD_RADIUS`]
    /// of a city or soldier of ours, of our soldiers that near to them, and
    /// where the hostile ones stand.
    pub(crate) fn napoleon_field(g: &Game, pid: usize) -> (f64, f64, Vec<Pos>) {
        let strength =
            |unit: &Unit| crate::game::effective_strength(g.unit_strength(unit, false), unit.hp);
        let ours: Vec<(Pos, f64)> = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && Self::napoleon_land_soldier(g, unit))
            .map(|unit| (unit.pos, strength(unit)))
            .collect();
        let posts: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .chain(ours.iter().map(|(pos, _)| *pos))
            .collect();
        let near = |a: Pos, b: Pos| g.wdist_capped(a, b, FIELD_RADIUS + 1) <= FIELD_RADIUS;
        let visible = g.player_vision_frame(pid);
        let mut at = Vec::new();
        let mut hostile = 0.0;
        for unit in g.units.values() {
            if unit.owner != pid
                && g.is_at_war(pid, unit.owner)
                && g.sees(&visible, unit.pos)
                && Self::napoleon_land_soldier(g, unit)
                && g.unit_visible_to(unit.id, pid)
                && posts.iter().any(|post| near(*post, unit.pos))
            {
                hostile += strength(unit);
                at.push(unit.pos);
            }
        }
        let near_them = ours
            .iter()
            .filter(|(pos, _)| at.iter().any(|enemy| near(*pos, *enemy)))
            .map(|(_, strength)| strength)
            .sum();
        (hostile, near_them, at)
    }

    /// The weights the campaign genes lend for one reading. Returns the
    /// maxims that spoke.
    pub(crate) fn napoleon_lent(&self, read: &CampaignRead, w: &mut Weights) -> Vec<&'static str> {
        let mut spoke = Vec::new();
        if read.cities == 0 {
            return spoke;
        }
        // LVII: establishments first, while nobody near is strong enough to
        // make us pay for it.
        if self.napoleon_establishments_before_the_army
            && read.at_peace()
            && read.neighbour_power <= 1.5 * read.power
        {
            w.mil_per_city *= 0.6;
            spoke.push("LVII");
        }
        // XL: a walled city holds itself for a while.
        if self.napoleon_fortresses_spare_the_army && read.at_peace() && read.walled > 0 {
            let share = read.walled as f64 / read.cities as f64;
            w.mil_per_city = (w.mil_per_city - 0.4 * share).max(0.3);
            spoke.push("XL");
        }
        // I: deserts, mountains and water are the first frontier guard.
        if self.napoleon_frontier_rests_on_nature
            && read.at_peace()
            && read.natural_frontier
            && read.opening()
        {
            w.mil_per_city *= 0.5;
            spoke.push("I");
        }
        // LIX: the soldier is never without his entrenching-tool.
        if self.napoleon_carries_the_entrenching_tool
            && read.at_peace()
            && read.opening()
            && w.builder_per_city < BUILDERS_PER_CITY
        {
            w.builder_per_city = BUILDERS_PER_CITY;
            spoke.push("LIX");
        }
        // LVI: a good general, a well-organised system, effective
        // establishments.
        if self.napoleon_a_well_organised_system {
            w.pol_production *= ESTABLISHMENT_SHARE;
            spoke.push("LVI");
        }
        // LXXVIII: read again and again the campaigns of the great captains.
        if self.napoleon_studies_the_great_captains {
            w.pol_science *= ESTABLISHMENT_SHARE;
            spoke.push("LXXVIII");
        }
        // VI: an offensive begun is kept up.
        if self.napoleon_sustains_the_offensive && read.on_the_offensive() {
            w.muster_readiness = w.muster_readiness.min(0.34);
            w.objective_progress *= 1.6;
            w.trade_caution *= 0.7;
            spoke.push("VI");
        }
        // X: the weaker army declines the general action. Victory-planning seats
        // guard this with `!read.threatened` so outmatched field armies preserve
        // strength without cancelling Maxim XLII's city-sally defense under siege.
        if (self.napoleon_inferior_avoids_the_battle && read.outmatched(OUTMATCHED))
            || (self.plays_planning_rules() && read.outmatched(OUTMATCHED) && !read.threatened)
        {
            w.trade_caution *= 1.6;
            w.mv_threat *= 2.0;
            spoke.push("X");
        }
        // XXXI: an even battle is given with every chance reserved.
        if self.napoleon_reserves_every_chance
            && read.in_the_field()
            && !read.on_the_offensive()
            && !read.outmatched(OUTMATCHED)
        {
            w.mv_support *= 3.0;
            w.trade_caution *= 1.3;
            spoke.push("XXXI");
        }
        // XXIII: threatened on several sides, collect everything.
        if self.napoleon_collects_when_surrounded && (read.enemies >= 2 || read.threatened) {
            w.muster_readiness = w.muster_readiness.max(0.9);
            w.cohesion *= 1.5;
            spoke.push("XXIII");
        }
        // XXVII: the beaten rally far enough back to recover.
        if self.napoleon_rallies_in_the_rear && read.outmatched(1.0) {
            w.withdraw_hp = w.withdraw_hp.max(60.0);
            w.rejoin_hp = w.rejoin_hp.max(90.0);
            spoke.push("XXVII");
        }
        // XXX: no march across the front of an army in position.
        if self.napoleon_makes_no_flank_march && read.in_the_field() {
            w.mv_threat *= 1.8;
            spoke.push("XXX");
        }
        // XXXIV: no gap for the enemy to enter by.
        if self.napoleon_leaves_no_intervals && read.in_the_field() {
            w.cohesion *= 2.0;
            spoke.push("XXXIV");
        }
        // XLII: do not wait for the besieger inside the lines.
        if self.napoleon_sallies_from_the_lines
            && read.threatened
            && !read.outmatched(BESIEGED_TOO_WELL)
        {
            w.local_superiority *= 0.3;
            w.mv_threat *= 0.5;
            w.trade_caution *= 0.7;
            spoke.push("XLII");
        }
        // XIX: from the defensive to the offensive, one of the most delicate
        // operations in war.
        if self.napoleon_turns_to_the_attack_with_care && read.lately_threatened && !read.threatened
        {
            w.muster_readiness = w.muster_readiness.max(0.9);
            w.withdraw_hp = w.withdraw_hp.max(60.0);
            w.rejoin_hp = w.rejoin_hp.max(90.0);
            spoke.push("XIX");
        }
        // XLVII: the arms are nothing without each other.
        if self.napoleon_arms_support_each_other && read.in_the_field() {
            w.screen *= 2.0;
            w.role_spacing *= 1.5;
            spoke.push("XLVII");
        }
        spoke
    }

    /// Reads the campaign and lends the turn its weights.
    pub(crate) fn napoleon_lend_weights(&mut self, g: &Game, pid: usize, plan: &StrategicPlan) {
        if !self.napoleon_lends() || self.napoleon_campaign.lent.is_some() {
            return;
        }
        let mut read = Self::napoleon_campaign_read(g, pid, plan);
        if read.threatened {
            self.napoleon_campaign.threatened_at = Some(g.turn);
        }
        read.lately_threatened = self.napoleon_campaign.threatened_at.is_some_and(|turn| {
            turn <= g.turn && g.turn - turn <= g.standard_duration(RECENT_BLOW_TURNS)
        });
        self.napoleon_campaign.hostile_posts = std::mem::take(&mut read.hostile_posts);
        let mut lent = self.base.w.clone();
        let spoke = self.napoleon_lent(&read, &mut lent);
        if spoke != self.napoleon_campaign.spoke {
            let maxims = if spoke.is_empty() {
                "no maxim".to_string()
            } else {
                spoke.join(", ")
            };
            think!(self.journal(), Strategy, Strategy,
                   "Napoleon's campaign maxims: {maxims}";
                   "napoleon-campaign: our power {:.0}, strongest enemy {:.0} of {}, strongest \
                    unfriendly neighbour {:.0}; field {:.0} against our {:.0}; {} of {} cities \
                    walled; army floor {:.2} a city",
                   read.power, read.enemy_power, read.enemies, read.neighbour_power,
                   read.field_hostile, read.field_ours, read.walled, read.cities,
                   lent.mil_per_city);
        }
        let silent = spoke.is_empty();
        self.napoleon_campaign.spoke = spoke;
        if silent {
            return;
        }
        let own = std::mem::replace(&mut self.base.w, lent);
        self.napoleon_campaign.lent = Some(Box::new(own));
    }

    /// Gives the genome its own weights back when the turn closes.
    pub(crate) fn napoleon_return_weights(&mut self) {
        if let Some(own) = self.napoleon_campaign.lent.take() {
            self.base.w = *own;
        }
    }

    /// Precompute `(city_pos, per_tile_penalty)` for every unfriendly rival major
    /// city so a multi-site settlement scan asks diplomacy once instead of per site.
    pub(super) fn napoleon_unfriendly_cities(&self, g: &Game, pid: usize) -> Vec<(Pos, f64)> {
        if !self.napoleon_camps_away_from_the_enemy {
            return Vec::new();
        }
        let mut unfriendly = Vec::new();
        for other in Self::rival_majors(g, pid) {
            if Self::friendly(g, pid, other) {
                continue;
            }
            let tile = if g.is_at_war(pid, other) { 8.0 } else { 4.0 };
            for city in g.cities.values() {
                if city.owner == other {
                    unfriendly.push((city.pos, tile));
                }
            }
        }
        unfriendly
    }

    /// [`Self::napoleon_site_credit`] reusing the scan's precomputed own-city
    /// nearest distance and unfriendly rival city list.
    pub(super) fn napoleon_site_credit_for_scan(
        &self,
        g: &Game,
        pos: Pos,
        nearest_own_city: Option<i32>,
        unfriendly_cities: &[(Pos, f64)],
    ) -> f64 {
        let mut credit = 0.0;
        if self.napoleon_camps_protect_each_other {
            // `wdist_capped(pos, city, 12)` returns `distance.min(13)`.
            let support = nearest_own_city.map(|d| d.min(13));
            credit += match support {
                Some(4 | 5) => 12.0,
                Some(distance) if distance > 6 => -6.0 * f64::from(distance - 6),
                _ => 0.0,
            };
        }
        if self.napoleon_camps_away_from_the_enemy {
            credit -= unfriendly_cities
                .iter()
                .map(|&(city_pos, tile)| {
                    let away = g.wdist_capped(pos, city_pos, SURPRISE_RADIUS + 1);
                    tile * f64::from(SURPRISE_RADIUS + 1 - away.min(SURPRISE_RADIUS + 1))
                })
                .fold(0.0, f64::max);
            credit -= self
                .napoleon_campaign
                .hostile_posts
                .iter()
                .map(|post| {
                    let away = g.wdist_capped(pos, *post, RAID_RADIUS + 1);
                    6.0 * f64::from(RAID_RADIUS + 1 - away.min(RAID_RADIUS + 1))
                })
                .fold(0.0, f64::max);
        }
        credit
    }

    /// XXXV and XXIV: what a city site is worth for its support and its
    /// distance from the enemy. Zero with both genes off.
    pub(crate) fn napoleon_site_credit(&self, g: &Game, pid: usize, pos: Pos) -> f64 {
        let mut credit = 0.0;
        if self.napoleon_camps_protect_each_other {
            let support = g
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .map(|city| g.wdist_capped(pos, city.pos, 12))
                .min();
            credit += match support {
                Some(4 | 5) => 12.0,
                Some(distance) if distance > 6 => -6.0 * f64::from(distance - 6),
                _ => 0.0,
            };
        }
        if self.napoleon_camps_away_from_the_enemy {
            credit -= Self::rival_majors(g, pid)
                .filter(|other| !Self::friendly(g, pid, *other))
                .flat_map(|other| {
                    let tile = if g.is_at_war(pid, other) { 8.0 } else { 4.0 };
                    g.cities
                        .values()
                        .filter(move |city| city.owner == other)
                        .map(move |city| {
                            let away = g.wdist_capped(pos, city.pos, SURPRISE_RADIUS + 1);
                            tile * f64::from(SURPRISE_RADIUS + 1 - away.min(SURPRISE_RADIUS + 1))
                        })
                })
                .fold(0.0, f64::max);
            credit -= self
                .napoleon_campaign
                .hostile_posts
                .iter()
                .map(|post| {
                    let away = g.wdist_capped(pos, *post, RAID_RADIUS + 1);
                    6.0 * f64::from(RAID_RADIUS + 1 - away.min(RAID_RADIUS + 1))
                })
                .fold(0.0, f64::max);
        }
        credit
    }

    /// XXXI and XIX: whether a declaration of war on `target` waits.
    /// `false` with both genes off, on a city-state, and on a rival about
    /// to win.
    pub(crate) fn napoleon_waits_to_declare(&self, g: &Game, pid: usize, target: usize) -> bool {
        if !(self.napoleon_reserves_every_chance || self.napoleon_turns_to_the_attack_with_care)
            || g.players.get(target).is_none_or(|player| player.is_minor)
            || self.urgent_victory_threat(g, target)
        {
            return false;
        }
        let power = g.military_power(pid);
        let staged_domination = self.plays_planning_rules()
            && self.active_victory_target(g) == Some(super::VictoryTarget::Domination)
            && self
                .plan
                .as_ref()
                .and_then(|plan| plan.target_city)
                .and_then(|cid| g.cities.get(&cid))
                .is_some_and(|city| {
                    city.owner == target
                        && self.campaign_staged_for_war(g, pid, target, city.pos, true)
                });
        let ratio = if staged_domination {
            DOMINATION_STAGED_CHANCE_RATIO
        } else if self.plays_planning_rules()
            && self.active_victory_target(g) == Some(super::VictoryTarget::Domination)
        {
            DOMINATION_CHANCE_RATIO
        } else {
            EVERY_CHANCE_RATIO
        };
        let no_front = self.no_front_rivals(g, pid);
        let another_front_war = Self::rival_majors(g, pid)
            .any(|other| other != target && g.is_at_war(pid, other) && !no_front.contains(&other));
        let reason = if self.napoleon_reserves_every_chance
            && (power < ratio * g.military_power(target) || another_front_war)
        {
            Some("XXXI: the odds are not yet ours")
        } else if self.napoleon_turns_to_the_attack_with_care
            && (self.planned_threatened_city(g, pid).is_some()
                || g.player_city_ids(pid).into_iter().any(|cid| {
                    let hit = g.cities[&cid].last_attacked;
                    hit > 0 && g.turn.saturating_sub(hit) <= g.standard_duration(RECENT_BLOW_TURNS)
                }))
        {
            Some("XIX: we are still on the defensive")
        } else {
            None
        };
        if let Some(reason) = reason {
            think!(self.journal(), Diplomacy, Decision,
                   "Holding the declaration on {}", g.players[target].civ;
                   "napoleon-campaign {reason}; our power {power:.0}, theirs {:.0}",
                   g.military_power(target));
        }
        reason.is_some()
    }

    /// XII: keeps the strategy in force until it has had its turns. Recovery
    /// and Conquest come and go as the board demands.
    pub(crate) fn napoleon_keep_the_line(&mut self, g: &Game, next: &mut StrategicPlan) {
        if !self.napoleon_keeps_one_line {
            return;
        }
        let urgent = |strategy: GrandStrategy| {
            matches!(strategy, GrandStrategy::Recovery | GrandStrategy::Conquest)
        };
        match self.napoleon_campaign.line {
            Some((line, since)) if g.turn >= since => {
                if next.strategy == line {
                    return;
                }
                if !urgent(next.strategy)
                    && !urgent(line)
                    && g.turn - since < g.standard_duration(LINE_TURNS)
                {
                    think!(self.journal(), Strategy, Decision,
                           "Keeping to {}", line.as_str();
                           "napoleon-keeps-one-line: {} would replace it after {} turns",
                           next.strategy.as_str(), g.turn - since);
                    next.strategy = line;
                    return;
                }
                self.napoleon_campaign.line = Some((next.strategy, g.turn));
            }
            _ => self.napoleon_campaign.line = Some((next.strategy, g.turn)),
        }
    }

    /// XVIII: whether the soldiers near a threatened city already outweigh
    /// the hostile ones, so the plan need not turn to Recovery for it.
    pub(crate) fn napoleon_meets_the_threat(&self, g: &Game, pid: usize, cid: u32) -> bool {
        if !self.napoleon_marches_to_meet_it {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        let visible = g.player_vision_frame(pid);
        let (mut ours, mut theirs) = (0.0, 0.0);
        for unit in g.units.values() {
            if !Self::napoleon_land_soldier(g, unit)
                || g.wdist_capped(unit.pos, city.pos, MEET_IT_RADIUS + 1) > MEET_IT_RADIUS
            {
                continue;
            }
            let strength = crate::game::effective_strength(g.unit_strength(unit, false), unit.hp);
            if unit.owner == pid {
                ours += strength;
            } else if g.is_at_war(pid, unit.owner)
                && g.sees(&visible, unit.pos)
                && g.unit_visible_to(unit.id, pid)
            {
                theirs += strength;
            }
        }
        if theirs <= 0.0 || ours < MEET_IT_RATIO * theirs {
            return false;
        }
        // A fleet alone never passes the land comparison. Seeing one enemy
        // Scout beside it must not suddenly make the same fleet harmless.
        // Check the next attack against this city, since a nearby ship
        // might be stranded in a lake.
        !g.units.values().any(|unit| {
            let spec = &g.rules.units[unit.kind];
            spec.domain.as_deref() == Some("sea")
                && spec.class == "military"
                && unit.owner != pid
                && g.wdist_capped(unit.pos, city.pos, MEET_IT_RADIUS + 1) <= MEET_IT_RADIUS
                && g.is_at_war(pid, unit.owner)
                && g.sees(&visible, unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && g.attack_reach(unit.id).binary_search(&city.pos).is_ok()
        })
    }
}

#[cfg(test)]
mod tests;
