use super::*;
use crate::name;

fn menu(keys: &[ProductionKey]) -> Offers {
    keys.iter()
        .map(|k| (k.to_block_string(), HostMenuEntry::default()))
        .collect()
}

fn compare(cities: &Arc<Cities>, keys: &[ProductionKey]) {
    for &key in keys.iter().chain(keys.iter().rev()) {
        for (&cid, offers) in cities.iter() {
            let actual = Lookup::new(cities, cid).contains(offers, key);
            assert_eq!(
                actual,
                offers.contains_key(&key.to_block_string()),
                "{cid} {key:?}"
            );
        }
    }
}

#[test]
fn a_hit_or_miss_is_for_one_city_one_kind_and_one_formation() {
    use ProductionKey::*;
    let n = name!("warrior");
    let keys = [
        Unit(n),
        Formation(n, 1),
        Formation(n, 2),
        Building(n),
        District(n),
        Wonder(n),
        Repair(n),
        Product(n),
        Project(n),
    ];
    assert_eq!(slot(Unit(n)), slot(Building(n)));
    let mut cities = Cities::new();
    for cid in [0, 1, 2, 7, 31, 32, 33, 65, u32::MAX] {
        cities.insert(cid, menu(&keys[..cid as usize % keys.len()]));
    }
    compare(&Arc::new(cities), &keys);
}

#[test]
fn replacing_or_editing_an_offer_forgets_both_positive_and_negative_answers() {
    let keys = [
        ProductionKey::Unit(name!("warrior")),
        ProductionKey::Building(name!("monument")),
    ];
    let mut cities = Arc::new(Cities::from([(1, menu(&keys[..1]))]));
    compare(&cities, &keys);
    // Just one strong owner. Its in-place edit must also invalidate.
    Arc::make_mut(&mut cities).insert(1, menu(&keys[1..]));
    compare(&cities, &keys);
    let earlier = cities.clone();
    Arc::make_mut(&mut cities).insert(1, menu(&[]));
    for c in [&cities, &earlier, &cities] {
        compare(c, &keys);
    }
    cities = Arc::new(Cities::from([(1, menu(&keys))]));
    compare(&cities, &keys);
}
