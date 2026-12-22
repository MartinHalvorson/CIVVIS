use std::env;
use std::fs;
use std::path::Path;

const DATA_JSON_FILES: &[&str] = &[
    "terrains",
    "features",
    "resources",
    "improvements",
    "units",
    "districts",
    "buildings",
    "wonders",
    "great_people",
    "governors",
    "projects",
    "techs",
    "civics",
    "governments",
    "policies",
    "promotions",
    "modifiers",
    "beliefs",
    "civs",
    "agendas",
    "difficulties",
    "cheat_scale",
    "speeds",
    "goody_huts",
    "eras",
    "wmds",
    "tree_effects",
    "disasters",
    "dedications",
    "historic_moments",
    "city_states",
];

/// Strip insignificant JSON whitespace outside quoted strings without changing
/// any token, UTF-8 byte sequence, string escape, number, or key ordering.
fn minify_json(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut in_string = false;
    let mut escape = false;
    for &b in input {
        if in_string {
            out.push(b);
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
        } else {
            match b {
                b' ' | b'\t' | b'\r' | b'\n' => {}
                b'"' => {
                    in_string = true;
                    out.push(b'"');
                }
                _ => out.push(b),
            }
        }
    }
    out
}

/// Extract only the header sample counts and the five columns `src/routes.rs`
/// reads from `GENE_HEURISTIC_RANKING.md` into a compact TSV so the browser
/// bundle does not carry ~190 KB of redundant markdown columns and prose.
fn build_compact_gene_ranking(markdown: &str) -> String {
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
        let desc = cells[3].replace(['\t', '\n', '\r'], " ");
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

fn main() {
    // The promoted binary name (or its launch environment) supplies its
    // revision at runtime. Keeping that identity out of Cargo's inputs lets a
    // tool-only HEAD change reuse the optimized engine build. Cargo otherwise
    // reruns even an empty build script for every package-file change. Rust
    // sources and include_str!/include_bytes! inputs remain compiler-tracked.
    println!("cargo:rerun-if-changed=build.rs");

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR set by Cargo");
    let out_path = Path::new(&out_dir);

    if Path::new("GENE_HEURISTIC_RANKING.md").exists() {
        println!("cargo:rerun-if-changed=GENE_HEURISTIC_RANKING.md");
        let ranking_md = fs::read_to_string("GENE_HEURISTIC_RANKING.md")
            .expect("GENE_HEURISTIC_RANKING.md is readable");
        let compact = build_compact_gene_ranking(&ranking_md);
        fs::write(out_path.join("gene_ranking_compact.tsv"), compact)
            .expect("write gene_ranking_compact.tsv");
    }

    let is_wasm = env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32");
    if is_wasm {
        let data_out = out_path.join("data");
        fs::create_dir_all(&data_out).expect("create OUT_DIR/data");
        for name in DATA_JSON_FILES {
            let src = format!("data/{name}.json");
            if !Path::new(&src).exists() {
                continue;
            }
            println!("cargo:rerun-if-changed={src}");
            let raw = fs::read(&src).unwrap_or_else(|e| panic!("read {src}: {e}"));
            let min = minify_json(&raw);
            fs::write(data_out.join(format!("{name}.json")), min)
                .unwrap_or_else(|e| panic!("write minified {name}.json: {e}"));
        }
    }
}
