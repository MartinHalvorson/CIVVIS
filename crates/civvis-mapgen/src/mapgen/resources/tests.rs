//! The CPL resource pass distinguishes different hill and flat terrain lists.

use super::*;
use crate::setup::BaseRuleset;

#[test]
fn league_luxuries_obey_expanded_terrain_and_feature_rows() {
    let rules = Rules::base(BaseRuleset::CplPractice);
    let mut map = WorldMap::new(24, 16);
    let pos = (12, 8);
    map.tiles.get_mut(&(11, 8)).unwrap().terrain = crate::name!("grassland");
    for (resource, terrain, hills, feature, valid) in [
        ("p0k_opal", "desert", false, None, false),
        ("p0k_opal", "desert", true, None, true),
        ("p0k_opal", "plains", false, None, true),
        ("p0k_opal", "tundra", false, None, false),
        ("p0k_opal", "tundra", true, None, true),
        ("cvs_pomegranates", "grassland", true, None, false),
        ("cvs_pomegranates", "grassland", false, None, true),
        ("cvs_pomegranates", "plains", true, None, true),
        ("p0k_plums", "grassland", true, None, true),
        ("p0k_plums", "plains", true, None, false),
        ("p0k_papyrus", "plains", false, None, false),
        ("p0k_papyrus", "grassland", false, Some("marsh"), true),
        ("p0k_papyrus", "desert", false, Some("floodplains"), true),
        ("p0k_maple", "plains", true, None, true),
        ("p0k_penguins", "tundra", false, None, true),
        ("p0k_penguins", "snow", false, None, true),
        ("p0k_penguins", "desert", true, None, true),
        ("p0k_penguins", "coast", false, None, true),
    ] {
        let tile = map.tiles.get_mut(&pos).unwrap();
        tile.terrain = Name::new(terrain);
        tile.feature = feature.map(Name::new);
        tile.hills = hills;
        assert_eq!(
            can_have(&map, &rules, pos, Name::new(resource)),
            valid,
            "{resource} {terrain} {hills} {feature:?}"
        );
    }
    for adjacent in map.neighbors(pos) {
        map.tiles.get_mut(&adjacent).unwrap().terrain = crate::name!("coast");
    }
    assert!(!can_have(&map, &rules, pos, crate::name!("p0k_penguins")));
}
