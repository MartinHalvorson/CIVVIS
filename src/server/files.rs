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
    EMBEDDED_APP_SETUP_JS, EMBEDDED_APP_SOLID_JS, EMBEDDED_APP_STANDINGS_JS, EMBEDDED_APP_TOUCH_JS,
    EMBEDDED_CIV6_CITY_BANNER_SHIELDS, EMBEDDED_CIV6_UNIT_FLAGS, EMBEDDED_CIV6_UNIT_FLAG_PLATES,
    EMBEDDED_CIV6_YIELD_ICONS, EMBEDDED_ENVIRONMENT_FEATURE_ATLAS, EMBEDDED_FEATURE_ATLAS,
    EMBEDDED_GROUND_BAKE_SHARED_JS, EMBEDDED_GROUND_BAKE_WORKER_JS, EMBEDDED_HIDDEN_MAP_MONSTERS,
    EMBEDDED_INDEX_HTML,
};

use std::borrow::Cow;

enum Contents {
    Plain(&'static [u8]),
    #[cfg(all(feature = "packed-viewer", not(target_arch = "wasm32")))]
    Packed(&'static [u8], usize),
}

impl Contents {
    fn bytes(&self) -> Cow<'static, [u8]> {
        match *self {
            Self::Plain(bytes) => Cow::Borrowed(bytes),
            #[cfg(all(feature = "packed-viewer", not(target_arch = "wasm32")))]
            Self::Packed(bytes, len) => Cow::Owned(
                miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, len)
                    .expect("viewer file verified at build time"),
            ),
        }
    }
}

// Only the length of the original string goes into a packed build. Use the
// same address to find build.rs's copy and to answer the browser.
macro_rules! text {
    ($path:literal, $source:ident) => {{
        #[cfg(all(feature = "packed-viewer", not(target_arch = "wasm32")))]
        let file = Contents::Packed(
            include_bytes!(concat!(env!("OUT_DIR"), "/viewer", $path)),
            $source.len(),
        );
        #[cfg(not(all(feature = "packed-viewer", not(target_arch = "wasm32"))))]
        let file = Contents::Plain($source.as_bytes());
        ($path, file)
    }};
}

const INDEX: (&str, Contents) = text!("/index.html", EMBEDDED_INDEX_HTML);

/// Every file the page asks for: its address, and the copy in this build.
#[rustfmt::skip] // One file a line, however long its name.
const FILES: &[(&str, Contents)] = &[
    text!("/assets/app_palette.js", EMBEDDED_APP_PALETTE_JS),
    text!("/assets/app_arena.js", EMBEDDED_APP_ARENA_JS),
    text!("/assets/app_launches.js", EMBEDDED_APP_LAUNCHES_JS),
    text!("/assets/app_clock.js", EMBEDDED_APP_CLOCK_JS),
    text!("/assets/app_standings.js", EMBEDDED_APP_STANDINGS_JS),
    text!("/assets/app_camera.js", EMBEDDED_APP_CAMERA_JS),
    text!("/assets/app_solid.js", EMBEDDED_APP_SOLID_JS),
    text!("/assets/app_mobius.js", EMBEDDED_APP_MOBIUS_JS),
    text!("/assets/app.js", EMBEDDED_APP_JS),
    text!("/assets/app_setup.js", EMBEDDED_APP_SETUP_JS),
    text!("/assets/app_debugger.js", EMBEDDED_APP_DEBUGGER_JS),
    text!("/assets/app_moments.js", EMBEDDED_APP_MOMENTS_JS),
    text!("/assets/app_frontdoor.js", EMBEDDED_APP_FRONTDOOR_JS),
    text!("/assets/app_touch.js", EMBEDDED_APP_TOUCH_JS),
    text!("/assets/ground_bake_shared.js", EMBEDDED_GROUND_BAKE_SHARED_JS),
    text!("/assets/ground_bake_worker.js", EMBEDDED_GROUND_BAKE_WORKER_JS),
    ("/assets/feature-atlas.png", Contents::Plain(EMBEDDED_FEATURE_ATLAS)),
    ("/assets/environment-feature-atlas.png", Contents::Plain(EMBEDDED_ENVIRONMENT_FEATURE_ATLAS)),
    ("/assets/hidden-map-monsters.png", Contents::Plain(EMBEDDED_HIDDEN_MAP_MONSTERS)),
    ("/assets/civ6-unit-flags.png", Contents::Plain(EMBEDDED_CIV6_UNIT_FLAGS)),
    ("/assets/civ6-yield-icons.png", Contents::Plain(EMBEDDED_CIV6_YIELD_ICONS)),
    ("/assets/civ6-unit-flag-plates.png", Contents::Plain(EMBEDDED_CIV6_UNIT_FLAG_PLATES)),
    ("/assets/civ6-city-banner-shields.png", Contents::Plain(EMBEDDED_CIV6_CITY_BANNER_SHIELDS)),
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
    let bytes =
        std::fs::read(format!("web{path}")).unwrap_or_else(|_| carried.bytes().into_owned());
    Some((kind, bytes))
}

/// The page itself, from the checkout or the build as [`file`] says.
pub(super) fn index_html() -> Vec<u8> {
    match std::fs::read_to_string("web/index.html") {
        Ok(page) => index_with_app_instance(&page, process_identity()),
        Err(_) => index_with_app_instance(
            std::str::from_utf8(&INDEX.1.bytes()).expect("index.html is UTF-8"),
            process_identity(),
        ),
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

#[cfg(any())]
fn every_embedded_file_matches_its_source_even_without_a_checkout() {
    let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
    for (path, carried) in std::iter::once(&INDEX).chain(FILES) {
        // Read the embedded fallback directly. file() would find the checkout.
        let source = std::fs::read(web.join(&path[1..])).unwrap();
        assert!(carried.bytes().as_ref() == source, "mismatch at {path}");
        #[cfg(all(feature = "packed-viewer", not(target_arch = "wasm32")))]
        if is_script(path) || *path == "/index.html" {
            assert!(matches!(carried, Contents::Packed(_, _)), "{path}");
        }
    }
}
