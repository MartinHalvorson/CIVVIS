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
    "parameters",
    "abilities",
    "leader_roster",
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

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        return;
    }

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR set by Cargo");
    // An overlay supplies only the rule tables it changes. Keep equal names
    // in separate folders, exactly as in the source tree.
    for folder in [
        "data",
        "mods/better-balanced-game",
        "mods/cpl-practice",
        "mods/modified-future-era",
        "mods/rise-and-fall",
        "mods/standard-rules",
    ] {
        if folder != "data" {
            // A new overlay file has no previous input timestamp.
            println!("cargo:rerun-if-changed=../../{folder}");
        }
        let output = Path::new(&out_dir).join(folder);
        fs::create_dir_all(&output).expect("create rules output folder");
        for name in DATA_JSON_FILES {
            let src = format!("../../{folder}/{name}.json");
            let dest = output.join(format!("{name}.json"));
            if !Path::new(&src).exists() {
                // Cargo can reuse OUT_DIR after a table has been deleted.
                if dest.exists() {
                    fs::remove_file(&dest).expect("remove stale rules output");
                }
                continue;
            }
            println!("cargo:rerun-if-changed={src}");
            let raw = fs::read(&src).unwrap_or_else(|e| panic!("read {src}: {e}"));
            fs::write(dest, minify_json(&raw))
                .unwrap_or_else(|e| panic!("write minified {src}: {e}"));
        }
    }
}
