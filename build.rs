use std::env;
use std::fs;
use std::path::Path;

/// Extract only the header sample counts and the five columns `src/routes.rs`
/// reads from `GENE_HEURISTIC_RANKING.md` into a compact TSV so the browser
/// bundle does not carry ~190 KB of redundant markdown columns and prose.
///
/// A gene's sentence is the one `beta/rule_words.json` has for it, written for
/// a visitor, and the ranking's own only where that file has none: most of the
/// ranking's say where the code is and not what it does.
fn build_compact_gene_ranking(markdown: &str, words: &str) -> String {
    // One `"tag": "sentence"` a line, with nothing escaped, which
    // `the_gene_program_route_reports_the_ledger_and_vouches_for_armed_tags` holds it to.
    let words: std::collections::HashMap<&str, &str> = words
        .lines()
        .filter_map(|line| {
            let (tag, sentence) = line.trim().trim_end_matches(',').split_once("\": \"")?;
            Some((tag.strip_prefix('"')?, sentence.strip_suffix('"')?))
        })
        .collect();

    let header = markdown
        .lines()
        .find(|line| line.starts_with("| Rank |"))
        .unwrap_or("");
    let seats: u64 = header
        .split("(n=")
        .skip(1)
        .filter_map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_digit() || *c == ',')
                .filter(char::is_ascii_digit)
                .collect::<String>()
                .parse::<u64>()
                .ok()
        })
        .sum();
    let newest_end = header
        .split("end=")
        .nth(1)
        .map(|rest| rest.chars().take(5).collect::<String>())
        .unwrap_or_default();

    let mut out = String::with_capacity(markdown.len() / 3);
    out.push_str(&seats.to_string());
    out.push('\t');
    out.push_str(&newest_end);
    out.push('\n');

    fn strip_pct(cell: Option<&String>) -> &str {
        cell.and_then(|s| s.strip_suffix('%'))
            .map(str::trim)
            .unwrap_or("")
    }
    for line in markdown.lines() {
        let cells: Vec<String> = line
            .replace("\\|", "\u{0}")
            .split('|')
            .map(|cell| cell.trim().replace('\u{0}', "|"))
            .collect();
        if cells.len() < 5 {
            continue;
        }
        let tag_cell = &cells[2];
        if tag_cell.len() < 3 || !tag_cell.starts_with('`') || !tag_cell.ends_with('`') {
            continue;
        }
        let tag = &tag_cell[1..tag_cell.len() - 1];
        let rank = cells[1].trim();
        let p_helps = strip_pct(cells.get(6));
        let diff_points = strip_pct(cells.get(12));
        let desc = words.get(tag).map_or_else(
            || cells[3].replace(['\t', '\n', '\r'], " "),
            |sentence| (*sentence).to_string(),
        );
        out.push_str(tag);
        out.push('\t');
        out.push_str(rank);
        out.push('\t');
        out.push_str(p_helps);
        out.push('\t');
        out.push_str(diff_points);
        out.push('\t');
        out.push_str(&desc);
        out.push('\n');
    }
    out
}

/// Only the downloadable simulator needs compressed copies of the viewer.
/// Keep the inputs and the outputs separate so that a local edit still wins.
#[cfg(feature = "packed-viewer")]
fn pack_viewer(out: &Path) {
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        return;
    }
    let source = Path::new("web");
    let scripts = source.join("assets");
    println!("cargo:rerun-if-changed=web/assets");
    println!("cargo:rerun-if-changed=web/index.html");
    let dest = out.join("viewer");
    fs::create_dir_all(dest.join("assets")).expect("create packed viewer directory");
    let files = fs::read_dir(scripts)
        .expect("read viewer assets")
        .map(|entry| entry.expect("read viewer asset").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "js"))
        .chain([source.join("index.html")]);
    for path in files {
        let bytes = fs::read(&path).expect("read viewer file");
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&bytes, 6);
        // Verify the exact same decoder and bound as the server before shipping.
        let check = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&packed, bytes.len())
            .expect("unpack viewer file");
        assert!(check == bytes, "viewer file changed: {}", path.display());
        fs::write(dest.join(path.strip_prefix(source).unwrap()), packed)
            .expect("write packed viewer file");
    }
}

fn main() {
    // The promoted binary name (or its launch environment) supplies its
    // revision at runtime. Keeping that identity out of Cargo's inputs lets a
    // tool-only HEAD change reuse the optimized engine build. Cargo otherwise
    // reruns even an empty build script for every package-file change. Rust
    // sources and include_str!/include_bytes! inputs remain compiler-tracked.
    println!("cargo:rerun-if-changed=build.rs");

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR set by Cargo");
    let out_path = Path::new(&out_dir);
    #[cfg(feature = "packed-viewer")]
    pack_viewer(out_path);

    if Path::new("GENE_HEURISTIC_RANKING.md").exists() {
        println!("cargo:rerun-if-changed=GENE_HEURISTIC_RANKING.md");
        let ranking_md = fs::read_to_string("GENE_HEURISTIC_RANKING.md")
            .expect("GENE_HEURISTIC_RANKING.md is readable");
        println!("cargo:rerun-if-changed=beta/rule_words.json");
        let words = fs::read_to_string("beta/rule_words.json").unwrap_or_default();
        let compact = build_compact_gene_ranking(&ranking_md, &words);
        fs::write(out_path.join("gene_ranking_compact.tsv"), compact)
            .expect("write gene_ranking_compact.tsv");
    }
}
