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

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR set by Cargo");
    let out_path = Path::new(&out_dir);

    let is_wasm = env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32");
    if is_wasm {
        let data_out = out_path.join("data");
        fs::create_dir_all(&data_out).expect("create OUT_DIR/data");
        for name in DATA_JSON_FILES {
            let src = format!("../../data/{name}.json");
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
