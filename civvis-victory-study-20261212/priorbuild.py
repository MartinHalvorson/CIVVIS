"""Coupled draws across all eligible version families in a sandbox build only."""
from pathlib import Path
import os,json,difflib
d=Path(os.environ['D']);folder=d/'priorbin'
folder.mkdir(exist_ok=True)
orig=d/'diagnostic'/'src/bin'
if not (folder/'gene_screen').exists():(folder/'gene_screen').symlink_to(orig/'gene_screen')
source=(orig/'gene_screen.rs').read_text()
s=source.replace('            "--live-genome",\n            "--target-mix",','            "--target-mix",')
assert s!=source
i=s.index('        let family_p: f64 = candidates.iter().map', s.index('fn draw_genome('))
j=s.index('            genome[pick] = true;',i)
s=s[:i]+'''        // Offline matched experiment. Retain the unmodified family distribution
        // on its original mass. Only the extra probability is available for new
        // activations. A previously unpriced family can now favor one version.
        static CONTROL: std::sync::OnceLock<Vec<f64>> = std::sync::OnceLock::new();
        let original = CONTROL.get_or_init(|| {
            let table = gene_table();
            assert_eq!(table.len(), probabilities.len());
            // The five 5% singleton caps never apply to a version family.
            on_probabilities(&table, &vec![true; table.len()], 0.25, 0.75, families)
        });
        assert!(candidates.iter().all(|&i| probabilities[i] >= original[i]));
        let family_p: f64 = candidates.iter().map(|&i| probabilities[i]).sum();
        let control_p: f64 = candidates.iter().map(|&i| original[i]).sum();
        let uniform = rng.f64();
        if uniform < family_p.min(1.0) {
            // Draw a second random number exactly when the control did.
            let existing = uniform < control_p;
            let mut roll = if existing {
                rng.f64() * control_p
            } else {
                uniform - control_p
            };
            let mut pick = candidates[candidates.len() - 1];
            for &i in &candidates {
                let weight = if existing {
                    original[i]
                } else {
                    probabilities[i] - original[i]
                };
                if roll < weight {
                    pick = i;
                    break;
                }
                roll -= weight;
            }
'''+s[j:]
needle='    let probabilities = &header.prior;\n    if limited {'
assert s.count(needle)==1
s=s.replace(needle,'''    let probabilities = &header.prior;
    if std::env::var_os("TRIAL_DRAWS_ONLY").is_some() {
        println!("TRIAL {}", serde_json::to_string(&header).unwrap());
        for game in 0..target_games {
            for seat in 0..players {
                let g = draw_genome(start_seed, game, players, seat, probabilities, &families);
                println!("BITS {game} {seat} {}", genome_string(&g));
            }
        }
        return;
    }
    if limited {''')
(folder/'gene_screen.rs').write_text(s)
(d/'evidence/prior-probe.diff').write_text(''.join(difflib.unified_diff(source.splitlines(keepends=True),s.splitlines(keepends=True),fromfile='a/src/bin/gene_screen.rs',tofile='b/src/bin/gene_screen.rs')))
