//! `diplomat-founds-for-the-mahabodhi`: in a lobby the Diplomatic victory
//! settles, a seat plays the Religion lane's opening until the Mahabodhi
//! Temple is settled, then plays Diplomacy for the rest of the game, whatever
//! lane it was dealt.
//!
//! **Why.** The Mahabodhi Temple is two of the twenty Diplomatic Victory
//! points and only the founder of a religion may build it. The Religion
//! lane's opening founds one; the Diplomatic lane's does not, although
//! `diplo-seat-wonder-claim` lets it into the Prophet race
//! (`AdvancedAi::diplomat_needs_a_religion`): the race admits only the best
//! contenders, and a Deity rival is always further along.
//!
//! **What it does.** At Deity, in a lobby Diplomacy settles
//! (`BasicAi::diplomacy_settles_the_game`) with the Religious victory open,
//! the seat takes the Religion target on its first turn and keeps it while
//! all of these hold:
//!
//! - a religion can still be ours (`AdvancedAi::religion_race_lost` is false);
//! - nobody has built the Mahabodhi Temple, in a city the seat can see or
//!   in one it cannot (`AdvancedAi::mahabodhi_settled`);
//! - the turn is at most [`LOAN_LAST_TURN`].
//!
//! When one fails it takes Diplomacy, for good. The test reads only the
//! board, so a seat rebuilt every turn (the live game's) decides the same way
//! as one that remembers.
//!
//! **Any lane but Religion** (2026-12-26). The rule first served only a seat
//! dealt Diplomacy. Every win in such a lobby is a Diplomatic one whatever
//! the lane, the Congress points come by the calendar to every lane alike,
//! and the wonder points are what differs. On the same 96 maps the Diplomatic
//! seat with this rule won 54; the lanes without it won 25 (Science) to 44
//! (Score); a Score seat that founded and then went back to Score won 45. So
//! a seat of another lane that carries the tag founds, and then plays
//! Diplomacy. The Religion seat is left alone: it founds by itself. The tag
//! is armed lane by lane (`deploy/lane-force-on/`).
//!
//! **Measured** (2026-12-26): whole Deity games against the live RHAI field
//! (`rhai-5-live-whole`), the Diplomatic lane with its live rule list, paired
//! on the same maps. Seeds 961000000..095: 32 of 96 won without, 54 with (32
//! gained, 10 lost, z 3.6). Seeds 962000000..095, played after the first: 40
//! and 51 (16 gained, 5 lost, z 2.5). The seat founded in 93 of 100 games and
//! took points from a wonder in 62. Its wins come at the Congress of turn 152
//! (40 of 54 in the first set, 17 of 32 without); a seat that misses that
//! session is mostly conquered on turns 160 to 200.
//!
//! **After the rivals' wars were refit** (#10630, the same day): on the first
//! 96 maps the Diplomatic seat won 51 without the rule and 59 with (21 gained,
//! 13 lost, z 1.4), and a Science seat that carries the tag won 57 where it
//! won 38 without (24 gained, 5 lost, z 3.8). The refit lifted every seat
//! without the rule, so the numbers above and below are the older rivals'.
//! The founding is not free: with the rule the Diplomatic seat holds 3.75
//! cities at turn 60 against 4.52, makes 71 production at turn 100 against
//! 88, and is alive at turn 100 in 85 games against 92.
//!
//! **On the rivals as they are now** (2026-12-26, main 0e58cba799: the live
//! era clock, army strength and losses), 300 fresh maps from 965000000 and
//! 965100000: 172 won with the rule and 162 without (49 gained, 39 lost, z
//! 1.07; the bar set before the games was z 1.0). On 192 maps from 961000000
//! and 962000000 (main dc2a33eae8) it was 102 both ways. The rule pays where
//! the seat takes a wonder's points (144 of the 300 games: 116 won against
//! 98) and costs where it does not (156 games: 56 against 64). Cities at turn
//! 60: 3.83 against 4.39.
//!
//! **The race for the Temple** (2026-12-26, read from the real board, never
//! from a seat's view). On the first 96 maps the seat built it first in 59
//! games, at a median turn 79, and a rival in 32, at a median turn 109. With
//! our builds taken out, a rival holds it by turn 100 in 21% of games and by
//! turn 120 in 42%. Where our seat founds no religion those are 30% and 55%
//! on the same maps and 39% and 61% in 200 games of every lane; in 14 live
//! offers, 14% and 63% (#10672, `tools/mahabodhi_race.py`). So the simulated
//! rivals race at about the live pace. What no live game has shown yet is
//! our own pace: live seats, on rules older than this one, built it on turns
//! 68 to 122, in 12 of 35 games where it was offered. With a second rival
//! race laid on top of the first (80% of games, a turn drawn evenly from 62
//! to 116) the same maps give 35 won without the rule and 46 with (22 gained,
//! 11 lost, z 1.9): the floor, should a live seat prove that slow.
//!
//! **Live** (86 finished six-player Deity games with the Diplomatic victory
//! on, 2026-12-08..26): a seat that built a Diplomatic-point wonder won 17 of
//! 18, a seat that built none 17 of 68. The Diplomatic lane founded a religion
//! in none of its 16 games; the Religious lane in 13 of 14, at a median turn
//! 29.
//!
//! Deity only, because only Deity is measured: a lane file also reaches the
//! Hot Seat table's seat of that lane, which shares its table with two more
//! of our seats, one of them often the Religion seat.
//!
//! **Beside a rival of ours that plays for Religion** (2026-12-27) the rule is
//! off, as it leaves the Great Prophets to that one
//! (`one_faith_at_the_table.rs`). The Workshop's SwingVote carries the tag with
//! the competition tactics. It founded a religion in 155 of 160 simulated Deity
//! games beside HolyRoller. In 160 more on other maps, without the tag,
//! HolyRoller won 104 games instead of 54, a strong stand-in for the person 14
//! of 80 instead of 30, and the rivals beat a weak one on turn 93, not 110. The
//! Temple pays little there: Civilization VI casts its computers' votes in the
//! World Congress.
//!
//! **The Temple goes where the wonder can stand** (2026-12-29). The wonder
//! takes a Temple in the city and Woods of its own beside the Holy Site. The
//! Religion opening gave Faith buildings out in the order the cities were
//! founded and Holy Sites to the most Faith. In 16 of 22 live founding games
//! the first Temple stood where the wonder could not, and in 12 of those a
//! finished Holy Site with the Woods stood in another city. While the seat
//! founds, that city has its Shrine and Temple first
//! ([`AdvancedAi::mahabodhi_host`]), and until there is one a new Holy Site
//! goes beside Woods.
//!
//! Off, below Deity, on the Religion target, or in a lobby without both
//! victories, nothing changes.

use super::diplo_wonder_claim::MAHABODHI_TEMPLE;
use super::*;

/// The last turn the seat keeps the Religion target. In live Deity games of
/// 2026-12-08..26 a seat finished the Mahabodhi Temple on turns 68 to 122,
/// eleven of thirteen by turn 101.
pub(super) const LOAN_LAST_TURN: u32 = 110;

impl AdvancedAi {
    /// Whether this is a lobby the rule plays in. See the module.
    fn founding_lobby(g: &Game) -> bool {
        g.difficulty == "deity"
            && BasicAi::diplomacy_settles_the_game(g)
            && g.victory_conditions.religious
    }

    /// Whether the seat should hold the Religion target this turn. See the
    /// module.
    fn founding_still_pays(g: &Game, pid: usize) -> bool {
        Self::founding_lobby(g)
            && g.turn <= LOAN_LAST_TURN
            && !Self::religion_race_lost(g, pid)
            && !Self::mahabodhi_settled(g, pid)
    }

    /// Whether anybody holds the Mahabodhi Temple, as far as this seat is
    /// told. A seat decides on its own view of the board, and a wonder in a
    /// city it has never seen is not on that map. The game tells every player
    /// when a wonder is finished, unmet builders included, and a seat's view
    /// carries that as a wonder nobody may start
    /// (`Game::host_unavailable_wonders`).
    ///
    /// A live seat is not told. The bridge fills that list only when the host
    /// refuses an order for the wonder in every city, and the host's menu
    /// (`Game::host_buildable`) keeps a wonder a rival has finished from being
    /// ordered at all. The menu says it instead: a city that could host the
    /// wonder and is not offered it. In five of seven live games that missed
    /// the wonder the loan ran on for 24 to 40 turns after that.
    fn mahabodhi_settled(g: &Game, pid: usize) -> bool {
        let wonder = crate::name!("mahabodhi_temple");
        g.wonder_built(MAHABODHI_TEMPLE)
            || g.host_unavailable_wonders.contains(&wonder)
            || (g.players[pid].religion.is_some()
                && g.players[pid].civics.contains(&crate::name!("theology"))
                && !g
                    .map
                    .tiles
                    .values()
                    .any(|tile| tile.wonder_foundation == Some(wonder))
                && g.player_city_ids(pid).iter().any(|cid| {
                    g.host_buildable
                        .get(cid)
                        .is_some_and(|menu| !menu.contains_key("wonder:mahabodhi_temple"))
                        && Self::has_a_whole_temple(g, *cid)
                        && Self::has_mahabodhi_ground(g, *cid)
                }))
    }

    /// Whether the Mahabodhi Temple could stand beside a Holy Site of `cid`
    /// on `site`: bare Woods of the city, within its reach. The host has not
    /// offered it on Woods that hold a resource.
    pub(super) fn mahabodhi_ground_beside(g: &Game, cid: u32, site: Pos) -> bool {
        let city = &g.cities[&cid];
        g.nbrs(site).into_iter().any(|pos| {
            city.owned_tiles.contains(&pos)
                && g.wdist(pos, city.pos) <= 3
                && g.map.get(pos).is_some_and(|tile| {
                    tile.feature == Some(crate::name!("forest"))
                        && tile.resource.is_none()
                        && tile.district.is_none()
                        && tile.wonder.is_none()
                        && !tile.is_a_building_site()
                })
        })
    }

    /// Whether `cid` has a working Holy Site with that ground beside it.
    fn has_mahabodhi_ground(g: &Game, cid: u32) -> bool {
        g.cities[&cid].districts.iter().any(|(district, site)| {
            g.district_family(*district) == "holy_site"
                && g.map.get(*site).is_some_and(|tile| !tile.pillaged)
                && Self::mahabodhi_ground_beside(g, cid, *site)
        })
    }

    fn has_a_whole_temple(g: &Game, cid: u32) -> bool {
        let city = &g.cities[&cid];
        city.buildings.iter().any(|building| {
            g.building_is_family(*building, crate::name!("temple"))
                && !city.pillaged_buildings.contains(building)
        })
    }

    /// While the seat founds for the wonder, whether it still wants a Holy
    /// Site with ground for it.
    pub(super) fn wants_mahabodhi_ground(&self, g: &Game, pid: usize) -> bool {
        self.diplomat_founding
            && !g
                .player_city_ids(pid)
                .iter()
                .any(|cid| Self::has_mahabodhi_ground(g, *cid))
    }

    /// The city that has its Shrine and Temple first while the seat founds for
    /// the wonder: of those of our faith that can host it, one with a Shrine,
    /// then the most Production. `None` once any of them has its Temple.
    pub(super) fn mahabodhi_host(&self, g: &Game, pid: usize) -> Option<u32> {
        if !self.diplomat_founding {
            return None;
        }
        let religion = g.players[pid].religion.as_deref()?;
        let hosts: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                g.city_religion(&g.cities[cid]) == Some(religion)
                    && Self::has_mahabodhi_ground(g, *cid)
            })
            .collect();
        if hosts.iter().any(|cid| Self::has_a_whole_temple(g, *cid)) {
            return None;
        }
        hosts.into_iter().max_by(|a, b| {
            let shrine = |cid: &u32| Self::city_holds_family(g, &g.cities[cid], "shrine");
            let production = |cid: &u32| g.city_yields(*cid).production;
            shrine(a)
                .cmp(&shrine(b))
                .then_with(|| production(a).total_cmp(&production(b)))
                .then_with(|| b.cmp(a))
        })
    }

    /// The Shrines and then the Temples of `cities`, in the order the seat
    /// gives them out: [`Self::mahabodhi_host`] has both of its own first.
    pub(super) fn faith_buildings_in_order(
        &self,
        g: &Game,
        pid: usize,
        cities: &[u32],
    ) -> Vec<(&'static str, u32)> {
        let host = self.mahabodhi_host(g, pid);
        let mut order: Vec<(&'static str, u32)> = ["shrine", "temple"]
            .into_iter()
            .flat_map(|family| cities.iter().map(move |cid| (family, *cid)))
            .collect();
        order.sort_by_key(|(_, cid)| Some(*cid) != host);
        order
    }

    /// See the module. Runs once a turn, before the turn reads its target and
    /// before `religion-lane-hands-over`, which would give a lost race to
    /// Science.
    pub(super) fn diplomat_founds_first(&mut self, g: &Game, pid: usize) {
        if !self.diplomat_founds_for_the_mahabodhi {
            return;
        }
        // Another rival of ours plays for Religion: it is the one to found.
        let pays = !self.table_has_one_faith && Self::founding_still_pays(g, pid);
        if self.diplomat_founding {
            if self.victory_target != Some(VictoryTarget::Religion) {
                // Another rule moved the seat. The loan is over.
                self.diplomat_founding = false;
                self.diplomacy_taken = true;
            } else if !pays {
                self.diplomat_founding = false;
                self.diplomacy_taken = true;
                think!(self.journal(), Strategy, Strategy,
                       "Playing for Diplomacy from here";
                       "diplomat-founds-for-the-mahabodhi: turn {}, religion ours={}, {} of {} founded, Mahabodhi Temple built={}",
                       g.turn, g.players[pid].religion.is_some(), g.religions_founded(),
                       g.max_religions(), Self::mahabodhi_settled(g, pid));
                self.retarget(VictoryTarget::Diplomacy);
            }
            return;
        }
        // Once the seat has Diplomacy the rule is done: a later rule may move
        // the seat, and this one does not pull it back.
        if self.diplomacy_taken
            || self.lane_lost
            || self.table_has_one_faith
            || self.victory_target == Some(VictoryTarget::Religion)
            || !Self::founding_lobby(g)
        {
            return;
        }
        if pays {
            self.diplomat_founding = true;
            think!(self.journal(), Strategy, Strategy,
                   "Playing the Religion opening for the Mahabodhi Temple";
                   "diplomat-founds-for-the-mahabodhi: turn {}; two of the twenty points, and only a founder may build it",
                   g.turn);
            self.retarget(VictoryTarget::Religion);
        } else if self.victory_target != Some(VictoryTarget::Diplomacy) {
            // A seat of another lane, past the founding (a seat rebuilt this
            // turn, or a rule armed late): Diplomacy settles this lobby.
            self.diplomacy_taken = true;
            think!(self.journal(), Strategy, Strategy,
                   "Playing for Diplomacy from here";
                   "diplomat-founds-for-the-mahabodhi: turn {}; the Diplomatic victory settles this lobby",
                   g.turn);
            self.retarget(VictoryTarget::Diplomacy);
        }
    }
}

#[cfg(test)]
mod tests;
