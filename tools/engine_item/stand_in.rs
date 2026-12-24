//! The two things around `gamecore.rs` that only a Windows computer with Civ VI has, in
//! their smallest form, for the rehearsal in `tools/engine_item.py`: built with `--cfg core`
//! it is the game's own library, without it a game that loads the item's.
//! Both write what happens to them into the file `CIVVIS_STAND_IN_LOG`.

use std::io::Write;

fn say(line: &str) {
    let path = std::env::var_os("CIVVIS_STAND_IN_LOG").expect("CIVVIS_STAND_IN_LOG");
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("the log opens");
    writeln!(log, "{line}").expect("the log takes a line");
}

#[cfg(core)]
mod core {
    use super::say;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static MADE: AtomicUsize = AtomicUsize::new(0);

    #[no_mangle]
    pub extern "system" fn DllCreateGameContext() -> *mut c_void {
        let made = MADE.fetch_add(1, Ordering::SeqCst) + 1;
        say(&format!("core: context {made} made"));
        (0x1000 + made) as *mut c_void
    }

    #[no_mangle]
    pub extern "system" fn DllDestroyGameContext(context: *mut c_void) {
        say(&format!(
            "core: context {} given back",
            context as usize - 0x1000
        ));
    }

    #[no_mangle]
    pub extern "system" fn EXP_GetTelemetrySessionHash() -> u64 {
        0x0123_4567_89AB_CDEF
    }

    #[no_mangle]
    pub extern "system" fn DllMain(
        _module: *mut c_void,
        reason: u32,
        _leaving: *mut c_void,
    ) -> i32 {
        if reason == 0 {
            say("core: let go");
        }
        1
    }
}

#[cfg(all(windows, not(core)))]
mod game {
    use super::say;
    use std::ffi::{c_char, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::time::Duration;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    /// Two games one after the other, each `seconds` long, as Civ VI plays them.
    pub fn play() {
        let mut arguments = std::env::args_os().skip(1);
        let library = arguments.next().expect("the library");
        let seconds: u64 = arguments
            .next()
            .and_then(|text| text.to_str()?.parse().ok())
            .expect("seconds");
        let name: Vec<u16> = library.encode_wide().chain([0]).collect();
        for game in 1..=2 {
            let module = unsafe { LoadLibraryW(name.as_ptr()) };
            assert!(!module.is_null(), "the item's library loads");
            let find = |name: &'static [u8]| {
                let found = unsafe { GetProcAddress(module, name.as_ptr().cast()) };
                assert!(!found.is_null(), "{}", String::from_utf8_lossy(name));
                found
            };
            let create: extern "system" fn() -> *mut c_void =
                unsafe { std::mem::transmute(find(b"DllCreateGameContext\0")) };
            let destroy: extern "system" fn(*mut c_void) =
                unsafe { std::mem::transmute(find(b"DllDestroyGameContext\0")) };
            let session: extern "system" fn() -> u64 =
                unsafe { std::mem::transmute(find(b"EXP_GetTelemetrySessionHash\0")) };
            let context = create();
            // A game core that kept what it knew from the game before would make its second.
            say(&format!(
                "game {game}: context {:#x}, session {:#x}",
                context as usize,
                session()
            ));
            std::thread::sleep(Duration::from_secs(seconds));
            destroy(context);
            unsafe { FreeLibrary(module) };
            say(&format!("game {game}: over"));
        }
    }
}

#[cfg(not(core))]
fn main() {
    #[cfg(windows)]
    game::play();
    #[cfg(not(windows))]
    say("nothing to play here");
}
