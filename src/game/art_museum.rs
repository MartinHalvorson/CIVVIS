//! What a Great Work pays beyond the flat rate of its kind.
//!
//! An Art Museum pays by artist. The first work by each artist pays in full;
//! every further work by the same artist pays 1 Culture and 1 Tourism
//! (`Building_GreatWorks`: `NonUniquePersonYield` and `NonUniquePersonTourism`
//! 1). Three works of one type by three artists are themed and pay double
//! (`ThemingUniquePerson`, `ThemingSameObjectType`, `ThemingYieldMultiplier`
//! 100). Their era does not matter. Over 1,087 readings of a museum with two
//! or three works in 60 real games the host paid exactly this each time: three
//! works by one artist 5 Culture, by two 7, by three 9, and themed 18.
//!
//! An Archaeological Museum never pays less for a shared origin: 223 readings
//! of three unthemed artifacts all paid 9.
//!
//! Seven people's works are worth more than their kind. Their Tourism is 4
//! where the kind has 2, and the four writers' works pay 4 Culture as well.

use super::automatic_themes::AutomaticThemes;
use super::*;

/// The types of an artist's three works, from `GreatWorks`.
fn art_types(artist: &str) -> Option<[&'static str; 3]> {
    Some(match artist {
        "donatello" | "boris_orlovsky" | "marie_anne_collot" | "edmonia_lewis" => ["sculpture"; 3],
        "amrita_sher_gil" | "angelica_kauffman" | "mary_cassatt" | "sofonisba_anguissola" => {
            ["portrait"; 3]
        }
        "claude_monet" | "hasegawa_tohaku" | "jang_seung_eop" | "katsushika_hokusai"
        | "qiu_ying" | "vincent_van_gogh" => ["landscape"; 3],
        "andrei_rublev" | "hieronymus_bosch" => ["religious"; 3],
        "el_greco" => ["religious", "religious", "landscape"],
        "gustav_klimt" => ["portrait", "landscape", "landscape"],
        "kamal_ud_din_behzad" => ["landscape", "landscape", "portrait"],
        "michelangelo" => ["religious", "sculpture", "sculpture"],
        "rembrandt_van_rijn" => ["portrait", "portrait", "religious"],
        "titian" => ["religious", "religious", "portrait"],
        "wassily_kandinsky" => ["landscape", "portrait", "landscape"],
        _ => return None,
    })
}

/// Whether this person's works carry twice the Tourism of their kind. The host
/// spells Valmiki's name `LOC_GREAT_PERSON_INDIVIDUAL_VALMIKIY_NAME`.
fn doubles_tourism(person: &str) -> bool {
    matches!(
        person,
        "beatrix_potter"
            | "gabriela_mistral"
            | "hasegawa_tohaku"
            | "kamal_ud_din_behzad"
            | "rumi"
            | "valmiki"
            | "valmikiy"
            | "wassily_kandinsky"
    )
}

/// One spelling for "Kamāl ud-Dīn Behzād" and the host's
/// `LOC_GREAT_PERSON_INDIVIDUAL_KAMAL_UD_DIN_BEHZAD_NAME`.
fn person_key(creator: &str) -> String {
    let name = creator
        .strip_prefix("LOC_GREAT_PERSON_INDIVIDUAL_")
        .and_then(|rest| rest.strip_suffix("_NAME"))
        .unwrap_or(creator);
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                match c {
                    'ā' => 'a',
                    'ī' => 'i',
                    'ō' => 'o',
                    _ => '_',
                }
            }
        })
        .collect()
}

fn is_art(piece: &GreatWorkPiece) -> bool {
    matches!(piece.kind.as_str(), "art" | "religious_art")
}

/// Three pieces `same` groups together, by three different creators.
fn trio<'a>(
    pieces: &[&'a GreatWorkPiece],
    same: impl Fn(&GreatWorkPiece, &GreatWorkPiece) -> bool,
) -> Option<[&'a GreatWorkPiece; 3]> {
    for (i, &first) in pieces.iter().enumerate() {
        let mut second: Option<&GreatWorkPiece> = None;
        for &other in &pieces[i + 1..] {
            if !same(first, other) || other.creator == first.creator {
                continue;
            }
            match second {
                None => second = Some(other),
                Some(second) if second.creator != other.creator => {
                    return Some([first, second, other]);
                }
                Some(_) => {}
            }
        }
    }
    None
}

fn themed_art<'a>(pieces: &[&'a GreatWorkPiece]) -> Option<[&'a GreatWorkPiece; 3]> {
    trio(pieces, |a, b| a.object.is_some() && a.object == b.object)
}

/// One city's share of a kind of Great Work.
pub(super) struct Hall {
    /// How many of them it holds.
    pub works: usize,
    /// Whether it has the museum that themes them.
    pub museum: bool,
}

/// The works each hall holds while they are being moved, as places in `pool`.
struct Hanging<'p, 'a> {
    pool: &'p [&'a GreatWorkPiece],
    halls: Vec<Vec<usize>>,
    /// Places a hall still has for works from `loose`.
    open: Vec<usize>,
    loose: Vec<usize>,
}

impl Hanging<'_, '_> {
    /// The creators of `works`, each once, in the order they come.
    fn creators(&self, works: impl Iterator<Item = usize>) -> Vec<&str> {
        let mut creators: Vec<&str> = Vec::new();
        for work in works {
            let creator = self.pool[work].creator.as_str();
            if !creators.contains(&creator) {
                creators.push(creator);
            }
        }
        creators
    }

    /// One loose work that `fits` by each of `wanted` creators who has none
    /// among `there`, those with the most such works first: that leaves the
    /// most themes for the museums after this one. Fewer if there are no more.
    fn by_others(&self, there: &[&str], wanted: usize, fits: impl Fn(usize) -> bool) -> Vec<usize> {
        let mut found: Vec<(usize, usize)> = Vec::new();
        for &work in self.loose.iter().filter(|work| fits(**work)) {
            let creator = &self.pool[work].creator;
            if there.contains(&creator.as_str()) {
                continue;
            }
            match found
                .iter_mut()
                .find(|(first, _)| self.pool[*first].creator == *creator)
            {
                Some((_, count)) => *count += 1,
                None => found.push((work, 1)),
            }
        }
        found.sort_by_shared(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        found
            .into_iter()
            .take(wanted)
            .map(|(work, _)| work)
            .collect()
    }

    fn hang(&mut self, hall: usize, works: &[usize]) {
        self.loose.retain(|work| !works.contains(work));
        self.open[hall] -= works.len();
        self.halls[hall].extend_from_slice(works);
    }
}

/// The first work of each artist in `art`, and the others.
fn by_new_artists<'a>(
    art: &[&'a GreatWorkPiece],
) -> (Vec<&'a GreatWorkPiece>, Vec<&'a GreatWorkPiece>) {
    let (mut new, mut repeats) = (Vec::new(), Vec::new());
    for (i, piece) in art.iter().enumerate() {
        if art[..i].iter().all(|other| other.creator != piece.creator) {
            new.push(*piece);
        } else {
            repeats.push(*piece);
        }
    }
    (new, repeats)
}

/// The Culture and Tourism of a further work of art by an artist who has one in
/// the same `hall`: `NonUniquePersonYield` and `NonUniquePersonTourism` of its
/// row in `Building_GreatWorks`, 0 where the row or the hall names none.
/// Writing, music, relics and artifacts always pay in full.
fn repeated_artist_pays(game: &Game, hall: Name) -> (f64, f64) {
    if let Some(rates) = &game.rules.parameters.great_work_rates {
        return (rates.repeated_artist.culture, rates.repeated_artist.tourism);
    }
    match hall.as_str() {
        "art_museum" | "palace" | "apadana" => (1.0, 1.0),
        "hermitage" | "queens_bibliotheque" => (3.0, 2.0),
        _ => (0.0, 0.0),
    }
}

/// A mod can set the printed rate to zero. In that case the artwork
/// contributes no percentage-based tourism.
fn art_factor(paid: f64, printed: f64) -> f64 {
    if printed > 0.0 {
        paid / printed
    } else {
        0.0
    }
}

/// What one work of art pays where it hangs.
struct ShownArt<'a> {
    piece: &'a GreatWorkPiece,
    /// A theme's doubling included.
    culture: f64,
    /// The Tourism printed on it, before any percentage.
    printed: f64,
    /// Whether a theme adds the printed Tourism once more.
    doubled: bool,
    themed: bool,
}

impl ShownArt<'_> {
    /// Its Tourism where the empire and the city make `rate` of a printed
    /// point. A theme's 100% is one more of the percentages added up.
    fn tourism(&self, rate: f64) -> f64 {
        self.printed * (rate + if self.doubled { 1.0 } else { 0.0 })
    }
}

/// What a city's works pay beyond the flat rate of each one's kind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct GreatWorkExtras {
    pub themed: usize,
    pub culture: f64,
    pub faith: f64,
    pub tourism: f64,
}

impl GreatWorkPiece {
    /// A work by `creator`, who has made `earlier` others of its kind.
    pub(crate) fn new(kind: &str, era: usize, creator: &str, earlier: usize) -> Self {
        let person = person_key(creator);
        GreatWorkPiece {
            kind: kind.to_string(),
            era,
            creator: creator.to_string(),
            object: (kind == "art")
                .then(|| art_types(&person))
                .flatten()
                .map(|types| crate::name::Name::new(types[earlier % 3])),
            kept_in: None,
            doubles_tourism: matches!(kind, "art" | "writing") && doubles_tourism(&person),
            made: 0,
        }
    }
}

impl Game {
    /// Whether `piece` may be moved to another slot: a work of art not in its
    /// first turns.
    pub(super) fn great_work_may_move(&self, piece: &GreatWorkPiece) -> bool {
        !is_art(piece)
            || self.turn
                >= piece
                    .made
                    .saturating_add(self.rules.parameters.great_work_art_lock_time)
    }

    /// `pool`, the works of one kind in the order they were made, in the order
    /// `halls` are to hold them.
    ///
    /// A player may move works between cities, and nobody here gives the order,
    /// so they hang where a player would want them: three of a theme in as many
    /// museums as can be, then three artists in the other Art Museums, whose
    /// repeats pay less, and new artists before repeats in the other cities. The two rules of `CanMoveWorkAtAll` hold: art in its
    /// first turns of the movement lock stays where it is, and artifacts are only
    /// swapped between full museums.
    pub(super) fn great_works_as_hung<'a>(
        &self,
        pool: &[&'a GreatWorkPiece],
        halls: &[Hall],
    ) -> Vec<&'a GreatWorkPiece> {
        if !halls.iter().any(|hall| hall.museum && hall.works >= 2) {
            return pool.to_vec();
        }
        let art = pool.iter().any(|piece| is_art(piece));
        let mut works = 0..pool.len();
        let mut hanging = Hanging {
            pool,
            halls: Vec::with_capacity(halls.len()),
            open: Vec::with_capacity(halls.len()),
            loose: Vec::new(),
        };
        for hall in halls {
            let (loose, fixed): (Vec<usize>, Vec<usize>) =
                works.by_ref().take(hall.works).partition(|work| {
                    if art {
                        self.great_work_may_move(pool[*work])
                    } else {
                        hall.museum && hall.works >= 3
                    }
                });
            hanging.open.push(loose.len());
            hanging.halls.push(fixed);
            hanging.loose.extend(loose);
        }

        // The first work each one could share a theme with, itself perhaps.
        let theme: Vec<usize> = pool
            .iter()
            .enumerate()
            .map(|(work, piece)| {
                pool.iter()
                    .position(|first| {
                        if art {
                            first.object.is_some() && first.object == piece.object
                        } else {
                            first.era == piece.era
                        }
                    })
                    .unwrap_or(work)
            })
            .collect();
        let themes: BTreeSet<usize> = theme.iter().copied().collect();
        let museums = || (0..halls.len()).filter(|hall| halls[*hall].museum);
        for hall in museums() {
            let trio = themes.iter().find_map(|&like| {
                let hung = hanging.halls[hall].iter().copied();
                let there = hanging.creators(hung.filter(|work| theme[*work] == like));
                let wanted = 3usize.saturating_sub(there.len());
                if wanted > hanging.open[hall] {
                    return None;
                }
                let found = hanging.by_others(&there, wanted, |work| theme[work] == like);
                (found.len() == wanted).then_some(found)
            });
            if let Some(trio) = trio {
                hanging.hang(hall, &trio);
            }
        }
        if art {
            for hall in museums() {
                let there = hanging.creators(hanging.halls[hall].iter().copied());
                let wanted = 3usize.saturating_sub(there.len()).min(hanging.open[hall]);
                let works = hanging.by_others(&there, wanted, |_| true);
                hanging.hang(hall, &works);
            }
            for hall in (0..halls.len()).filter(|hall| !halls[*hall].museum) {
                let there = hanging.creators(hanging.halls[hall].iter().copied());
                let works = hanging.by_others(&there, hanging.open[hall], |_| true);
                hanging.hang(hall, &works);
            }
        }

        let mut rest = std::mem::take(&mut hanging.loose).into_iter();
        let mut order = Vec::with_capacity(pool.len());
        for (mut hung, open) in hanging.halls.into_iter().zip(hanging.open) {
            hung.extend(rest.by_ref().take(open));
            hung.sort_unstable();
            order.extend(hung);
        }
        order.extend(works);
        order.into_iter().map(|work| pool[work]).collect()
    }

    /// The works of art a city's Art Museum holds.
    ///
    /// Works move freely inside a city, so the museum gets the best three: a
    /// themed trio, else one work by each artist, with repeats left to the
    /// city's `elsewhere` other slots for art while they last.
    fn art_museum_works<'a>(
        &self,
        art: &[&'a GreatWorkPiece],
        elsewhere: usize,
    ) -> Vec<&'a GreatWorkPiece> {
        if let Some(trio) = themed_art(art) {
            return trio.to_vec();
        }
        let (mut held, repeats) = by_new_artists(art);
        held.truncate(3);
        let forced = art.len().saturating_sub(elsewhere).min(3);
        let room = forced.saturating_sub(held.len());
        held.extend(repeats.into_iter().take(room));
        held
    }

    /// The city's works of art by the building or Wonder they hang in, those
    /// in halls that theme themselves left out.
    ///
    /// The host says where it keeps ours. Elsewhere the Art Museum has its
    /// choice, the slots that pay a repeated artist in full come next, and only
    /// what is over hangs in slots for any work, a new artist in each.
    fn art_by_hall<'a>(
        &self,
        city: &City,
        pieces: &'a [GreatWorkPiece],
        themes: &AutomaticThemes,
    ) -> Vec<(Name, Vec<&'a GreatWorkPiece>)> {
        let art: Vec<&GreatWorkPiece> = pieces
            .iter()
            .enumerate()
            .filter(|(place, piece)| is_art(piece) && !themes.hold(*place))
            .map(|(_, piece)| piece)
            .collect();
        let mut halls: Vec<(Name, Vec<&GreatWorkPiece>)> = Vec::new();
        if art.iter().any(|piece| piece.kept_in.is_some()) {
            for piece in art {
                let kept_in = piece.kept_in.unwrap_or(crate::name!("hermitage"));
                match halls.iter_mut().find(|(hall, _)| *hall == kept_in) {
                    Some((_, works)) => works.push(piece),
                    None => halls.push((kept_in, vec![piece])),
                }
            }
            return halls;
        }

        let museum = crate::name!("art_museum");
        let palace = crate::name!("palace");
        let slots = |hall: &Name, kinds: &[&str]| -> usize {
            let slots = match self.rules.buildings.get(hall) {
                Some(building) => &building.great_work_slots,
                None => &self.rules.wonders[*hall].great_work_slots,
            };
            kinds
                .iter()
                .filter_map(|kind| slots.get(*kind))
                .map(|count| (*count).max(0) as usize)
                .sum()
        };
        let others = || {
            let buildings = city.buildings.iter().filter(|hall| **hall != museum);
            let halls = buildings.chain(city.wonders.keys());
            halls.filter(|hall| !themes.halls.contains(hall))
        };
        let elsewhere: usize = others()
            .map(|hall| slots(hall, &["art", "religious_art"]))
            .sum();
        let mut rest = art;
        if city.buildings.contains(&museum) && !themes.halls.contains(&museum) {
            let held = self.art_museum_works(&rest, elsewhere);
            rest.retain(|piece| !held.iter().any(|work| std::ptr::eq(*work, *piece)));
            halls.push((museum, held));
        }
        let over = rest.len().saturating_sub(elsewhere);
        let (mut spread, repeats) = by_new_artists(&rest);
        spread.extend(repeats);
        let in_full = spread.split_off(over);
        halls.push((crate::name!("hermitage"), in_full));
        if spread.is_empty() {
            return halls;
        }

        let mut open: Vec<(Name, usize)> = others()
            .filter(|hall| **hall != palace)
            .map(|hall| (*hall, slots(hall, &["any"])))
            .collect();
        if self.city_has_palace(city) {
            let own = slots(&palace, &["any"]);
            open.push((palace, own + self.leader_palace_slots(city.owner)));
        }
        if self.bank_holds_works(city) {
            open.push((crate::name!("bank"), city.keepsakes.bank_works as usize));
        }
        open.retain(|(_, slots)| *slots > 0);
        // New artists take the slots that would pay their next work least.
        open.sort_by_shared(|a, b| {
            let pays = |hall: Name| repeated_artist_pays(self, hall).0;
            pays(a.0).total_cmp(&pays(b.0))
        });
        let first = halls.len();
        halls.extend(open.iter().map(|(hall, _)| (*hall, Vec::new())));
        for piece in spread {
            let has_room = |at: &usize| halls[first + at].1.len() < open[*at].1;
            let is_new = |at: &usize| {
                let works = &halls[first + at].1;
                works.iter().all(|work| work.creator != piece.creator)
            };
            let at = (0..open.len())
                .filter(has_room)
                .find(is_new)
                .or_else(|| (0..open.len()).rev().find(has_room));
            let hall = at.map_or(first - 1, |at| first + at);
            halls[hall].1.push(piece);
        }
        halls
    }

    /// What each of the city's works of art pays where it hangs.
    fn art_on_show<'a>(
        &self,
        city: &City,
        pieces: &'a [GreatWorkPiece],
        themes: &AutomaticThemes,
    ) -> Vec<ShownArt<'a>> {
        let art = self.rules.parameters.great_work("art");
        let print = |piece: &GreatWorkPiece| {
            if piece.doubles_tourism && self.rules.parameters.great_work_rates.is_none() {
                art.tourism * 2.0
            } else {
                art.tourism
            }
        };
        let mut shown: Vec<ShownArt> = pieces
            .iter()
            .enumerate()
            .filter(|(place, piece)| is_art(piece) && themes.hold(*place))
            .map(|(_, piece)| ShownArt {
                piece,
                culture: 2.0 * art.culture,
                printed: print(piece),
                doubled: true,
                themed: false,
            })
            .collect();
        for (hall, works) in self.art_by_hall(city, pieces, themes) {
            // Trial only (`TRIAL_PRICE` 13): every full Art Museum of the seat named
            // `ours` is themed, as if its works had been moved between its cities.
            let gift = self.trial_pays(city.owner, 13);
            let themed = hall == crate::name!("art_museum")
                && works.len() == 3
                && (gift || themed_art(&works).is_some());
            let again = repeated_artist_pays(self, hall);
            for (i, &piece) in works.iter().enumerate() {
                let new = (gift && themed) || works[..i].iter().all(|by| by.creator != piece.creator);
                let printed = print(piece);
                let (culture, tourism) = if new { (art.culture, printed) } else { again };
                let times = if themed { 2.0 } else { 1.0 };
                shown.push(ShownArt {
                    piece,
                    culture: times * culture,
                    printed: tourism,
                    doubled: themed,
                    themed,
                });
            }
        }
        shown
    }

    /// Themed museums, repeated artists and the works worth more than their
    /// kind, as a correction to the flat rates the caller already paid.
    pub(super) fn great_work_extras(
        &self,
        pid: usize,
        cid: u32,
        pieces: &[GreatWorkPiece],
    ) -> GreatWorkExtras {
        self.great_work_extras_in(pid, cid, pieces, 0.0)
    }

    /// `great_work_extras` where the city's Governor adds `local_pct` to the
    /// Tourism of a work.
    pub(super) fn great_work_extras_in(
        &self,
        pid: usize,
        cid: u32,
        pieces: &[GreatWorkPiece],
        local_pct: f64,
    ) -> GreatWorkExtras {
        // A theme's 100% is of the printed Tourism, like every other percentage
        // on a Great Work, and a resolution that ends the kind's ends this too.
        let theme = |kind: &str| {
            if self.great_work_tourism(pid, kind) > 0.0 {
                self.printed_work_tourism(kind)
            } else {
                0.0
            }
        };
        let city = &self.cities[&cid];
        let themes = self.automatic_themes(city, pieces);
        let mut extras = GreatWorkExtras {
            themed: themes.halls.len(),
            ..GreatWorkExtras::default()
        };
        for (_, piece) in pieces
            .iter()
            .enumerate()
            .filter(|(place, piece)| themes.hold(*place) && !is_art(piece))
        {
            let (culture, faith) = self.printed_yields(piece);
            extras.culture += culture;
            extras.faith += faith;
            let printed =
                if piece.doubles_tourism && self.rules.parameters.great_work_rates.is_none() {
                    2.0
                } else {
                    1.0
                };
            extras.tourism += printed * theme(&piece.kind);
        }
        for piece in pieces.iter().filter(|piece| {
            self.rules.parameters.great_work_rates.is_none()
                && piece.doubles_tourism
                && !is_art(piece)
        }) {
            let local = if piece.kind == "artifact" {
                0.0
            } else {
                local_pct
            };
            extras.tourism += self.great_work_tourism_with(pid, &piece.kind, local);
            extras.culture += 2.0;
        }
        let art = self.art_on_show(city, pieces, &themes);
        if !art.is_empty() {
            let flat = self.great_work_tourism_with(pid, "art", local_pct);
            let rate = self.rules.parameters.great_work("art");
            for work in &art {
                extras.culture += work.culture - rate.culture;
                extras.tourism += work.tourism(art_factor(flat, rate.tourism)) - flat;
            }
            extras.themed += usize::from(art.iter().any(|work| work.themed));
        }
        let museum = crate::name!("archaeological_museum");
        if city.buildings.contains(&museum) && !themes.halls.contains(&museum) {
            let artifacts: Vec<&GreatWorkPiece> = pieces
                .iter()
                .filter(|piece| piece.kind == "artifact")
                .collect();
            if trio(&artifacts, |a, b| a.era == b.era).is_some() {
                extras.themed += 1;
                extras.culture += 3.0 * self.rules.parameters.great_work("artifact").culture;
                extras.tourism += 3.0 * theme("artifact");
            }
        }
        extras
    }

    /// What the Heritage Organization adds to a city's works of art, or takes
    /// away. It names one type of the four, sculpture, portrait, landscape or
    /// religious art, so it goes by the piece; the four other kinds of Great
    /// Work are whole kinds in `great_work_tourism`. `flat_pct` is what the
    /// city's Governor adds to the flat rate.
    pub(super) fn heritage_art_tourism(
        &self,
        pid: usize,
        cid: u32,
        pieces: &[GreatWorkPiece],
        flat_pct: f64,
    ) -> f64 {
        let Some(law) = self.active_congress_effects.iter().find(|effect| {
            effect.expires > self.turn && effect.resolution == "heritage_organization"
        }) else {
            return 0.0;
        };
        // Outcome A adds 100% to the type's Tourism and B ends it.
        let adds = law.outcome == "A";
        let named = |piece: &GreatWorkPiece| {
            is_art(piece)
                && piece.object.as_deref().map_or_else(
                    || piece.kind == "religious_art" && law.target == "religious",
                    |object| object == law.target,
                )
        };
        if !pieces.iter().any(named) {
            return 0.0;
        }
        let rate = art_factor(
            self.great_work_tourism_with(pid, "art", flat_pct),
            self.printed_work_tourism("art"),
        );
        let city = &self.cities[&cid];
        self.art_on_show(city, pieces, &self.automatic_themes(city, pieces))
            .iter()
            .filter(|work| named(work.piece))
            .map(|work| {
                if adds {
                    work.printed
                } else {
                    -work.tourism(rate)
                }
            })
            .sum()
    }
}

#[cfg(test)]
mod tests;
