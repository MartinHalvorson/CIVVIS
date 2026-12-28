//! Decode the native troops before deployment. The host uses odd-row offset
//! coordinates and may leave gaps between city-state player IDs.
use super::*;

pub(super) type Army = Vec<(Name, Pos)>;

impl Opening {
    pub(super) fn troops(
        &self,
        map: &WorldMap,
        rules: &Rules,
        starts: &[Pos],
        minors: &[(Pos, String)],
    ) -> Result<Option<Vec<Army>>, String> {
        let Some(records) = &self.armies else {
            return Ok(None);
        };
        let mut deployed = Vec::new();
        let mut used = BTreeSet::new();
        let centers: Vec<_> = starts
            .iter()
            .copied()
            .chain(minors.iter().map(|m| m.0))
            .collect();
        if records.len() != centers.len() {
            return Err("wrong number of recorded armies".into());
        }
        for (seat, units) in records.iter().enumerate() {
            let mut soldiers = Army::new();
            let mut center = None;
            let mut needs_settlement = false;
            for (host, x, y) in units {
                if !(0..self.width).contains(x) || !(0..self.height).contains(y) {
                    return Err("unit outside recorded world".into());
                }
                let at = hex::offset_to_axial(*x, *y);
                if host == "UNIT_SETTLER" || (seat >= starts.len() && host == "CITY") {
                    needs_settlement = seat >= starts.len() && host == "UNIT_SETTLER";
                    if center.replace(at).is_some() {
                        return Err("duplicate opening city or settler".into());
                    }
                    continue;
                }
                // The private Online Prince control has one Warrior per
                // major, including these three replacements, and two per minor.
                let kind = match host.as_str() {
                    "UNIT_WARRIOR" => "warrior",
                    "UNIT_AZTEC_EAGLE_WARRIOR" => "eagle_warrior",
                    "UNIT_GAUL_GAESATAE" => "gaesatae",
                    "UNIT_CVS_TAINO_UU" => "macana",
                    _ => return Err(format!("unsupported starting unit {host}")),
                };
                let tile = &map.tiles[&at];
                if !rules.is_passable(tile)
                    || rules.is_water(tile)
                    || !used.insert(at)
                    || (at != centers[seat] && centers.contains(&at))
                    || map.distance(at, centers[seat]) > 6
                {
                    return Err(format!(
                        "blocked, stacked or distant soldier in seat {seat}"
                    ));
                }
                soldiers.push((Name::new(kind), at));
            }
            if center != Some(centers[seat])
                || soldiers.len() != (if seat < starts.len() { 1 } else { 2 })
            {
                return Err(format!("army differs from start in seat {seat}"));
            }
            // A city-state can have either a city or a founding unit.
            // Keep that distinction without counting a Settler as an escort.
            if needs_settlement {
                soldiers.push((crate::name!("settler"), centers[seat]));
            }
            deployed.push(soldiers);
        }
        Ok(Some(deployed))
    }
}
