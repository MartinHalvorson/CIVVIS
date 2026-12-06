//! `foreign-site-buys-the-open-border`: a held Great Person whose only legal
//! sites lie behind a closed border buys one Open Borders grant there.
//!
//! Two Civilization VI Great Scientists cannot be used on the seat's own
//! ground alone:
//!
//! - **Margaret Mead** (Babylon DLC, Atomic era; 1000 Science and 1000
//!   Culture, about 500 each on Online) activates only on a completed Campus
//!   of a FOREIGN civilization that is not hostile and lets us in (Open
//!   Borders or an Alliance), or of a city-state we are Suzerain of. Her row
//!   reads `ActionRequiresCompletedDistrictType="DISTRICT_CAMPUS"
//!   ActionRequiresOwnedTile="false" ActionRequiresNonHostileTerritory="True"`,
//!   and our own Campuses never qualify.
//! - **Charles Darwin** activates on or beside a natural wonder
//!   (`ActionRequiresOnOrAdjacentNaturalWonder="true"`, owner free).
//!
//! The control mod exports only the activation plots we own (a foreign
//! highlight caused endless MOVE_TOs), so the mirror reads either person as a
//! need with no plot, and the Lua driver walks to a raw highlight only when
//! the host pathfinder reaches it. Without passage it never does: on live
//! T7/T8 runs of 2026-11-26 Mead stood idle t143-t178 (Ethiopia,
//! civvis-t7-20261126T180657Z) and t147-t193 (Russia,
//! civvis-t8-20261126T094623Z) beside 6-9 of our own completed Campuses,
//! with no Open Borders from any of the five majors and no Campus city-state
//! of ours; Darwin stood idle t132-t206 (civvis-t7-20261126T230955Z-cont1)
//! with every known natural wonder inside Brazil, Sweden or Persia. Where a
//! site was open — Palenque or Hattusa as our city-state, an Inca grant, an
//! unowned tile beside Pamukkale or Lake Retba — the person walked there by
//! itself and activated.
//!
//! With the gene on, while the seat holds such a person (any victory lane)
//! and none of that person's known sites is reachable, the seat buys ONE
//! Open Borders grant: from the met, living, not-at-war major whose site
//! tile lies nearest our cities (the mirror does not place Great People on
//! its board, so their own tile is not known here), the next-nearest if that
//! one will not sell. The grant is priced and filtered exactly as the
//! culture lane's ([`AdvancedAi::lump_open_borders_quote`], the culture and
//! science denial filters, `passage-waits-past-the-opening`'s hold,
//! [`AdvancedAi::open_borders_affordable`]'s reserve), with the view's hidden
//! civics revealed for the purchase and restored after it
//! ([`AdvancedAi::reveal_enforcing_civics`]), save one exception: the
//! passage gate's military hold is waived for a declared friend or an ally.
//! The gate answers rivals that declared war right after granting passage,
//! all nine Unfriendly; a friend or ally cannot declare while that bond
//! stands. The first armed live game (civvis-t7-20261127T075243Z, Deity) left
//! Mead idle from t132 beside England and Ethiopia, both friends, at 1.9 to
//! 5.3 times our military. When nobody sells, the journal names the filter
//! that refused each seller; every six turns a held person with nothing to
//! buy says why (no site known yet, a site open at a tile, or no major at
//! peace holding one), so an idle person is never silent. The purchase is
//! retried every turn, and on the seat's six-turn trade slot every alliance
//! desk waits for it: the live bridge holds any purchase sent beside an
//! alliance ask (`hold_deals_beside_an_alliance` in `civvis_orders`), and
//! the same game asked Georgia for a Research Alliance every turn. The live
//! board never learns whether the host refused the grant, so the desks yield
//! no more than one turn in six. A site is
//! reachable when it is
//! ours (Darwin only), explored, unowned and unsealed (Darwin only), or
//! held by a seat at peace that lets us in (`Game::has_open_borders`; for
//! Mead a city-state only as its Suzerain). Once the person is used the need is
//! gone and nothing more happens. Headless games retire Great People at
//! once, so only the live mirror can fire this; off, nothing changes.
use super::passage_waits_past_the_opening::PassageHold;
use super::AdvancedAi;
use crate::game::{Action, Game};
use crate::think;
use crate::Pos;
use std::collections::{BTreeMap, BTreeSet};

/// What a held person needs to stand on, read from the host's individual.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ForeignSite {
    /// Margaret Mead: a foreign civilization's completed Campus.
    ForeignCampus,
    /// Charles Darwin: a natural wonder tile or one beside it.
    NaturalWonder,
}

/// What a held person's known sites leave the seat to do.
enum SiteSurvey {
    /// No site is known yet: the map has not shown one.
    Unknown,
    /// This tile serves the person today, so it can walk there itself.
    Reachable(Pos),
    /// Known site tiles, none held by a met major at peace.
    NoSeller(usize),
    /// The majors holding a site, each with its distance from our nearest
    /// city.
    Sellers(BTreeMap<usize, i32>),
}

impl ForeignSite {
    /// The site a held individual (the mirror's spelling, prefix removed and
    /// lowercased) needs; `None` for anyone else.
    pub(super) fn of(individual: &str) -> Option<Self> {
        match individual {
            "margaret_mead" => Some(Self::ForeignCampus),
            "charles_darwin" => Some(Self::NaturalWonder),
            _ => None,
        }
    }

    fn person(self) -> &'static str {
        match self {
            Self::ForeignCampus => "Margaret Mead",
            Self::NaturalWonder => "Charles Darwin",
        }
    }

    fn place(self) -> &'static str {
        match self {
            Self::ForeignCampus => "foreign Campus",
            Self::NaturalWonder => "natural wonder",
        }
    }
}

impl AdvancedAi {
    /// Buy one Open Borders grant for a held person whose sites all lie
    /// behind closed borders. Returns whether one closed.
    pub(super) fn foreign_site_buys_the_open_border(
        &self,
        g: &mut Game,
        pid: usize,
        excluded_partner: Option<usize>,
        culture_threats: &BTreeSet<usize>,
        science_threats: &BTreeSet<usize>,
    ) -> bool {
        if !self.foreign_site_buys_the_open_border {
            return false;
        }
        for site in Self::held_foreign_site_people(g, pid) {
            let sellers = match Self::survey_foreign_sites(g, pid, site, excluded_partner) {
                SiteSurvey::Sellers(sellers) => sellers,
                survey => {
                    self.journal_nothing_to_buy(g, pid, site, &survey);
                    continue;
                }
            };
            if self.buy_foreign_site_passage(
                g,
                pid,
                site,
                &sellers,
                culture_threats,
                science_threats,
            ) {
                return true;
            }
        }
        false
    }

    /// Whether the alliance desks wait this turn for a stranded person's
    /// passage: the gene is on, such a person is held, it is the seat's
    /// six-turn trade slot, and an Open Borders purchase of ours was applied
    /// since the action log stood at `since` entries. The log, not
    /// `Game::active_trade_deals`: a mirrored seat's trade is a request to
    /// the host and settles nothing on the board (`Game::do_trade`). The live
    /// bridge holds a purchase sent beside an alliance ask, and the live
    /// board never learns whether the host refused the grant, so the purchase
    /// is retried every turn but the desks yield only one turn in six.
    pub(super) fn foreign_site_passage_bought(&self, g: &Game, pid: usize, since: usize) -> bool {
        self.foreign_site_buys_the_open_border
            && g.turn % 6 == pid as u32 % 6
            && !Self::held_foreign_site_people(g, pid).is_empty()
            && g.log.since(since).any(|(seat, action)| {
                *seat == pid
                    && matches!(action, Action::Trade { request, .. } if request.open_borders)
            })
    }

    /// The sites the seat's held, unused persons need, each once. Empty in a
    /// headless game, which retires Great People when they are recruited.
    pub(super) fn held_foreign_site_people(g: &Game, pid: usize) -> BTreeSet<ForeignSite> {
        g.players[pid]
            .live_great_person_activation_needs
            .iter()
            .filter_map(|need| need.individual.as_deref().and_then(ForeignSite::of))
            .collect()
    }

    /// Every known tile that would serve `site`, with the seat that owns it.
    fn foreign_site_tiles(g: &Game, site: ForeignSite) -> Vec<(Pos, Option<usize>)> {
        let owner = |pos: Pos| {
            g.map
                .get(pos)
                .and_then(|tile| tile.owner_city)
                .and_then(|city| g.cities.get(&city))
                .map(|city| city.owner)
        };
        match site {
            ForeignSite::ForeignCampus => {
                let campus = crate::name!("campus");
                let mut tiles: Vec<(Pos, Option<usize>)> = g
                    .cities
                    .values()
                    .flat_map(|city| {
                        city.districts
                            .iter()
                            .filter(|(district, _)| g.district_family(**district) == campus)
                            .map(|(_, pos)| (*pos, Some(city.owner)))
                    })
                    .collect();
                tiles.sort_unstable();
                tiles
            }
            ForeignSite::NaturalWonder => {
                let mut tiles = BTreeSet::new();
                for (pos, tile) in g.map.tiles.iter() {
                    if g.tile_is_natural_wonder(tile) {
                        tiles.insert(*pos);
                        tiles.extend(g.nbrs(*pos));
                    }
                }
                tiles
                    .into_iter()
                    .filter(|pos| g.map.tiles.contains_key(pos))
                    .map(|pos| (pos, owner(pos)))
                    .collect()
            }
        }
    }

    /// Whether a person needing `site` may stand on `pos` today.
    fn foreign_site_reachable(
        g: &Game,
        pid: usize,
        site: ForeignSite,
        pos: Pos,
        owner: Option<usize>,
    ) -> bool {
        match owner {
            // Only ground the seat has explored reads as unowned: a live
            // mirror fills the fog with invented, ownerless tiles (beside
            // Torres del Paine three of ten were never revealed on
            // civvis-t7-20261126T230955Z-cont1). Sealed ground belongs to a
            // seat whose city we have not seen.
            None => {
                site == ForeignSite::NaturalWonder
                    && g.players[pid].explored.contains(&pos)
                    && !g.closed_borders.contains(&pos)
            }
            Some(owner) if owner == pid => site == ForeignSite::NaturalWonder,
            Some(owner) => {
                if g.is_at_war(pid, owner) {
                    return false;
                }
                if site == ForeignSite::ForeignCampus && g.players[owner].is_minor {
                    g.suzerain_of(owner) == Some(pid)
                } else {
                    g.has_open_borders(pid, owner)
                }
            }
        }
    }

    /// `stranded-scientist-passes-the-claim`: Margaret Mead has foreign
    /// Campuses on the map but none she can reach, and no major at peace
    /// holds one to sell passage to (`SiteSurvey::NoSeller`).
    pub(super) fn foreign_campus_has_no_seller(g: &Game, pid: usize) -> bool {
        matches!(
            Self::survey_foreign_sites(g, pid, ForeignSite::ForeignCampus, None),
            SiteSurvey::NoSeller(_)
        )
    }

    /// Whether a site is known and open, and else every met, living,
    /// not-at-war major holding one, with its site's distance from our
    /// nearest city.
    fn survey_foreign_sites(
        g: &Game,
        pid: usize,
        site: ForeignSite,
        excluded_partner: Option<usize>,
    ) -> SiteSurvey {
        let anchors: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        let mut sellers: BTreeMap<usize, i32> = BTreeMap::new();
        let mut known = 0;
        for (pos, owner) in Self::foreign_site_tiles(g, site) {
            if Self::foreign_site_reachable(g, pid, site, pos, owner) {
                return SiteSurvey::Reachable(pos);
            }
            // Our own Campus is never one of Mead's.
            if owner != Some(pid) {
                known += 1;
            }
            let Some(owner) = owner else {
                continue;
            };
            let player = &g.players[owner];
            if owner == pid
                || Some(owner) == excluded_partner
                || !player.alive
                || player.is_minor
                || player.is_barbarian
                || g.same_team(pid, owner)
                || !g.has_met(pid, owner)
                || g.is_at_war(pid, owner)
            {
                continue;
            }
            let distance = anchors
                .iter()
                .map(|anchor| g.wdist(*anchor, pos))
                .min()
                .unwrap_or(i32::MAX);
            sellers
                .entry(owner)
                .and_modify(|nearest| *nearest = (*nearest).min(distance))
                .or_insert(distance);
        }
        match (known, sellers.is_empty()) {
            (0, _) => SiteSurvey::Unknown,
            (_, true) => SiteSurvey::NoSeller(known),
            _ => SiteSurvey::Sellers(sellers),
        }
    }

    /// Every six turns, why a held person's sites leave nothing to buy, so a
    /// person standing idle is never silent in the journal.
    fn journal_nothing_to_buy(&self, g: &Game, pid: usize, site: ForeignSite, survey: &SiteSurvey) {
        if g.turn % 6 != pid as u32 % 6 {
            return;
        }
        let person = site.person();
        let place = site.place();
        match survey {
            SiteSurvey::Unknown => {
                think!(self.journal(), Diplomacy, Decision,
                       "No {place} known for {person}";
                       "foreign-site-buys-the-open-border: the map shows no {place} yet, \
                        so there is no passage to buy");
            }
            SiteSurvey::Reachable(pos) => {
                let (x, y) = crate::hex::axial_to_offset(pos.0, pos.1);
                think!(self.journal(), Diplomacy, Decision,
                       "A site is open to {person}";
                       "foreign-site-buys-the-open-border: the {place} tile at civ6 ({x},{y}) \
                        is open to us, so no passage is bought");
            }
            SiteSurvey::NoSeller(known) => {
                think!(self.journal(), Diplomacy, Decision,
                       "No seller for {person}";
                       "foreign-site-buys-the-open-border: {known} known {place} tiles, none \
                        held by a met major at peace");
            }
            SiteSurvey::Sellers(_) => {}
        }
    }

    /// One grant from the nearest seller that will sell. Returns whether one
    /// closed.
    fn buy_foreign_site_passage(
        &self,
        g: &mut Game,
        pid: usize,
        site: ForeignSite,
        sellers: &BTreeMap<usize, i32>,
        culture_threats: &BTreeSet<usize>,
        science_threats: &BTreeSet<usize>,
    ) -> bool {
        let mut ranked: Vec<(i32, usize)> = sellers
            .iter()
            .map(|(partner, distance)| (*distance, *partner))
            .collect();
        ranked.sort_unstable();
        let revealed = Self::reveal_enforcing_civics(g, pid);
        let mut bought = None;
        let mut refusals: Vec<String> = Vec::new();
        for &(distance, partner) in &ranked {
            let civ = g.players[partner].civ.to_string();
            let Some(deal) = Self::lump_open_borders_quote(g, pid, partner) else {
                refusals.push(format!("{civ}: no price both sides gain from"));
                continue;
            };
            if !(self.culture_deal_allowed(&deal, culture_threats)
                && self.science_denial_deal_allowed(&deal, science_threats))
            {
                refusals.push(format!("{civ}: a culture or science threat"));
                continue;
            }
            if !Self::open_borders_affordable(g, pid, &deal) {
                refusals.push(format!(
                    "{civ}: {:.0} Gold would spend into the reserve",
                    deal.offer.gold
                ));
                continue;
            }
            // `passage-waits-past-the-opening`; `None` with it off. A friend
            // or ally cannot declare war on us while that bond stands, so
            // its military is no reason to withhold this one grant.
            let waived = match self.passage_hold(g, pid, partner) {
                Some(PassageHold::Stronger { .. }) if Self::passage_bond(g, pid, partner) => true,
                Some(hold) => {
                    refusals.push(format!("{civ}: {}", hold.reason(g.turn)));
                    continue;
                }
                None => false,
            };
            let price = deal.offer.gold;
            if self.base.close_quick_deal(g, pid, deal) {
                bought = Some((partner, distance, price, waived));
                break;
            }
            refusals.push(format!("{civ}: the trade did not validate"));
        }
        for rival in revealed {
            g.players[rival]
                .civics
                .remove(&crate::name!("early_empire"));
        }
        let person = site.person();
        let place = site.place();
        match bought {
            Some((partner, distance, price, waived)) => {
                let bond = if waived {
                    "; their military is over the passage gate, but they are our friend"
                } else {
                    ""
                };
                think!(self.journal(), Diplomacy, Decision,
                       "Buying passage from {} for {person}", g.players[partner].civ;
                       "foreign-site-buys-the-open-border: {person} has no reachable {place}; \
                        theirs is {distance} tiles from our nearest city, the grant costs \
                        {price:.0} Gold{bond}");
                true
            }
            None => {
                if g.turn % 6 == pid as u32 % 6 {
                    think!(self.journal(), Diplomacy, Decision,
                           "No passage on sale for {person}";
                           "foreign-site-buys-the-open-border: {person} has no reachable {place} \
                            and none of the {} seats holding one sells passage: {}",
                           ranked.len(), refusals.join("; "));
                }
                false
            }
        }
    }

    /// A declared friendship or an alliance: either forbids a declaration of
    /// war while it stands (`legal_actions` withholds it, as the host does).
    fn passage_bond(g: &Game, pid: usize, partner: usize) -> bool {
        g.are_friends(pid, partner) || g.are_allied(pid, partner)
    }
}

#[cfg(test)]
mod tests;
