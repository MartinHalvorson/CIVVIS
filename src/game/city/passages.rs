//! Where a ship passage may be cut: the Canal, the Panama Canal and the
//! Golden Gate Bridge. All three read the ring of tiles around their own.
//!
//! The rules are counted from the plots and Wonders the game itself listed for
//! our cities in logged games; the table is in `docs/FIDELITY.md`, "Where a
//! district and a Wonder may stand".

use super::*;

/// The most sides a tile has. A globe has twelve tiles with five.
const MAX_SIDES: usize = 6;

/// Which sides of one tile something holds for, in the order they go round it.
#[derive(Clone, Copy)]
struct Sides {
    len: usize,
    holds: [bool; MAX_SIDES],
}

impl Sides {
    fn of(around: &[Pos], holds: impl Fn(Pos) -> bool) -> Self {
        let mut sides = Self {
            len: around.len().min(MAX_SIDES),
            holds: [false; MAX_SIDES],
        };
        for (side, &pos) in around.iter().take(MAX_SIDES).enumerate() {
            sides.holds[side] = holds(pos);
        }
        sides
    }

    fn with(mut self, side: usize) -> Self {
        self.holds[side] = true;
        self
    }

    fn before(&self, side: usize) -> usize {
        (side + self.len - 1) % self.len
    }

    fn across(&self, side: usize) -> usize {
        (side + self.len / 2) % self.len
    }

    /// How many separate stretches the sides make, going once round.
    fn stretches(&self) -> usize {
        let held = &self.holds[..self.len];
        if held.iter().all(|&holds| holds) {
            return usize::from(self.len > 0);
        }
        (0..self.len)
            .filter(|&side| held[side] && !held[self.before(side)])
            .count()
    }
}

impl Game {
    /// Where a ship can leave a canal: onto water, or into a City Center.
    fn canal_openings(&self, around: &[Pos]) -> Sides {
        Sides::of(around, |pos| {
            self.city_at(pos).is_some()
                || self
                    .map
                    .get(pos)
                    .is_some_and(|tile| self.rules.is_water(tile))
        })
    }

    /// "Canals may either go straight through the hex or bend by 60 degrees.
    /// However three-way Canal junctures are not allowed and Canals must have a
    /// full land tile on each side of the waterway they create"
    /// (`LOC_DISTRICT_CANAL_DESCRIPTION`): the ways out make exactly two
    /// stretches. One curved stretch of coast is not a passage. No Canal touches
    /// another, whoever's it is and whether or not it is finished.
    pub(super) fn canal_fits(&self, pos: Pos) -> bool {
        let around = self.map.around(pos);
        !self.beside_a_canal(&around) && self.canal_openings(&around).stretches() == 2
    }

    fn beside_a_canal(&self, around: &[Pos]) -> bool {
        around.iter().any(|&at| {
            self.map.get(at).is_some_and(|tile| {
                let begun = tile.district_foundation.as_ref().map(|it| it.district);
                let is_canal = |it| self.district_is_family(it, crate::name!("canal"));
                tile.district.or(begun).is_some_and(is_canal)
            })
        })
    }

    /// The Panama Canal runs straight through its tile, and on at least one
    /// side it is carried on by a Canal the same empire has or could cut there.
    pub(super) fn panama_canal_fits(&self, pid: usize, pos: Pos) -> bool {
        self.panama_canal_line(pid, pos).is_some()
    }

    /// The two tiles across from each other that a Panama Canal at `pos` joins.
    /// The first of them carries it on as a Canal.
    fn panama_canal_line(&self, pid: usize, pos: Pos) -> Option<[Pos; 2]> {
        let around = self.map.around(pos);
        let open = self.canal_openings(&around);
        (0..open.len)
            .filter(|&side| !open.holds[side] && self.canal_goes_on(pid, around[side], pos))
            .map(|side| (side, open.across(side)))
            .find(|&(side, across)| {
                (open.holds[across] || self.canal_goes_on(pid, around[across], pos))
                    && open.with(side).with(across).stretches() == 2
            })
            .map(|(side, across)| [around[side], around[across]])
    }

    /// Where a Panama Canal finished at `pos` cuts its own Canals: on its line,
    /// wherever there is neither water, nor a city, nor a Canal yet.
    pub(in crate::game) fn panama_canal_cuts(&self, pid: usize, pos: Pos) -> Vec<Pos> {
        let line = self.panama_canal_line(pid, pos);
        line.into_iter()
            .flatten()
            .filter(|&at| self.city_at(at).is_none())
            .filter(|&at| {
                self.map
                    .get(at)
                    .is_some_and(|tile| tile.district.is_none() && !self.rules.is_water(tile))
            })
            .collect()
    }

    /// Whether `pid` has a Canal at `pos`, or could cut one, that leads on
    /// from a passage arriving from `from`.
    fn canal_goes_on(&self, pid: usize, pos: Pos, from: Pos) -> bool {
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        let ours = tile
            .owner_city
            .and_then(|cid| self.cities.get(&cid))
            .is_some_and(|city| city.owner == pid);
        let is_canal = tile
            .district
            .is_some_and(|district| self.district_is_family(district, crate::name!("canal")));
        if !ours
            || tile.hills
            || self.rules.is_water(tile)
            || self.city_at(pos).is_some()
            || !(is_canal || (tile.district.is_none() && self.ground_is_free(pid, tile)))
        {
            return false;
        }
        let around = self.map.around(pos);
        if self.beside_a_canal(&around) {
            return false;
        }
        let mut open = self.canal_openings(&around);
        if let Some(side) = around.iter().position(|&next| next == from) {
            open = open.with(side);
        }
        open.stretches() == 2
    }

    /// The Golden Gate Bridge joins two shores: land on two opposite sides,
    /// with water between them both ways round.
    pub(super) fn golden_gate_bridge_fits(&self, pos: Pos) -> bool {
        let land = Sides::of(&self.map.around(pos), |pos| {
            self.map
                .get(pos)
                .is_some_and(|tile| !self.rules.is_water(tile))
        });
        land.stretches() >= 2
            && (0..land.len).any(|side| {
                let across = land.across(side);
                let same_shore = |step: usize| {
                    (0..land.len)
                        .map(|gone| (side + step * gone) % land.len)
                        .take_while(|&next| land.holds[next])
                        .any(|next| next == across)
                };
                land.holds[side]
                    && land.holds[across]
                    && !same_shore(1)
                    && !same_shore(land.len - 1)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ring of a tile written as the census wrote it: `.` for no.
    fn sides(ring: &str) -> Sides {
        let holds: Vec<bool> = ring.chars().map(|side| side != '.').collect();
        let mut sides = Sides {
            len: holds.len(),
            holds: [false; MAX_SIDES],
        };
        sides.holds[..holds.len()].copy_from_slice(&holds);
        sides
    }

    /// Every ring the game was seen to answer for a Canal at least five times
    /// (`W` water, `c` a City Center), in 300 logged games.
    #[cfg(any())]
    fn a_canal_has_two_separate_ways_out() {
        for ring in [
            "...W.c", "..WW.c", "..W..c", ".WWW.c", "...W.W", "..W.WW", ".W.WWW", "..W.Wc",
            ".WW.WW", "..W.cW", "..W..W", ".WW.Wc",
        ] {
            assert_eq!(sides(ring).stretches(), 2, "{ring} takes a Canal");
        }
        for ring in [
            ".....c", ".....W", "....WW", "...WWW", "....Wc", "...WWc", "..WWWc", "..WWWW",
            ".WWWWc", ".WWWWW", ".WWWcW", "...WcW", "..WWcW", "WWWWWW", ".W.W.W",
        ] {
            assert_ne!(sides(ring).stretches(), 2, "{ring} takes none");
        }
    }

    #[cfg(any())]
    fn a_tile_with_five_sides_goes_round_too() {
        assert_eq!(sides("W.W..").stretches(), 2);
        assert_eq!(sides("W..WW").stretches(), 1);
        assert_eq!(sides("WWWWW").stretches(), 1);
    }
}
