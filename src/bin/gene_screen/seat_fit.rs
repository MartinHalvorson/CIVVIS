//! The adjusted win regression has a special design. Every entry is ±1,
//! including the intercept. Its unweighted cross product therefore needs
//! only the number of disagreements per pair of columns.
use super::{ols_column_sets, ols_owned_rows, ols_threads, symmetric_product, OlsDesign};

/// Callers have already checked the genome's character count. A normal
/// genome therefore has one byte per gene. Retain the same character
/// indexing as Row::bits even for an unusual legacy value.
pub(super) fn enabled(genome: &str, genes: usize, index: usize) -> bool {
    if genome.len() == genes {
        genome.as_bytes()[index] == b'1'
    } else {
        genome.chars().nth(index) == Some('1')
    }
}

/// Inspect just this family's positions. The regression omits a row that
/// enabled more than one version, even in an old unrestricted screen.
pub(super) fn family_level(genome: &str, genes: usize, family: &[usize]) -> Option<usize> {
    let mut level = 0;
    for (version, &index) in family.iter().enumerate() {
        if enabled(genome, genes, index) {
            if level != 0 {
                return None;
            }
            level = version + 1;
        }
    }
    Some(level)
}

pub(super) fn signed_design(rows: &[Vec<f64>]) -> Option<OlsDesign> {
    let width = rows.first()?.len();
    if width == 0 || rows.len() < width + 10 {
        return None;
    }
    let sets = ols_column_sets(width, ols_threads(width));
    let product = signed_cross_product(rows, width, &sets);
    OlsDesign::from_cross_product(&product, sets)
}

fn signed_cross_product(rows: &[Vec<f64>], width: usize, sets: &[Vec<usize>]) -> Vec<Vec<f64>> {
    // Pack in row order a word at a time. In the last block the unused
    // high bits agree for every column, including the intercept.
    let mut columns: Vec<Vec<u64>> = (0..width)
        .map(|_| Vec::with_capacity(rows.len().div_ceil(64)))
        .collect();
    let mut words = vec![0_u64; width];
    for block in rows.chunks(64) {
        words.fill(0);
        for row in block {
            debug_assert_eq!(row.len(), width);
            for (word, &x) in words.iter_mut().zip(row) {
                debug_assert!(x == 1.0 || x == -1.0);
                *word = (*word << 1) | u64::from(x > 0.0);
            }
        }
        for (column, word) in columns.iter_mut().zip(&words) {
            column.push(*word);
        }
    }

    // Each disagreement contributes −1 instead of +1. The original
    // floating-point sums are exact integers for these row counts. Keep
    // the ordinary products and their addition order for all residuals,
    // arbitrary regressors and the game timing fits.
    let product = ols_owned_rows(width, sets, |mine, out| {
        for (&i, acc) in mine.iter().zip(out) {
            for j in i..width {
                let different: u64 = columns[i]
                    .iter()
                    .zip(&columns[j])
                    .map(|(x, y)| u64::from((x ^ y).count_ones()))
                    .sum();
                acc[j] = rows.len() as f64 - 2.0 * different as f64;
            }
        }
    });
    symmetric_product(product)
}

#[cfg(test)]
mod tests {
    use super::super::{
        cluster_groups, clustered_estimates, ols_clustered, weighted_cross_product, GeneColumn,
    };
    use super::*;

    #[test]
    fn family_levels_follow_header_indices_and_skip_overlapping_versions() {
        let family = [4, 0, 2];
        assert_eq!(family_level("01010", 5, &family), Some(0));
        assert_eq!(family_level("01011", 5, &family), Some(1));
        assert_eq!(family_level("10010", 5, &family), Some(2));
        assert_eq!(family_level("0é110", 5, &family), Some(3));
        assert_eq!(family_level("10110", 5, &family), None);
    }

    #[test]
    fn signed_products_include_partial_words_and_match_the_dense_fit() {
        let mut seed = 9147_u64;
        let mut sign = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            if seed >> 63 == 0 {
                -1.0
            } else {
                1.0
            }
        };
        for (n, width) in [
            (11, 1),
            (12, 2),
            (63, 7),
            (64, 7),
            (65, 7),
            (127, 66),
            (128, 9),
            (129, 11),
        ] {
            let rows: Vec<Vec<_>> = (0..n)
                .map(|_| {
                    std::iter::once(1.0)
                        .chain((1..width).map(|_| sign()))
                        .collect()
                })
                .collect();
            let sets = ols_column_sets(width, 3);
            assert_eq!(
                signed_cross_product(&rows, width, &sets),
                weighted_cross_product(&rows, width, &sets, |_| 1.0)
            );
            let games: Vec<_> = (0..n).map(|i| ((i % 9) as u64, 0)).collect();
            let y: Vec<_> = (0..n).map(|i| (i % 7) as f64 / 7.0).collect();
            let expected = ols_clustered(&rows, &y, &games).unwrap();
            let fit = signed_design(&rows).unwrap();
            let actual = clustered_estimates(&fit, &rows, &y, &cluster_groups(&games)).unwrap();
            assert_eq!(actual.len(), expected.len());
            for ((b, se), (b0, se0)) in actual.into_iter().zip(expected) {
                assert_eq!(b.to_bits(), b0.to_bits());
                assert_eq!(se.to_bits(), se0.to_bits());
            }
        }
        assert!(signed_design(&[]).is_none());
        assert!(signed_design(&vec![vec![1.0, -1.0]; 11]).is_none());
        assert!(signed_design(&vec![vec![1.0, 1.0]; 64]).is_none());
    }

    #[test]
    fn each_outcome_keeps_its_own_residuals_and_empty_arm_floor() {
        let design: Vec<_> = (0..87)
            .map(|i| [1.0, if i % 3 == 0 { 1.0 } else { -1.0 }])
            .collect();
        let keys: Vec<_> = (0..87).map(|i| (i % 11, 0)).collect();
        let gene = GeneColumn::new(design, cluster_groups(&keys));
        for outcome in [
            (0..87).map(|i| (i % 8) as f64 / 8.0).collect::<Vec<_>>(),
            (0..87).map(|i| f64::from(u8::from(i % 6 == 0))).collect(),
            (0..87).map(|i| f64::from(u8::from(i % 5 == 0))).collect(),
        ] {
            let (b, se) = ols_clustered(&gene.design, &outcome, &keys).unwrap()[1];
            let expected = (2.0 * b, (2.0 * se).max(gene.empty_arm_floor(&outcome)));
            assert_eq!(gene.contrast(&outcome), expected);
            assert_eq!(gene.contrast(&outcome), expected);
        }
        let constant = GeneColumn::new(vec![[1.0, 1.0]; 87], cluster_groups(&keys));
        assert_eq!(constant.contrast(&[1.0; 87]), (1.0, f64::INFINITY));
        assert_eq!(constant.contrast(&[0.0; 87]), (0.0, f64::INFINITY));
    }
}
