use super::*;

fn sample(from: Pos, to: Pos) -> ShortSightArc {
    ShortSightArc {
        positions: [from, to, (0, 0), (0, 0)],
        len: 2,
    }
}

#[test]
fn short_sight_arc_is_lazy_directed_and_reused() {
    let globe = build(3);
    assert!(globe.short_sight_arcs.get().is_none());
    let from = globe.positions().next().unwrap();
    let to = globe.ring(from, 2)[0];
    let first = globe
        .short_sight_arc(from, to, 2, || sample(from, to))
        .unwrap();
    assert!(std::ptr::eq(
        first,
        globe
            .short_sight_arc(from, to, 2, || sample(from, to))
            .unwrap()
    ));
    let reverse = globe
        .short_sight_arc(to, from, 2, || sample(to, from))
        .unwrap();
    assert!(!std::ptr::eq(first, reverse));
    assert_eq!(first.positions[0], from);
    assert_eq!(first.positions[first.len - 1], to);
    assert_eq!(reverse.positions[0], to);
    assert_eq!(reverse.positions[reverse.len - 1], from);
}

#[test]
fn unsupported_or_misidentified_short_sight_arc_does_not_poison_cache() {
    let globe = build(2);
    let from = globe.positions().next().unwrap();
    let to = globe.ring(from, 3)[0];
    for steps in [-1, 0, 1, 4, 200] {
        assert!(globe
            .short_sight_arc(from, to, steps, || panic!(
                "unsupported ray must remain scalar"
            ))
            .is_none());
    }
    assert!(globe.short_sight_arcs.get().is_none());
    assert!(globe
        .short_sight_arc((-999, -999), to, 3, || panic!("invalid origin"))
        .is_none());
    assert!(globe
        .short_sight_arc(from, (-999, -999), 3, || panic!("invalid target"))
        .is_none());
    assert!(globe
        .short_sight_arc(from, to, 2, || sample(from, to))
        .is_none());
    assert!(globe
        .short_sight_arc(from, to, 3, || sample(from, to))
        .is_some());
}

#[test]
fn short_sight_arc_budget_falls_back_without_allocating_rows() {
    let globe = build(2);
    assert!(globe.short_sight_arc_rows(0).is_none());
    let rows = globe.short_sight_arc_rows(SHORT_SIGHT_ARC_BYTES).unwrap();
    assert_eq!(rows.len(), globe.len());
    assert!(rows.iter().all(|row| row.get().is_none()));
    globe.short_sight_arcs.set(None).ok().unwrap();
    let from = globe.positions().next().unwrap();
    assert!(globe
        .short_sight_arc(from, globe.ring(from, 2)[0], 2, || panic!(
            "budget disabled"
        ))
        .is_none());
}

#[test]
fn a_sight_sweep_builds_only_the_missing_rays_and_visits_nothing_on_a_miss() {
    let globe = build(3);
    let from = globe.positions().next().unwrap();
    let to = globe.ring(from, 2)[0];
    let _ = globe
        .short_sight_arc(from, to, 2, || sample(from, to))
        .unwrap();
    for (radius, expected) in [
        (2, globe.ring(from, 2).len() - 1),
        (3, globe.ring(from, 3).len()),
        (2, 0),
    ] {
        let mut seen = Vec::new();
        let mut built = 0;
        assert!(globe.visit_short_sight(
            from,
            radius,
            |target, distance| {
                assert_ne!(target, to);
                assert_eq!(distance, radius);
                built += 1;
                sample(from, target)
            },
            |i, _| seen.push(globe.pos[i]),
        ));
        let mut disk = globe.disk(from, radius);
        disk.sort_unstable();
        seen.sort_unstable();
        assert_eq!(seen, disk);
        assert_eq!(built, expected);
    }
    assert!(globe.visit_short_sight(from, 3, |_, _| panic!("warm"), |_, _| {}));
    let unavailable = build(2);
    unavailable.short_sight_arcs.set(None).ok().unwrap();
    for (world, center, radius) in [
        (&globe, from, 4),
        (&globe, from, 1),
        (&globe, (-999, -999), 2),
        (&unavailable, unavailable.positions().next().unwrap(), 2),
    ] {
        assert!(!world.visit_short_sight(
            center,
            radius,
            |_, _| panic!("no ray"),
            |_, _| panic!("no visit")
        ));
    }
}
