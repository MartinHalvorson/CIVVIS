//! The game core library the CIVVIS Engine item names in Civ VI's `GameCores` table
//! (docs/CIV6_ENGINE_ITEM.md). Windows only: Civ VI loads
//! `<item>/Binaries/Win64/CivvisGameCore_FinalRelease.dll` for a Gathering Storm game in
//! place of its own library. This one does two things: it starts the CIVVIS program that
//! ships in the item, and hands every call through to the library of the game.
//!
//! What the game asks a game core for was read from the interface of its own library
//! (`GameCore_XP2_FinalRelease.dll`): a context is made without arguments, and given back
//! with one. The game's memory is never touched, and nothing here can stop a game from
//! starting except a missing original, which no installation of Gathering Storm lacks.
//!
//! One file without dependencies, built by `tools/engine_item.py` with `rustc` alone.
#![cfg_attr(windows, allow(non_snake_case))]
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};

/// The program in the item, and what it is asked to do: play the rivals of the person's
/// Single Player games until Civ VI is closed.
const PROGRAM: [&str; 3] = ["App", "civvis-hotseat", "civvis-hotseat.exe"];
const ARGUMENTS: &str = "single-player --from-game";

/// `<item>/Binaries/Win64/<this library>` -> the item's program.
fn program(library: &Path) -> Option<PathBuf> {
    let item = library.parent()?.parent()?.parent()?;
    Some(
        PROGRAM
            .iter()
            .fold(item.to_path_buf(), |path, part| path.join(part)),
    )
}

/// `<game>/Base/Binaries/<Win64Steam, Win64EOS, ...>/<the game>` -> the game's own library.
fn original(game: &Path) -> Option<PathBuf> {
    let root = game.parent()?.parent()?.parent()?.parent()?;
    let library = [
        "DLC",
        "Expansion2",
        "Binaries",
        "Win64",
        "GameCore_XP2_FinalRelease.dll",
    ];
    Some(
        library
            .iter()
            .fold(root.to_path_buf(), |path, part| path.join(part)),
    )
}

fn command_line(program: &Path) -> String {
    format!("\"{}\" {ARGUMENTS}", program.display())
}

#[cfg(windows)]
mod windows {
    use super::{command_line, original, program};
    use std::ffi::{c_char, c_void, OsStr, OsString};
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

    type Handle = *mut c_void;

    #[repr(C)]
    struct StartupInfo {
        size: u32,
        names: [*mut u16; 3],
        layout: [u32; 8],
        show: u16,
        reserved: u16,
        reserved_bytes: *mut u8,
        streams: [Handle; 3],
    }

    #[repr(C)]
    struct ProcessInfo {
        process: Handle,
        thread: Handle,
        process_id: u32,
        thread_id: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleFileNameW(module: Handle, name: *mut u16, size: u32) -> u32;
        fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
        fn FreeLibrary(module: Handle) -> i32;
        fn GetProcAddress(module: Handle, name: *const c_char) -> *mut c_void;
        fn CreateProcessW(
            name: *const u16,
            line: *mut u16,
            process: *const c_void,
            thread: *const c_void,
            inherit: i32,
            flags: u32,
            environment: *const c_void,
            folder: *const u16,
            startup: *const StartupInfo,
            made: *mut ProcessInfo,
        ) -> i32;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetLastError() -> u32;
    }

    const DLL_PROCESS_DETACH: u32 = 0;
    const DLL_PROCESS_ATTACH: u32 = 1;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const WAIT_TIMEOUT: u32 = 258;

    static THIS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    static ORIGINAL: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    static CREATE: AtomicUsize = AtomicUsize::new(0);
    static DESTROY: AtomicUsize = AtomicUsize::new(0);
    static SESSION: AtomicUsize = AtomicUsize::new(0);

    fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain([0]).collect()
    }

    fn path_of(module: Handle) -> PathBuf {
        let mut name = vec![0u16; 32_768];
        let length = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) };
        PathBuf::from(OsString::from_wide(&name[..length as usize]))
    }

    /// `%LOCALAPPDATA%\CIVVIS\engine-item.log`: what happened, for a player who asks why
    /// the engine did not come. A line that cannot be written is not worth a game.
    fn say(line: &str) {
        let Some(root) = std::env::var_os("LOCALAPPDATA") else {
            return;
        };
        let folder = Path::new(&root).join("CIVVIS");
        let _ = std::fs::create_dir_all(&folder);
        if let Ok(mut log) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(folder.join("engine-item.log"))
        {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            let _ = writeln!(log, "{} {line}", now.map_or(0, |at| at.as_secs()));
        }
    }

    /// The game's own library, loaded once and let go of with this one.
    fn load() {
        if !ORIGINAL.load(Ordering::Acquire).is_null() {
            return;
        }
        let Some(library) = original(&path_of(null_mut())) else {
            return;
        };
        // Its neighbours are beside the game, where the search for them always looks.
        let module = unsafe { LoadLibraryExW(wide(library.as_os_str()).as_ptr(), null_mut(), 0) };
        if module.is_null() {
            say(&format!(
                "cannot load {}: error {}",
                library.display(),
                unsafe { GetLastError() }
            ));
            return;
        }
        let find =
            |name: &'static [u8]| unsafe { GetProcAddress(module, name.as_ptr().cast()) } as usize;
        CREATE.store(find(b"DllCreateGameContext\0"), Ordering::Release);
        DESTROY.store(find(b"DllDestroyGameContext\0"), Ordering::Release);
        SESSION.store(find(b"EXP_GetTelemetrySessionHash\0"), Ordering::Release);
        ORIGINAL.store(module, Ordering::Release);
        say(&format!("handing through to {}", library.display()));
    }

    /// Start the item's program unless the one started here still runs. A second one beside
    /// a CIVVIS window the person opened gives way by itself (its game lock).
    fn start() {
        static RUNNING: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
        let before = RUNNING.load(Ordering::Acquire);
        if !before.is_null() {
            if unsafe { WaitForSingleObject(before, 0) } == WAIT_TIMEOUT {
                return;
            }
            RUNNING.store(null_mut(), Ordering::Release);
            unsafe { CloseHandle(before) };
        }
        let Some(program) = program(&path_of(THIS.load(Ordering::Acquire))) else {
            return;
        };
        let folder = program
            .parent()
            .map(|folder| wide(folder.as_os_str()))
            .unwrap_or_else(|| vec![0]);
        let mut line = wide(OsStr::new(&command_line(&program)));
        let mut startup: StartupInfo = unsafe { std::mem::zeroed() };
        startup.size = std::mem::size_of::<StartupInfo>() as u32;
        let mut made: ProcessInfo = unsafe { std::mem::zeroed() };
        // Nothing of the game's is inherited, and no console window opens over it.
        let started = unsafe {
            CreateProcessW(
                wide(program.as_os_str()).as_ptr(),
                line.as_mut_ptr(),
                null(),
                null(),
                0,
                CREATE_NO_WINDOW,
                null(),
                folder.as_ptr(),
                &startup,
                &mut made,
            )
        };
        if started == 0 {
            say(&format!(
                "cannot start {}: error {}",
                program.display(),
                unsafe { GetLastError() }
            ));
            return;
        }
        unsafe { CloseHandle(made.thread) };
        RUNNING.store(made.process, Ordering::Release);
        say(&format!(
            "started {} as process {}",
            program.display(),
            made.process_id
        ));
    }

    #[no_mangle]
    pub extern "system" fn DllCreateGameContext() -> *mut c_void {
        load();
        let create = CREATE.load(Ordering::Acquire);
        if create == 0 {
            return null_mut();
        }
        // Whatever goes wrong with the program, the game goes on.
        let _ = std::panic::catch_unwind(start);
        let create: extern "system" fn() -> *mut c_void = unsafe { std::mem::transmute(create) };
        create()
    }

    #[no_mangle]
    pub extern "system" fn DllDestroyGameContext(context: *mut c_void) {
        let destroy = DESTROY.load(Ordering::Acquire);
        if destroy != 0 {
            let destroy: extern "system" fn(*mut c_void) = unsafe { std::mem::transmute(destroy) };
            destroy(context);
        }
    }

    #[no_mangle]
    pub extern "system" fn EXP_GetTelemetrySessionHash() -> u64 {
        load();
        match SESSION.load(Ordering::Acquire) {
            0 => 0,
            session => {
                let session: extern "system" fn() -> u64 = unsafe { std::mem::transmute(session) };
                session()
            }
        }
    }

    /// The game lets go of its library between two games, which clears what that library
    /// remembers. So does this one, unless the whole program is ending (`leaving`).
    #[no_mangle]
    pub extern "system" fn DllMain(module: Handle, reason: u32, leaving: *mut c_void) -> i32 {
        match reason {
            DLL_PROCESS_ATTACH => THIS.store(module, Ordering::Release),
            DLL_PROCESS_DETACH if leaving.is_null() => {
                let original = ORIGINAL.swap(null_mut(), Ordering::AcqRel);
                if !original.is_null() {
                    unsafe { FreeLibrary(original) };
                }
            }
            _ => {}
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_found_from_the_library() {
        let library = Path::new("/mods/3859997201/Binaries/Win64/CivvisGameCore_FinalRelease.dll");
        assert_eq!(
            program(library).unwrap(),
            Path::new("/mods/3859997201/App/civvis-hotseat/civvis-hotseat.exe")
        );
        assert_eq!(program(Path::new("x.dll")), None);
    }

    #[test]
    fn the_original_is_found_from_the_game() {
        for build in ["Win64Steam", "Win64EOS"] {
            let game = Path::new("/games/Civ VI/Base/Binaries")
                .join(build)
                .join("CivilizationVI.exe");
            assert_eq!(
                original(&game).unwrap(),
                Path::new(
                    "/games/Civ VI/DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.dll"
                )
            );
        }
        assert_eq!(original(Path::new("CivilizationVI.exe")), None);
    }

    #[test]
    fn a_folder_with_spaces_stays_one_word() {
        assert_eq!(
            command_line(Path::new("/a b/c.exe")),
            "\"/a b/c.exe\" single-player --from-game"
        );
    }
}
