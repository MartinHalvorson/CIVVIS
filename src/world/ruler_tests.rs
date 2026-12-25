use super::*;
use crate::sphere::Solid;

/// A ruler measures what the map measures, to and from, on every shape of map.
#[test]
fn a_ruler_reads_the_maps_own_distances() {
    let maps = [
        WorldMap::new(14, 9),
        WorldMap::mobius(12, 7),
        WorldMap::arena(11, 8),
        WorldMap::solid(Solid::Icosahedron, 4),
        WorldMap::solid(Solid::Tetrahedron, 5),
        WorldMap::portal_template(3, 3).0,
    ];
    for map in &maps {
        // A place that is not on the map is measured too.
        let places = || map.tiles.keys().copied().chain([(-40, 3), (90, -2)]);
        for from in places() {
            let ruler = map.ruler(from);
            for to in places() {
                let steps = map.distance(from, to);
                let case = format!("{:?}: {from:?} to {to:?}", map.topology);
                assert_eq!(ruler.to(to), steps, "{case}");
                assert_eq!(map.distance(to, from), steps, "{case}, and back");
                let near = (steps <= 5).then_some(steps);
                assert_eq!(ruler.within(to, 5), near, "{case}, within 5");
                assert_eq!(map.distance_capped(to, from, 5) <= 5, ruler.reaches(to, 5));
            }
        }
    }
}
