use super::*;

/// The pairs are `expected`, and every pair of the first seats and the last is told so.
fn assert_same(wars: &WarPairs, expected: &BTreeSet<Pair>) {
    assert_eq!(**wars, *expected);
    assert_eq!(wars.is_empty(), expected.is_empty());
    for a in (0..8).chain(60..70) {
        for b in (0..8).chain(60..70) {
            let pair = (a, b);
            assert_eq!(wars.contains(&pair), expected.contains(&pair), "{pair:?}");
        }
    }
}

/// Wars begin and end at random, and a plain set of pairs is written beside them. Some seats
/// are past the last one with a bit, and some pairs name the later seat first.
#[test]
fn the_bits_say_what_the_pairs_say() {
    let mut bits = 0x2545_F491_4F6C_DD1D_u64;
    let mut draw = move |below: usize| {
        bits ^= bits << 13;
        bits ^= bits >> 7;
        bits ^= bits << 17;
        (bits >> 8) as usize % below
    };
    let (mut wars, mut expected) = (WarPairs::default(), BTreeSet::new());
    for step in 0..3_000 {
        let mut seat = || {
            let seat = draw(14);
            if seat < 8 {
                seat
            } else {
                seat + 54
            }
        };
        let pair = (seat(), seat());
        match draw(40) {
            0 => {
                wars.clear();
                expected.clear();
            }
            1 => {
                wars.retain(|&(a, _)| a != pair.0);
                expected.retain(|&(a, _)| a != pair.0);
            }
            2 => {
                let more = [pair, (pair.1, pair.0), (1, 63), (63, 64)];
                wars.extend(more);
                expected.extend(more);
            }
            3..=20 => assert_eq!(wars.remove(&pair), expected.remove(&pair), "step {step}"),
            _ => assert_eq!(wars.insert(pair), expected.insert(pair), "step {step}"),
        }
        assert_same(&wars, &expected);
    }
}

#[test]
fn a_copy_keeps_its_wars_when_the_other_makes_peace() {
    let wars: WarPairs = [(0, 1), (2, 5), (3, 70)].into_iter().collect();
    let mut peace = wars.clone();
    assert_eq!(peace, wars);
    assert!(peace.remove(&(0, 1)));
    assert!(peace.remove(&(3, 70)));
    assert_ne!(peace, wars);
    assert_same(&peace, &BTreeSet::from([(2, 5)]));
    assert_same(&wars, &BTreeSet::from([(0, 1), (2, 5), (3, 70)]));
    // Nothing to write leaves the copies sharing what they hold.
    let mut same = wars.clone();
    assert!(!same.insert((0, 1)) && !same.remove(&(1, 0)));
    assert!(Arc::ptr_eq(&same.0, &wars.0));
    assert_eq!(
        wars.into_iter().collect::<Vec<_>>(),
        [(0, 1), (2, 5), (3, 70)]
    );
}
