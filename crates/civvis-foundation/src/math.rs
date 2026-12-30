//! The math library a game is allowed to call.
//!
//! IEEE-754 pins `sqrt` and the arithmetic operators to correct rounding and
//! only recommends it for `exp`, `ln`, `powf` and the rest. Rust's `f64`
//! methods call whatever the platform links, and those libraries round
//! differently on some inputs: Apple's own library gives other bits in its
//! Apple-chip build than in its Intel build for `exp` on 0.27% of inputs.
//!
//! A game asks these functions about odds, blows and prices, and then
//! compares the answers. Where two choices are near a tie, one unit in the
//! last place picks the other one, and the game goes another way from there:
//! one commit played a different game on an Apple-chip Mac than on an Intel
//! runner on about one map in a hundred, and the same game on both once every
//! call below came through here (`docs/FLOAT_DETERMINISM.md`).
//!
//! So everything that plays a game calls these, which are the `libm` crate's
//! and compute the same bits on every target, as [`crate::sphere::trig`] does
//! for the geometry of a map. `the_play_path_calls_no_platform_math` holds the
//! rule, and `every_target_computes_these_bits` holds the bits.

#[inline]
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}

/// `exp` in single precision, for odds fitted and kept as `f32`.
#[inline]
pub fn exp_f32(x: f32) -> f32 {
    libm::expf(x)
}

#[inline]
pub fn ln(x: f64) -> f64 {
    libm::log(x)
}

#[inline]
pub fn log10(x: f64) -> f64 {
    libm::log10(x)
}

#[inline]
pub fn powf(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// Files that may call the platform's own math, each with its reason.
    /// Nothing here decides what a seat does in a game.
    const NOT_PLAY: [(&str, &str); 7] = [
        (
            "crates/civvis-foundation/src/fractal.rs",
            "plate drift of map generation: a recorded exclusion of \
             docs/FLOAT_DETERMINISM.md, converting it could move every flat map",
        ),
        (
            "src/bin/",
            "programs around the games: statistics of their rows",
        ),
        ("src/doctrine.rs", "a paired statistic of finished games"),
        ("src/elo.rs", "ratings of finished games"),
        ("src/evolve.rs", "the search over rule lists, between games"),
        ("src/strategies.rs", "strengths fitted to finished games"),
        (
            "crates/civvis-runtime/src/valuenet.rs",
            "the value network's training and reading, not seated",
        ),
    ];

    fn workspace() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("civvis-foundation lives under crates/<name>")
            .to_path_buf()
    }

    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a readable source directory") {
            let path = entry.expect("a readable directory entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|end| end == "rs") {
                out.push(path);
            }
        }
    }

    /// A test file's sums are compared with a tolerance and decide no game.
    fn is_test_file(name: &str) -> bool {
        name.ends_with("tests.rs") || name.contains("/tests/")
    }

    /// The platform's math calls of every source file, as `file:line code`.
    fn platform_calls() -> Vec<(String, String)> {
        let workspace = workspace();
        let mut files = Vec::new();
        walk(&workspace.join("src"), &mut files);
        for entry in std::fs::read_dir(workspace.join("crates")).expect("crates/ is readable") {
            let source = entry.expect("a readable crate entry").path().join("src");
            if source.is_dir() {
                walk(&source, &mut files);
            }
        }
        files.sort();
        assert!(files.len() > 200, "the source walk found almost nothing");
        // Assembled, so that this file does not name a call it forbids.
        let platform: Vec<String> = [
            "exp", "exp2", "exp_m1", "ln", "ln_1p", "log", "log2", "log10", "powf", "sin", "cos",
            "tan", "asin", "acos", "atan", "atan2", "sin_cos", "sinh", "cosh", "tanh", "asinh",
            "acosh", "atanh", "cbrt", "hypot",
        ]
        .iter()
        .map(|name| format!(".{name}("))
        .collect();
        let mut calls = Vec::new();
        for file in &files {
            let name = file
                .strip_prefix(&workspace)
                .unwrap_or(file)
                .to_string_lossy()
                .replace('\\', "/");
            if is_test_file(&name) {
                continue;
            }
            let source = std::fs::read_to_string(file).expect("a readable source file");
            for (number, line) in source.lines().enumerate() {
                let code = line.split_once("//").map_or(line, |(before, _)| before);
                if platform.iter().any(|call| code.contains(call.as_str())) {
                    calls.push((
                        name.clone(),
                        format!("{name}:{} {}", number + 1, code.trim()),
                    ));
                }
            }
        }
        calls
    }

    /// The rule of this module, held by walking the source and not by a list
    /// of the files that obey it: a new file is under it by existing.
    #[test]
    fn the_play_path_calls_no_platform_math() {
        let calls = platform_calls();
        let excused = |name: &str| NOT_PLAY.iter().any(|(path, _)| name.starts_with(path));
        let offences: Vec<&String> = calls
            .iter()
            .filter(|(name, _)| !excused(name))
            .map(|(_, call)| call)
            .collect();
        assert!(
            offences.is_empty(),
            "these lines call the platform's own math library, which rounds \
             differently on an Apple chip and on an Intel one, so the same commit \
             plays a different game on each. Call `crate::math` (or \
             `crate::sphere::trig`) instead, or, if no seat's choice in a game \
             can depend on the line, add its file to NOT_PLAY with the reason: \
             {offences:#?}"
        );
    }

    /// An excuse is for a file that needs it: one that no longer calls the
    /// platform's library comes off the list and under the rule.
    #[test]
    fn every_excused_file_still_needs_its_excuse() {
        let calls = platform_calls();
        for (path, reason) in NOT_PLAY {
            assert!(
                calls.iter().any(|(name, _)| name.starts_with(path)),
                "{path} is excused ({reason}) and calls no platform math any more: \
                 take it off NOT_PLAY"
            );
        }
    }

    /// The same inputs on every target, drawn by integer arithmetic.
    fn inputs() -> impl Iterator<Item = (f64, f64)> {
        let mut bits = 0x9E37_79B9_7F4A_7C15_u64;
        let mut draw = move || {
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            (bits >> 11) as f64 / (1u64 << 53) as f64
        };
        (0..20_000).map(move |_| (draw(), draw()))
    }

    fn fold(digest: u64, bits: u64) -> u64 {
        (digest ^ bits).wrapping_mul(0x0000_0100_0000_01B3)
    }

    /// The bits of every function here over the ranges a game asks about. A
    /// target whose build of `libm` rounds another way fails here, on that
    /// target, before a game can part from the other machines' games.
    #[test]
    fn every_target_computes_these_bits() {
        let mut digest = 0xCBF2_9CE4_8422_2325_u64;
        for (a, b) in inputs() {
            // Blows and odds: exponents within a few units of zero.
            let x = 16.0 * a - 8.0;
            digest = fold(digest, exp(x).to_bits());
            digest = fold(digest, u64::from(exp_f32(x as f32).to_bits()));
            // Ratios and shares.
            let ratio = 1e-3 + 40.0 * b;
            digest = fold(digest, ln(ratio).to_bits());
            digest = fold(digest, log10(ratio).to_bits());
            // Prices and paces: the exponents the rules use, and any other.
            for exponent in [1.5, 1.3, 0.5, 0.1, 3.0 * a] {
                digest = fold(digest, powf(ratio, exponent).to_bits());
            }
            // A chair's mood is drawn with these two.
            let angle = std::f64::consts::TAU * a;
            digest = fold(digest, crate::sphere::trig::sin(angle).to_bits());
            digest = fold(digest, crate::sphere::trig::cos(angle).to_bits());
            digest = fold(digest, crate::sphere::trig::acos(2.0 * b - 1.0).to_bits());
        }
        assert_eq!(
            digest, PINNED_DIGEST,
            "this target's `libm` computes other bits than the pinned ones: \
             {digest:#018X}"
        );
    }

    const PINNED_DIGEST: u64 = 0x0EE5_2054_DB77_252F;

    /// Whole powers must come out whole: a city's growth threshold truncates
    /// `(pop - 1)^1.5`, and one unit in the last place under a whole number
    /// would cost every city a point of Food at those sizes.
    #[test]
    fn a_whole_power_comes_out_whole() {
        for root in 0u32..=40 {
            let n = f64::from(root * root);
            assert_eq!(powf(n, 1.5), f64::from(root * root * root), "{n}^1.5");
            assert_eq!(powf(n, 0.5), f64::from(root), "{n}^0.5");
        }
        assert_eq!(exp(0.0), 1.0);
        assert_eq!(exp_f32(0.0), 1.0);
        assert_eq!(ln(1.0), 0.0);
        assert_eq!(powf(7.3, 0.0), 1.0);
        assert_eq!(powf(7.3, 1.0), 7.3);
    }
}
