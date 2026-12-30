use super::*;
use crate::world::Topology;

#[test]
fn dense_sites_keep_the_order_of_the_disk_before_wrapping() {
    let mut g = Game::new_full(2, 30, 18, 48182, 200, 0, false);
    let (width, height) = (g.map.width, g.map.height);
    assert!(width > 5 && height > 5);
    for shape in [Topology::Cylinder, Topology::Rectangle, Topology::Mobius] {
        g.map.topology = shape;
        for col in 0..width {
            for row in 0..height {
                let pos = crate::hex::offset_to_axial(col, row);
                let mut out = [((0, 0), usize::MAX); 19];
                let index = index_site_rings(&g, pos, &mut out);
                if !(2..height - 2).contains(&row)
                    || (shape != Topology::Cylinder && !(2..width - 2).contains(&col))
                {
                    assert_eq!(index, None);
                    continue;
                }
                assert_eq!(index.unwrap(), g.map.tiles.index_of(pos).unwrap());
                let mut disk = crate::hex::disk(pos, 2).into_iter().filter(|p| *p != pos);
                for (entry, radius) in out.iter().zip(SITE_RINGS.distance) {
                    let p = disk.next().unwrap();
                    assert_eq!(radius, crate::hex::distance(pos, p));
                    let p = g.map.folded(p);
                    assert_eq!(*entry, (p, g.map.tiles.index_of(p).unwrap()));
                }
                assert_eq!(disk.next(), None);
                assert_eq!(out[18].1, usize::MAX);
            }
        }
    }
}
