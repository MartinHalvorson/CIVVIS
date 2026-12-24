//! The files the page is made of.
//!
//! `web/index.html` asks for its scripts and pictures by address. Each is one
//! row of [`FILES`]: the address, and the copy this build carries. What the
//! server serves, and which script tags get this process's address, are both
//! read off that table, so a file is added in one place.
//!
//! The `include_str!` lines are in `server.rs` and stay there:
//! `tools/harness_share.py --changed` finds the tests of a file of the page
//! beside the Rust file that takes it in, and those are `server/tests.rs`.

use super::{
    process_identity, EMBEDDED_APP_ARENA_JS, EMBEDDED_APP_CAMERA_JS, EMBEDDED_APP_CLOCK_JS,
    EMBEDDED_APP_DEBUGGER_JS, EMBEDDED_APP_FRONTDOOR_JS, EMBEDDED_APP_JS, EMBEDDED_APP_LAUNCHES_JS,
    EMBEDDED_APP_MOBIUS_JS, EMBEDDED_APP_MOMENTS_JS, EMBEDDED_APP_PALETTE_JS,
    EMBEDDED_APP_SETUP_JS, EMBEDDED_APP_SOLID_JS, EMBEDDED_APP_STANDINGS_JS,
    EMBEDDED_CIV6_CITY_BANNER_SHIELDS, EMBEDDED_CIV6_UNIT_FLAGS, EMBEDDED_CIV6_UNIT_FLAG_PLATES,
    EMBEDDED_CIV6_YIELD_ICONS, EMBEDDED_ENVIRONMENT_FEATURE_ATLAS, EMBEDDED_FEATURE_ATLAS,
    EMBEDDED_GROUND_BAKE_SHARED_JS, EMBEDDED_GROUND_BAKE_WORKER_JS, EMBEDDED_HIDDEN_MAP_MONSTERS,
    EMBEDDED_INDEX_HTML,
};

/// Every file the page asks for: its address, and the copy in this build.
#[rustfmt::skip] // One file a line, however long its name.
const FILES: &[(&str, &[u8])] = &[
    ("/assets/app_palette.js", EMBEDDED_APP_PALETTE_JS.as_bytes()),
    ("/assets/app_arena.js", EMBEDDED_APP_ARENA_JS.as_bytes()),
    ("/assets/app_launches.js", EMBEDDED_APP_LAUNCHES_JS.as_bytes()),
    ("/assets/app_clock.js", EMBEDDED_APP_CLOCK_JS.as_bytes()),
    ("/assets/app_standings.js", EMBEDDED_APP_STANDINGS_JS.as_bytes()),
    ("/assets/app_camera.js", EMBEDDED_APP_CAMERA_JS.as_bytes()),
    ("/assets/app_solid.js", EMBEDDED_APP_SOLID_JS.as_bytes()),
    ("/assets/app_mobius.js", EMBEDDED_APP_MOBIUS_JS.as_bytes()),
    ("/assets/app.js", EMBEDDED_APP_JS.as_bytes()),
    ("/assets/app_setup.js", EMBEDDED_APP_SETUP_JS.as_bytes()),
    ("/assets/app_debugger.js", EMBEDDED_APP_DEBUGGER_JS.as_bytes()),
    ("/assets/app_moments.js", EMBEDDED_APP_MOMENTS_JS.as_bytes()),
    ("/assets/app_frontdoor.js", EMBEDDED_APP_FRONTDOOR_JS.as_bytes()),
    ("/assets/ground_bake_shared.js", EMBEDDED_GROUND_BAKE_SHARED_JS.as_bytes()),
    ("/assets/ground_bake_worker.js", EMBEDDED_GROUND_BAKE_WORKER_JS.as_bytes()),
    ("/assets/feature-atlas.png", EMBEDDED_FEATURE_ATLAS),
    ("/assets/environment-feature-atlas.png", EMBEDDED_ENVIRONMENT_FEATURE_ATLAS),
    ("/assets/hidden-map-monsters.png", EMBEDDED_HIDDEN_MAP_MONSTERS),
    ("/assets/civ6-unit-flags.png", EMBEDDED_CIV6_UNIT_FLAGS),
    ("/assets/civ6-yield-icons.png", EMBEDDED_CIV6_YIELD_ICONS),
    ("/assets/civ6-unit-flag-plates.png", EMBEDDED_CIV6_UNIT_FLAG_PLATES),
    ("/assets/civ6-city-banner-shields.png", EMBEDDED_CIV6_CITY_BANNER_SHIELDS),
];

fn is_script(path: &str) -> bool {
    path.ends_with(".js")
}

/// The file at one of the addresses above, and its content type. A process
/// started in a checkout answers with the file on disk, so that an edit to the
/// page shows on the next reload; anywhere else, with the copy it carries.
pub(super) fn file(path: &str) -> Option<(&'static str, Vec<u8>)> {
    let (_, carried) = FILES.iter().find(|(address, _)| *address == path)?;
    let kind = if is_script(path) {
        "text/javascript; charset=utf-8"
    } else {
        "image/png"
    };
    let bytes = std::fs::read(format!("web{path}")).unwrap_or_else(|_| carried.to_vec());
    Some((kind, bytes))
}

/// The page itself, from the checkout or the build as [`file`] says.
pub(super) fn index_html() -> Vec<u8> {
    match std::fs::read_to_string("web/index.html") {
        Ok(page) => index_with_app_instance(&page, process_identity()),
        Err(_) => index_with_app_instance(EMBEDDED_INDEX_HTML, process_identity()),
    }
}

/// Give each native server's application scripts a new URL.
///
/// A follower can replace the local HTTP process while the operator's Chrome
/// tab remains open.  `Cache-Control: no-store` normally makes a document
/// reload enough, but an instance-specific script URL means that even a tab
/// with an older cache entry cannot keep executing the former server's UI.
pub(super) fn index_with_app_instance(page: &str, instance: u32) -> Vec<u8> {
    let mut page = page.to_string();
    for (path, _) in FILES.iter().filter(|(path, _)| is_script(path)) {
        // The debugger's script is fetched when it is first wanted, so its
        // address is in an attribute of its own.
        for tag in ["<script src=", "data-lazy-script="] {
            page = page.replacen(
                &format!("{tag}\"{path}\""),
                &format!("{tag}\"{path}?instance={instance}\""),
                1,
            );
        }
    }
    page.into_bytes()
}
