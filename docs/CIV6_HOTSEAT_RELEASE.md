# Civilization VI hotseat against CIVVIS: the download

The steps a player follows are on the site, at
[civvis.ai/battle-civvis-ai-in-civ-6](https://civvis.ai/battle-civvis-ai-in-civ-6/)
(`beta/battle.html`): Windows and Mac, three steps each. That page is
the canonical setup; this guide is the reference behind it. A change to what
a player does is made there.

> **Just want Single Player in Civilization VI?** You do **not** need this
> desktop download. Subscribe to
> [CIVVIS AI fix on the Steam Workshop](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> — normal Civ VI rules (no modded units or balance changes), and from version
> 13 onward, the full deterministic CIVVIS AI engine (not an LLM — cities,
> research, fair deals, and every unit move/battle under full fog of war,
> proven beating Lv 8 Deity with zero AI bonuses) runs 100% offline inside
> Civ VI with no external app, account, or API key required. Use the optional
> desktop app described below only for **Hot Seat** play or **faster native
> late-game turns** in Gathering Storm.

One thing you download and open, and a Hot Seat or Gathering Storm Single Player game of the real Sid Meier's
Civilization VI in which you play the first seat and CIVVIS plays the other
seats (computer opponents in Single Player, or additional slots in Hot Seat). No checkout, no Rust, no Python install, and no terminal: it opens
a window with one **Play** button.

| | what you download | what you open |
|---|---|---|
| macOS (Apple silicon) | `civvis-hotseat-macos-arm64.zip` | `CIVVIS.app` |
| Windows (x86-64) | `civvis-hotseat-windows-x86_64.zip` | `civvis-hotseat\CIVVIS.exe` |
| Windows (ARM / Snapdragon) | `civvis-hotseat-windows-arm64.zip` | `civvis-hotseat\CIVVIS.exe` |

Inside is the same harness the project plays with (`tools/civ6_hotseat.py`, its
decision workers `tools/civ6_brain.py` and the `civvis_orders` decider), the
control mod, and the window over them (`tools/civvis_play_app.py`), frozen by
`tools/package_hotseat.py` with PyInstaller. Nothing was rewritten for it.

| | macOS (Apple silicon) | Windows (x86-64) |
|---|---|---|
| The harness with the game | **measured** from a checkout: the project plays on it | **measured** for the first 10 to 11 turns on one laptop (2026-12-16, Windows 11 on ARM, Steam, DirectX 11); later turns unmeasured |
| The download | **measured**: the release's own zip played a game on a Mac (2026-12-01, and again on 2026-12-04 with the archive that is published now), and a copy in Applications was given App Management by its owner and, started in its own name, played 8 turns (2026-12-03). The archive published now needs no such permission: started in its own name with none, it played 8 turns (2026-12-04); section 2 | built and self-checked in CI, and self-checked (11 of 11) on a Windows on ARM laptop under emulation, without the game (2026-12-05); section 2 |
| Supported | as a pre-release: it is not signed, so macOS stops a browser download the first time (section 3) | not yet: see section 2 |

**Optional desktop app only:** Steam installs on Windows or Apple silicon macOS
only — Epic Games installs and Linux (native or Proton) are out of scope for
the desktop app. **Playing on Linux or Steam Deck?** Subscribe to
[CIVVIS AI fix on the Steam Workshop](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
instead: the built-in Single Player AI engine runs natively inside Civ VI on
Windows, macOS, and Linux / Steam Deck with no desktop app required.

The download plays `--manual-lobby`: you set the Hot Seat game up in Civ VI's
own menus and nothing of CIVVIS's touches the screen. The harness's other mode,
the one that sets the game up itself by reading the screen, needs a Swift
compiler and Screen Recording and Accessibility permissions that a downloaded
copy does not have.

## Choosing between CIVVIS AI fix and the desktop controller

1. **Recommended for Single Player (no app required):**
   [Subscribe to CIVVIS AI fix on Steam](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
   with Civ VI closed, then open **Single Player → Create Game** with
   **Computer** opponents. Leave **Choose AI** on its default
   (**CIVVIS - civvis.ai lineup**; see
   [Battle CIVVIS AI in Civ 6](https://civvis.ai/battle-civvis-ai-in-civ-6/#steam-workshop)).
   From **version 13 onward**, the Steam Workshop mod runs the full CIVVIS AI
   engine — cities, research, fair deals, and every unit move and battle under
   full fog of war — completely offline inside Civ VI. Browse the
   [8 named playbooks](https://civvis.ai/battle-civvis-ai-in-civ-6/#strategies),
   [CIVVIS bonus tiers](https://civvis.ai/battle-civvis-ai-in-civ-6/#bonus-levels),
   or [Single Player FAQ](https://civvis.ai/battle-civvis-ai-in-civ-6/#faq). (On
   version 12 or earlier, the mod sets strategy priorities and Civ VI moves
   units.)
2. **Optional desktop app (faster turns in Gathering Storm, or Hot Seat):**
   For faster native late-game planning in Gathering Storm Single Player — or
   to play **Hot Seat** against CIVVIS opponents — open the free CIVVIS desktop
   app, choose **Single Player** (or a Hot Seat preset), and press **Play**
   before starting or loading your game (see
   [Use the desktop app for faster AI turns](https://civvis.ai/battle-civvis-ai-in-civ-6/#full-engine)).
   With the Steam mod enabled, the desktop app honors **Choose AI** and
   **CIVVIS bonuses** and keeps each opponent's strategy on reload. Network games
   default to Firaxis.

With CIVVIS AI fix enabled, open **Reports → Global** (top-right toolbar in
Civ VI) after a computer opponent takes a turn and check the CIVVIS button
label:
- **`CIVVIS ready`** — built-in Single Player engine is loaded and waiting for the first AI opponent turn (reopen after turn 1).
- **`CIVVIS active`** — the built-in Single Player CIVVIS engine is issuing orders (v13+, no desktop app needed).
- **`CIVVIS partial`** — one opponent briefly fell back to Civ VI moves with CIVVIS priorities for a turn while other CIVVIS opponents keep using the built-in engine (retries automatically).
- **`CIVVIS app`** — the optional desktop app is running the CIVVIS engine natively.
- **`Connected`** — priority scripts only (Hot Seat, experimental network play, fallback, or version 12 and earlier), with Civ VI moving units.
- **`CIVVIS stopped`** — the built-in Single Player engine stopped and Civ VI safely resumed unit moves with CIVVIS priorities; reload your save to retry (or let Steam finish updating and restart Civ VI).

The desktop app can also play human Hot Seat slots or all computer opponents in
Single Player without a Workshop subscription. It includes the controller,
its mod and the launcher. [Civ VI scripts cannot start an external program](https://civvis.ai/github/blob/main/docs/CIV6_COMPUTER_CONTROL.md),
so when you use the optional desktop app it runs beside the game and exchanges
orders through the game log and a small database.

The Mac build's `Logs/Modding.log` recorded nine subscriptions on 2026-11-29.
For example, it loaded `steamapps/workshop/content/289070/871712879/MoreLenses.modinfo`
alongside 38 DLC items. This confirmed that the Mac can load Workshop content.
Each new item still needs a subscribed play test of its own.

## 1. Installing and playing

### What you need

- Sid Meier's Civilization VI from Steam with Gathering Storm (the control mod
  is measured on 1.0.12.54 with Gathering Storm; other versions are untested).
- macOS on Apple silicon, or 64-bit Windows 10/11.

### Download and first run

1. Download `civvis-hotseat-macos-arm64.zip`, `civvis-hotseat-windows-x86_64.zip`, or `civvis-hotseat-windows-arm64.zip`
   from the `hotseat` release:
   `https://civvis.ai/github/releases/download/hotseat/civvis-hotseat-macos-arm64.zip`
   (and `...-windows-x86_64.zip` or `...-windows-arm64.zip`).
2. Unzip it (macOS does when you double-click the zip). On macOS move
   `CIVVIS.app` to your Applications folder.
3. Open it. It is not signed (section 3), so the system stops a copy that a
   browser downloaded the first time:
   - **macOS** (measured 2026-12-01 on macOS 27.2, on the release's own
     application with the mark a browser download carries put on by hand) says
     "CIVVIS" Not Opened, "Apple could not verify "CIVVIS" is free of malware
     that may harm your Mac or compromise your privacy", with the buttons Move
     to Trash and Done. Press Done, open System Settings, Privacy & Security,
     scroll to the line about CIVVIS and choose **Open Anyway** (that button
     was not pressed in the check). Once is enough: the whole application is
     judged together.
   - **Windows** SmartScreen says "Windows protected your PC": choose
     *More info* then *Run anyway*. Expected, not measured.
     **Microsoft Defender** finds nothing in the app. Measured on 2026-12-26 on
     GitHub's Windows runners, x86-64 and ARM, on the published `3c08742a9`
     with that day's signatures and the cloud check on: the zip and the
     unpacked folder are clean, and with live protection on a fresh copy
     passes 12 of 12 and keeps every file. Each build is scanned the same way
     (the zip and the folder) before it can be published. If one is refused:
     build again from the next commit; if that is refused too, report the file
     to Microsoft as wrongly detected (the owner's to send) and leave the
     published version up. Other antivirus programs are not tested.

   **Single-command install & launch (recommended, no browser security stop).**
   A copy fetched from a terminal carries no browser quarantine/Mark-of-the-Web
   flag and opens at once:

   - **macOS (Terminal)** — replaces any prior `/Applications/CIVVIS.app`
     cleanly with `ditto -xk` (preserving bundle symlinks and signatures) and
     opens the new copy:

     ```sh
     curl -fSL https://civvis.ai/github/releases/download/hotseat/civvis-hotseat-macos-arm64.zip -o /tmp/civvis.zip && rm -rf /Applications/CIVVIS.app && ditto -xk /tmp/civvis.zip /Applications && rm -f /tmp/civvis.zip && open -n /Applications/CIVVIS.app
     ```

   - **Windows (PowerShell)** — installs cleanly into `%LOCALAPPDATA%\CIVVIS`
     and opens `CIVVIS.exe`. It closes a CIVVIS that is open first: Windows does
     not let a running program be replaced, and without that step the line left a
     mix of old and new files that did not start (seen 2026-12-16):

     ```powershell
     & { $ErrorActionPreference="Stop"; $ProgressPreference="SilentlyContinue"; $d="$env:LOCALAPPDATA\CIVVIS"; $z="$env:TEMP\civvis.zip"; $a="x86_64"; if ((Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment").PROCESSOR_ARCHITECTURE -eq "ARM64") { $a="arm64" }; Invoke-WebRequest "https://civvis.ai/github/releases/download/hotseat/civvis-hotseat-windows-$a.zip" -OutFile $z -UseBasicParsing; Get-Process CIVVIS,civvis-hotseat -EA 0 | Stop-Process -Force; Start-Sleep 1; Remove-Item "$d\civvis-hotseat" -Recurse -Force -EA 0; Expand-Archive $z $d -Force; Remove-Item $z; Start-Process "$d\civvis-hotseat\CIVVIS.exe" }
     ```
4. The window says whether it found Civilization VI. Pick your leader/civ,
   difficulty, speed, map, map size, and mods, then press **Play**.

### Playing a game

1. **Play.** If Civilization VI is open the window asks you to quit it and
   carries on by itself when you have (the game looks for mods only when it
   starts). Then it adds the CIVVIS mod to the game.
   **macOS asks you nothing here** (#6531; in the download since its third
   rebuild of 2026-12-04, from `82a54add`). The mod goes in your own Civilization VI `Mods`
   folder, beside your saves (`~/Library/Application Support/Sid Meier's
   Civilization VI/Sid Meier's Civilization VI/Mods`), and the game's own
   files are not touched. Seen in every game started the way a person starts
   the application since, with no permission given to it (nine by the fifth
   rebuild, three of them with a published download): no question, the mod
   in within a second (section 2).
   That holds for a first game on a Mac where Civilization VI has never
   been started, too (#6584; in the download since its fifth rebuild of
   2026-12-04, from `c3d3a1e5`): a mod put in that folder before the game's first start is
   loaded by that start (measured in an empty scratch home, section 2). A
   download from before that rebuild asks for permission on such a Mac.
   **The window says "macOS needs your permission" in two cases only**: an
   older download, or a copy of the mod left inside the game's application
   by an older download, which has to be removed first. In those the mod
   goes in, or comes out of, the game's application bundle, and macOS lets one application change
   another only when its owner has said so. Press Open System Settings in the
   window, go to Privacy & Security -> App Management and switch CIVVIS on.
   macOS then says ""CIVVIS" will not be able to update or delete other
   applications until it is quit": choose **Quit & Reopen**, and press
   **Play** in the window that comes back. (Measured 2026-12-03 by the owner
   on macOS 27.2: two seconds after that Play the mod was in and the window
   was starting the game.) The switch belongs to that copy of the
   application: an unsigned build is known to macOS by its exact contents, so
   another download may need it switched on again (not measured).
2. The window starts Civilization VI. On macOS, with Steam running, it starts
   the game directly; otherwise Steam is asked to, and if the game's launcher
   window appears you press PLAY in it. Starting the game yourself from Steam
   works as well: the window waits for it either way.
   **The first time Civilization VI runs on a computer, press Continue on
   its start screen.** The game stops there (a copyright notice with a
   Continue button) at its first start ever and at the first start after an
   update of the game, and nothing of CIVVIS's runs before the main menu
   behind it. Click Continue; the Return key does not do it. The window says
   "Press Continue in Civilization VI" meanwhile and carries on from the
   main menu by itself (#6584, the same rebuild; seen in a scratch home: one
   click, and the quick game started two seconds later). A download from
   before that rebuild says "Set up your game" with the four menu steps over
   that screen instead (seen: five minutes there with nobody pressing):
   press Continue all the same. Whether the game then still starts by
   itself, or the four steps are yours to do, has not been tried.
   **macOS: the game comes to the front when the CIVVIS window was in
   front.** macOS does not bring a program forward because another started
   it, so the window hands its place on the screen to the game it started
   (#6288; in the download since the first rebuild of 2026-12-04). With the
   application opened the way a person opens it, so that its window was the
   program in front, the game was in front within four seconds in nine runs
   of nine (2026-12-04, to the fifth rebuild; section 2; Play was asked for at the start, nobody
   clicked). With another program in front at that moment, as in every run
   started from a terminal, macOS honoured it in six runs of sixteen, with
   no pattern found. For that case the window says so above its own title
   (#6367): "Civilization VI is running behind your other windows. Click it
   in the Dock.", from six seconds after the game appears until it is in
   front.
3. **A quick game** (#6367; in the download since the rebuild of
   2026-12-04). The window's first choice, "Quick game: it starts by itself",
   is the default, and with it there is nothing more to press: Civilization
   VI opens its Hot Seat setup page, applies the selected preset (originally
   the 6P Small Continents Online ladder table below, or **Crowded 7/4P
   Pangaea** in the current menu), confirms it, seats CIVVIS in the opponent
   rows under yours, and starts. Under the original 6P Continents preset the
   game you get is said under the choice before you press Play: 6 players on
   a Small Continents map at Online speed, Deity difficulty, no game modes,
   with a random leader for you (Gathering Storm rules), and CIVVIS seats
   playing fairly with no AI cheats or difficulty bonuses (only Civ VI's own AI
   rows receive Civ VI's difficulty bonuses; explicit `--agent-cheat-level`
   remains available for handicap experiments): the map and speed of the
   single-player ladder (6P Continents, Online; `civ6_hotseat.QUICK_TABLE`
   says where each value comes from). Historically (2026-12-08 through
   2026-12-14) quick games auto-attached `QUICK_AI_BONUSES` (`"row"`, giving
   CIVVIS seats Deity `+4` combat strength, yield multipliers, and extra
   starting units); removed so playtesting against CIVVIS has zero AI cheats. The civs are placed as in a
   single-player game too: Standard start positions, where Hot Seat's own
   default is Balanced (the ladder never changes it; besides the map, the
   speed and the difficulty it is the only setup default Hot Seat has of its
   own). Until 2026-12-08 it was Civ VI's own
   Hot Seat defaults instead: Small Pangaea, Balanced starts, every row
   Prince, the CIVVIS seats with no bonus, and whatever game modes were last
   set on the install. The started game's own record (`hotseat_lobby`) is
   read back against the table, start position included.
   The game's log says what was set (`CIVVIS_FRONT_LOBBY table ...` and
   `difficulty ...` in Automation.log, the harness's own log what became of
   each seat's bonuses). Seen in the real game on 2026-12-08
   (`hotseat-20261208T111728Z`, a stand-in at seat 0, 8 turns, from a
   checkout of `1749c962`): the setup page set Continents and Standard starts
   (Small and Online were already set, no game mode was on), every row at
   Deity, and the game's own record read Continents, Small, start 2, Online,
   six rows at Deity. The CIVVIS rows' AI bonuses did NOT take in that game:
   the bonus script stopped at load (docs/CIV6_HOTSEAT_HANDICAP.md, "The
   first live game"). Fixed by #6841 and seen the same day
   (`hotseat-20261208T132457Z`, from `fc1a208c`): every CIVVIS row "AI
   bonuses on (9 effects), Deity", its 4 extra Warriors placed, the table read
   back as before. City-states and barbarians have no difficulty of their own
   to match: every rule that reads a player's difficulty is on the major-civ
   trait (Leaders.xml), and the only other is the AI's extra starting units
   (Eras.xml), which the CIVVIS rows get. The window says
   "Starting your game" meanwhile.
   Seen twenty-two times in the real game by the fifth rebuild, starting 41
   to 52 seconds after Play (section 2); on a first start ever it starts
   once Continue has been pressed (step 2). **To take the setup back, press a key** in Civilization VI
   while its setup page is up: the game then presses nothing more and the
   window shows what is left as steps under "Set up your game" (seen live
   2026-12-04 with Return; a key in the staging room is tested only). A mouse
   click does not do it: the game's own panels take every click before
   CIVVIS can hear it (one live try: two clicks, and the game started all the
   same). Simpler is to choose the other line before Play.

   **Crowded 7/4P Pangaea**: choose **Crowded 7/4P Pangaea** under **THE GAME**
   to launch a 7-player Hot Seat game on a Tiny (4-player) Pangaea map at
   Online speed (leader and speed customizable in the menu). The default lineup
   is you (Prince), the top 3 CIVVIS agents by published Elo (fair, with no AI
   cheats), 2 Firaxis Deity AIs, and 1 no-cheat Prince AI; click any opponent
   row in the lineup picker to customize seats or click **Reset defaults** to
   restore the default mix. Under the hood the window passes `--quick-map
   Pangaea.lua --quick-map-size MAPSIZE_TINY --quick-players 7
   --quick-difficulty DIFFICULTY_PRINCE --quick-seat-difficulties ...` and the
   front lobby raises `MapConfiguration.SetMaxMajorPlayers(7)` and the
   participating player count before launching.

   **Your own map and leader**: the window's other choice, "I choose the map
   and my leader in Civ VI", and the only way in a download older than
   2026-12-04. Civilization VI opens its Hot Seat setup page by itself
   (#6226; seen 23 to 45 seconds after the game started, the window saying
   "Opening the Hot Seat setup page" meanwhile). The window then shows two
   steps:
   - Choose the map, speed and anything else you like, then **Confirm Settings**.
   - In the staging room the **first row is you**, and the rows the game had
     filled with its own AI (up to five) are already Human and named CIVVIS 1
     to 5, or after the agents you chose ("CIVVIS LeapOfFaith", numbered when
     two rows share one). To have Civ VI's own AI in a row, switch that row
     back to AI; a row can be closed as well. **Start Game.** A row keeps its
     name in the game (#6384); in a download older than 2026-12-04 every
     CIVVIS seat renames itself "CIVVIS jack 1" and up on its first turn.

   If the game has not opened the page after about 75 seconds (a main menu
   script CIVVIS does not recognise, or a start more than 20 minutes after
   Play), the window shows the four steps of doing it by hand, which work as
   they always did: main menu -> **Multiplayer -> Hot Seat**; the settings and
   **Confirm Settings**; a player set to **Human** for each seat CIVVIS should
   play (up to five), AI rows being Civ VI's own AI; **Start Game**. A download
   older than 2026-12-03's rebuild shows only those four.

   **Resuming a saved Hot Seat game**: choose **Resume a saved Hot Seat game**
   in the window before pressing Play. The window lists your recent Hot Seat
   saves (including autosaves), opens Civ VI straight to its Hot Seat setup
   page, and guides you to click **Load Game**, select your save, and press
   **Start Game** (saved Human/AI seat assignments are preserved automatically).
   You can also reload a save or start a second Hot Seat game while Civ VI is
   already open: the harness resets its per-game orders and workers smoothly in
   place without stopping.
4. The window reads the game you made back from the game itself and from then
   on says whose turn it is: "Your turn", or "CIVVIS is playing" with the turn,
   seat number, and opponent leader. When a game finishes with a victory or
   defeat, the window shows the result while keeping Civ VI open for **One More
   Turn**. Frozen downloads also check silently on startup whether a newer
   `hotseat` release is available and show a clickable **Update available**
   badge in the header when one is published.

The choices under the Play button, kept for next time (each is a harness
option, named in brackets):

- **The game** (#6367, #7598): a quick game (`--quick-game`), the default, or
  your own map and leader in Civ VI; step 3 above. Under **Quick game**, Civ
  VI's five top Create Game selections sit right on the initial screen so you
  can customize a quick game before pressing Play:
  - **Leader / Civ** (`--quick-leader`, searchable across all Gathering Storm
    leaders, or Random Leader)
  - **Difficulty** (`--quick-difficulty`, Settler through Deity; AI difficulty
    bonuses match Civ VI's King–Deity tiers)
  - **Game speed** (`--quick-speed`, Online through Marathon)
  - **Map** (`--quick-map`, 15 Gathering Storm map scripts)
  - **Map size** (`--quick-map-size`, Duel 2P through Huge 12P)
- **Mods** (#7601):
  - **Standard UI mods (7)** (`--standard-mods`, on by default): ensures the
    seven community-standard Quality-of-Life UI mods are active (Quick Deals,
    Detailed Map Tacks, Extended Policy Cards, Better Report Screen, Better
    Trade Screen, Better Builder Charges Tracking, and Sukritact's Simple UI
    Adjustments). None of them change game rules.
  - **Better Balanced Starts (BBS)** (`--bbs`, optional toggle, off by
    default): fairer starting locations and balanced maps across all 15 map
    scripts.
  - Third-party mod files are never bundled in CIVVIS. Instead, CIVVIS detects
    any copy you already have in Steam Workshop (never duplicating mods already
    enabled in `Mods.sqlite`), fetches missing ones on demand through your
    running Steam client without subscribing your account (cached under
    `~/civvis-civ6-player-mods/`), installs temporary `CivvisMod_*` copies
    beside `CivvisControl`, and removes them when CIVVIS stops or uninstalls.
    If Steam is offline or closed, CIVVIS logs a note and still launches cleanly.
- **CIVVIS plays as** (the last two since #6273): the all-rounder in every
  seat; a mix of specialists (`--agents jack,holy,tourist,moonshot,siege`, in
  row order); the highest rated agent in every seat (`--agents strongest`, by
  the ELO Rankings page's ratings; on 2026-12-04 that was LeapOfFaith); or
  **Choose each seat**, which opens a line for each of the five rows, a click
  stepping a row through the agents, highest rated first, and then to Civ
  VI's own AI. Each of the last three played a real game on 2026-12-04
  (section 2), and all four are in the download since that day's rebuild; an
  older download has the first two.
- **While CIVVIS takes its turns**: keep your own map on screen (the
  default), or hide the screen (`--no-see-through`).
- **What you hear meanwhile**: music only, silence, or every sound
  (`--cover-sound`).
- **Shorter waits**, on unless you switch it off (`--fast-turns
  --fast-animations`).

Since #6367 the last three sit under one line, **More options**,
which shows what is chosen ("Keep my own map on screen · Music only · Shorter waits")
and opens them; on a display too short for every choice the list scrolls.

**Fast repeat launches, smooth turns & Turn 1 safety.** In the downloaded
bundle, CIVVIS hard-links its bundled `civvis_orders` decider into each run
folder instead of copying 34 MB each time, caches verified genome probes across
launches of the same build, wakes its status loop immediately when you press
Play (#7603), prewarms the Turn 1 decider before Turn 1 finishes, dismisses
covered CIVVIS popups immediately without 0.5–8 s waits, and chains its
see-through map overlays cleanly over the 7 Standard UI mods so city banners,
unit flags, and map tacks coexist without conflicts. On Turn 1, dismissing the
Gathering Storm intro popup deselects units first so a stray click never issues
an unintended Settler move (#7598).

**Stop CIVVIS** in the window, or closing the window, stops CIVVIS and never
the game: Civ VI and your game stay up, and within seconds every seat is a
person's again (the mod acts only while it hears the harness). Along the bottom
of the window: **Remove CIVVIS from Civ VI** (with the game closed), **Game
records** (the folder below), **Details** (bundle build version and what the
harness is saying), **Help** (this document), **Report a problem** and **Open
CIVVIS.ai** (the site, in your default browser). **Report a problem** copies the
build, the kind of computer, what the window says and the end of the log, with
the names in its folders taken out, and opens the site's report form to paste
them into. It sends nothing by itself.

### From a terminal instead

The window is the program's bare start. With an argument the same program is
the terminal tool it always was; on macOS it is inside the application:

```
/Applications/CIVVIS.app/Contents/MacOS/civvis-hotseat doctor      # macOS
civvis-hotseat\civvis-hotseat.exe doctor                           # Windows (Command Prompt)
```

- `doctor` prints where it found the game, your user folder (`AppOptions.txt`,
  `Logs`, `Mods`), the places a mod can be, whether the game is running, and
  what the download contains. On Windows it says how little of the game has
  been played there.
- `selfcheck` proves the download works on this computer without touching the
  game, all in a scratch folder: it installs the mod the way `--manual-lobby`
  does, feeds a recorded opening board through a scratch `Automation.log`, has
  a real decision worker answer it and stops it, checks that the bundled
  decider takes every gene on the live ladder's list the download ships
  (`deploy/live-force-on.txt` and the hotseat-only genes on top,
  `deploy/hotseat-force-on.txt`, with its mod arms `deploy/live-mod-arms.txt`:
  what the CIVVIS seats play), starts `--manual-lobby` itself and stops it with
  `--stop`, and last drives what the window's Play and Stop buttons do against
  a real harness, with a stand-in where the game would be started (about
  twenty seconds in all).
- `--manual-lobby --front-lobby` is what Play runs: it installs the mod,
  prints the steps, and plays until Ctrl-C or `civvis-hotseat --stop` from
  another terminal. Without `--front-lobby` the game does not open its Hot
  Seat page by itself and the steps are the four by hand. `--status` says what is running, `uninstall` removes the mod, and
  `--help` lists every option.
- `mods [status|fetch]` shows which of the 7 standard UI mods and Better
  Balanced Starts (BBS) are available locally, or pre-fetches missing ones
  through your running Steam client (`mods fetch --standard`, `mods fetch --bbs`,
  `mods fetch --all`).
- `app` opens the window; `app --smoke` draws every one of its screens once and
  closes.

### What to expect in the game

Options named below are the terminal's; the window's choices cover the ones a
player wants.

- **Your turn plays like single player.** When you end it, CIVVIS's seats
  take their turns and you never see their screens: your own map stays in
  view (next point) until your next turn begins. Then your hand-over "Start
  Turn" is pressed for you and you are back in control where you left off,
  with no hand-over dialog. `--no-see-through` (the window's "Hide the
  screen") puts a dark cover over the wait instead ("CIVVIS is taking its
  turn", with the seat and turn and nothing about that empire); `--no-cover`
  shows CIVVIS's turns as they play; `--keep-handover` leaves the hand-over
  screen for you to press.
- **Your own map stays on screen** (the see-through wait: the default since
  2026-12-03, #6466, and in the download since its second rebuild of
  2026-12-04, from `b42efb2c`; an older download shows the dark cover unless you choose "Keep
  my own map on screen"). You go on looking at your own map, with your own
  fog, while CIVVIS and any Civ VI AI seats play: the wheel zooms it, a left
  drag or the arrow keys move it (and the screen edges, where you have edge
  panning on), and nothing can be clicked. A bar along the top says whose
  turn it is and about how long is left. Your own city banners, unit flags,
  resource icons, map pins and minimap stay on screen, drawn for your own
  civilization (since 2026-12-08; before that they were hidden for the whole
  wait and you saw only the land, the cities and the units). The game's other
  panels are hidden until your turn begins (they would be the CIVVIS
  seat's). What you see is your own civilization's view: nothing another
  seat has explored, and no move of theirs outside what you can see. (A unit the game starts to draw where you see nothing,
  such as one a CIVVIS city has just built or a barbarian attacking it
  while the round turns over, is taken off your screen again within a
  moment; before 2026-12-05 it stood there until a later turn.) As your turn ends the view
  settles on the tile under its centre (at most half a tile), and after you
  have moved it yourself it settles again when the next seat starts. CIVVIS's
  announcements are kept off the screen; a leader screen a CIVVIS seat raises
  (or its artifact choice, or its caught spy's escape) turns the cover dark
  while it is up (before 2026-12-05 the leader it met showed instead, for as
  long as CIVVIS kept that screen open). The game's "auto unit cycle" option is
  switched off for the wait and back to your own setting before your turn.
  It is the cover below drawn see-through, so what is said there about Esc,
  the sound and the bar holds for it too.
  ⚠ Its parts were seen in gated live games on macOS (2026-11-28: the fog, the
  bar, the hidden panels, a script's wheel, drag and keys, and the camera
  holding still between them, also with `--fast-animations`), and as the
  window's default it ran through 8 turns of a quick game twelve times on
  2026-12-04, four times with a published download, by its records only:
  the game was behind another program in three of them, and in the nine
  where it was in front no picture was taken during the wait, so nobody has
  looked at it from the download (section 2). Nobody has had their own hands
  on it yet. Not seen on Windows.
- **Esc on the cover** opens the game menu (save, load, quit).
- **The cover is quiet.** While it is up, CIVVIS's unit and combat sounds,
  notification chimes and voice lines are silenced, and the soundtrack plays
  on. Your own volumes are back the moment your turn begins, and whenever the
  game menu is open. `--cover-sound silent` silences the music too;
  `--cover-sound all` leaves every sound on. It is done by turning Civ VI's
  own volume sliders down for the session, never saved: if the game closes
  while the cover is up, your saved volumes are untouched. Music that belongs
  to a CIVVIS turn (a leader's theme, an era fanfare) is on the music bus and
  still plays with `music`.
- **A bar says about how long.** Under the seat's name: which CIVVIS seat is
  playing and about how long is left ("3 of 5, about 6 s"), counted from each
  seat's own recent turns, so a seat that finishes early takes its time off
  at once and one that runs long holds the count until the next seat starts.
  Until one seat's turn has been seen (the first seat of a session, or a wait
  you load into) it shows a moving bar and no number. `--no-cover-timer` hides it.
- **A CIVVIS turn that stalls is not hidden for good.** The cover stands aside
  for the rest of that turn after 90 s of a quiet CIVVIS seat (180 s with no
  seat active), and the harness window says what you can do: close a screen
  that is waiting for a click, or press NEXT TURN. Nothing of CIVVIS's clicks
  for you in this mode.
- The window says whose turn it is; a terminal run prints a line when it is
  your turn and one per CIVVIS turn.
- **Hot Seat only.** With no harness running, the installed mod does nothing
  at all, in a Hot Seat game or any other.
- Diplomacy with a CIVVIS seat works the way Hot Seat diplomacy does: a proposal
  waits for the other seat's turn.

Stopping: **Stop CIVVIS** in the window or closing it; in a terminal run,
Ctrl-C, or `civvis-hotseat --stop` from another terminal. Civ VI and your game
stay up, and within seconds every seat is a person's again (the mod acts only
while it hears the harness). Every line of a game is kept in
`~/civvis-civ6-runs/hotseat/<tag>/` (`hotseat.log`, `turns.jsonl`, one folder
per CIVVIS seat, and `player-app.out`, what the harness printed for the
window); the window's choices are in `player-app.json` beside the runs.

### What the mod changes while it is installed

Tell anyone who plays with it:

- **Your own mod setup: kept on macOS, rebuilt from defaults elsewhere.**
  With the mod in your `Mods` folder (macOS, #6531) the game's mod index,
  `Mods.sqlite`, is left alone, so which of your own mods are switched on
  survives a CIVVIS game (seen live 2026-12-04: the same file before, during
  and after a game). On Windows, and in the two permission cases of step 1, installing and uninstalling both delete
  `Mods.sqlite`, or the game would not notice the mod (it indexes mod folders
  by time). Civ VI rebuilds it at its next start, and it holds your mod
  groups (`ModGroups`, `ModGroupItems`): those come back as the defaults.
- **Your own interface mods may be pushed aside.** The mod replaces about 30 of
  the game's screens (popups, the hand-over, the top panel) with the shipped
  script plus its own hooks. Civ VI loads one replacement per screen, so a UI
  mod of yours for one of those screens does not load while this one is
  installed.
- **macOS: nothing is written inside the game** (#6531; in the download
  since its third rebuild of 2026-12-04). Of the three folders named `Mods`
  under the game's user tree the game scans one, the one beside your saves
  (measured 2026-12-04, `docs/CIV6_COMPUTER_CONTROL.md`), and a game you
  play has its mod there: no App Management question, and the game's code
  signature stays valid (`codesign -v Civ6.app` valid before, during and
  after three games, with no CIVVIS folder inside the application at any
  look). The mod is removed from there when CIVVIS stops.
  **The old place, in the two permission cases of step 1**: inside the
  game's application bundle (`Civ6.app/Contents/Assets/DLC/CivvisControl`).
  There macOS asks for App Management, and installing breaks the bundle's
  code signature until the mod is removed. On a Mac where macOS then calls
  Civilization VI "damaged", press Cancel and choose Open Anyway under System
  Settings -> Privacy & Security; Steam's "Verify integrity of game files"
  also clears it, and removes the mod.
- Five CIVVIS seat contexts load in every game, single player included. They
  stay dormant outside Hot Seat, but they are parsed.

### Uninstalling

1. Quit Civilization VI. (The harness removes the mod by itself when it ends
   with Civ VI closed, and so does closing the window; with Civ VI running the
   mod stays installed, inert, and the window says so.)
2. **Remove CIVVIS from Civ VI** at the bottom of the window (or `civvis-hotseat
   uninstall`) removes the control mod from the game. On macOS that restores
   the game bundle's code signature. Like installing, it deletes `Mods.sqlite`.
3. Delete `CIVVIS.app` (the `civvis-hotseat` folder on Windows), and if you
   like the game records in `~/civvis-civ6-runs/hotseat`.

### Building the bundle yourself

From a checkout with Python 3.12 and a Rust toolchain:

```
python3 tools/package_hotseat.py --build-orders --archive
```

This builds `civvis_orders`, installs the pinned PyInstaller into a private
virtual environment under `target/hotseat-bundle/`, and writes
`target/hotseat-bundle/dist/CIVVIS.app` (macOS) or
`target/hotseat-bundle/dist/civvis-hotseat/` (Windows: `CIVVIS.exe`, the
window, and `civvis-hotseat.exe`, the console program it starts the harness
with) and `target/hotseat-bundle/civvis-hotseat-<os>-<arch>.zip`.
`--orders-bin PATH` ships an existing `civvis_orders` instead of building one.
The Python needs Tk (python.org's and GitHub's do; Homebrew's needs
`python-tk`): the window is the standard library's `tkinter`. From a checkout
the window is `python3 tools/civvis_hotseat_app.py app`.

## 2. What is verified where

Everything the project knows about how Civilization VI treats the control mod
was measured on macOS (`docs/CIV6_COMPUTER_CONTROL.md`). The live rows below
are the runs of 2026-11-27 on a MacBook Air (M4), Prince, Online speed,
Pangaea, from a checkout: the person at seat 0 was a test stand-in
(`--auto-human`) and a script set the lobby up by hand. Evidence (screenshots,
logs, verdicts) is in `~/civvis-civ6-runs/hotseat/<run>/evidence/` on that
Mac, and the runs are written up in #5943 and #5944. Both manual runs stopped
at turn 5 when the stand-in's own Scout (seat 0's unit, not CIVVIS's) could
not be given a move the game accepted. On Windows the only evidence is the
`windows-x86_64` job of
[`.github/workflows/hotseat-bundle.yml`](../.github/workflows/hotseat-bundle.yml),
on a runner with no game.

| | macOS | Windows |
|---|---|---|
| the download builds (PyInstaller 6.22.3, Python 3.12): `CIVVIS.app` on macOS, `CIVVIS.exe` beside `civvis-hotseat.exe` on Windows | measured, locally and in CI; unpacked from its zip, `codesign -v` reports the application valid (ad hoc) | measured, in CI |
| the window: every one of its screens drawn in a real window by the frozen program (`app --smoke`) | measured, in CI (`hotseat-bundle` run 46586635653: 21 screens, Tk 8.6.16, a picture of each kept as the run's `civvis-window-screens-macos-arm64` artifact) | measured, in CI (the same run: 21 screens, Tk 8.6.15, from the windowed `CIVVIS.exe`; no pictures are taken there) |
| what the window's Play and Stop buttons do, against a real frozen harness with no game (`selfcheck`'s last step: ready -> installing -> launching -> stopping -> stopped, the game asked for once, the mod gone after Stop) | measured, from the unpacked archive on a Mac (2026-11-30, beside somebody's running game) and in CI | measured, in CI |
| a person at the window: its buttons pressed by hand | the owner pressed Open System Settings and, after macOS reopened the window, Play (2026-12-03); a whole game by hand is **unmeasured** | **unmeasured** |
| the window starting Civilization VI | measured, the direct start with Steam running: 2026-12-01 (the release's zip, the game up 2 s after the install) and twice on 2026-12-03 from Applications; asking Steam is **unmeasured** | **unmeasured** |
| macOS asking for App Management in CIVVIS's own name (opened the way Finder opens it, not started from a terminal) | measured 2026-12-03 on macOS 27.2: macOS refuses without asking, the window says "macOS needs your permission", CIVVIS is listed under App Management, switching it on brings "will not be able to update or delete other applications until it is quit" with Quit & Reopen, and Play in the reopened window installs in 2 s; a second start asked nothing. Whether a newer build keeps the switch is **unmeasured**. Since #6531 a game a person plays does not need the switch: three games started in the application's own name by a copy with no grant, no permission screen (2026-12-04, section 2) | not applicable |
| `--help`, `--status`, `--stop`, `doctor` from the unpacked archive | measured | measured, in CI |
| `selfcheck`: screen-free from the first import; the `--manual-lobby` install (five seat agents, the cover, `RequireHarness` in every prelude, no `FrontEndActions`) from the bundle into a scratch install tree; the `Automation.log` relay; a frozen worker answers a recorded board into SQLite with a `ready` row; the bundled decider takes every gene of the bundled live list and every mod arm is known (since 2026-11-28; tests only until the first CI run of it); the worker is recognised and stopped; a stale game lock is taken over; a child of the program inherits screen-free mode; the frozen `--manual-lobby` harness installs, `--status` sees it, `--stop` ends it and its beat and mod go | measured | measured, in CI |
| Steam install and user folder resolution | measured | measured 2026-12-16 from a checkout: the install is found through Steam, options and logs in `%LOCALAPPDATA%\Firaxis Games\Sid Meier's Civilization VI`, saves and mods in `Documents\My Games` (which OneDrive may hold) |
| reading the process table and a process's command line | measured (`ps`) | measured, in CI: the Toolhelp table names the program, and PowerShell's command line lets `--status` recognise it |
| the game discovers the mod | measured: the install's `DLC` tree, and one user `Mods` folder, the one beside the saves (2026-12-04; the two other folders named `Mods` are not scanned) | measured 2026-12-16 (`hotseat-20261216T232441Z`, from a checkout): the install's `DLC` tree |
| `Automation.Log` writes, and where | measured: `<user dir>/Logs/Automation.log`, newline-terminated | measured 2026-12-16: `%LOCALAPPDATA%\Firaxis Games\Sid Meier's Civilization VI\Logs\Automation.log`, not the folder in Documents |
| `DB.Query("ATTACH DATABASE ...")` reaches CIVVIS's SQLite file | measured | measured 2026-12-16: five CIVVIS seats played 10 turns on their workers' orders (`hotseat-20261216T232441Z`), and 11 in the next game (`hotseat-20261216T234005Z`) |
| paths in the mod's SQL | measured for macOS paths | **unmeasured** (see below) |
| Hot Seat menus, hand-over screen | measured | **unmeasured** |
| the cover over CIVVIS's turns, the person's own map uncovered with no hand-over dialog | **seen live** (`cover-live-7`: six game turns, 12 Start Turn presses with no crash, 0 of 16 screenshots wrong) | **unmeasured** |
| a hand-set lobby with a screen-free harness | **seen live** (`manual-live-1`: CIVVIS played turns 1-4 on its worker's orders; the harness logged 0 screen modules loaded for real, and neither it nor its worker had Pillow loaded) | **unmeasured** |
| the two together | **seen live** for 4 turns (`manual-cover-1`) | **unmeasured** |
| the mod silent once the harness stops | **seen live** (both manual runs: the game's CIVVIS lines did not grow in the 60 s after the stop) | **unmeasured** |
| Esc on the cover; the cover lifting from up when the harness stops or dies; the stall stand-aside timers | tests only (`hotseat_cover_test.lua`, `harness_gate_test.lua`) | tests only |
| the wait bar and its time left | the bar **seen live** (`smoke-6p-20261128T0244Zb`, `hotseat-20261128T031456Z`); the per-seat countdown tests and replay only (`hotseat_cover_wait_test.lua` replays that live game) | **unmeasured** |
| the cover quiet while CIVVIS plays and the volumes back on the person's turn | the records fire live; silence itself is not measurable from the log (`Options.GetAudioOption` reads the saved volume) and no person has confirmed it yet | tests only |
| a CIVVIS turn's status lines and emergency screen not left on screen for the person's turn | tests only (`hotseat_cover_test.lua` 10) | tests only |
| a CIVVIS seat's Historic Moments and boost popups closed under the cover, not kept for the person's turn | tests only (`hotseat_cover_queue_test.lua` 2b); the fault itself was seen live (`hotseat-20261128T031456Z`) | tests only |
| a seat's defeat shown on a CIVVIS turn: the end screen over the cover, that turn still covered after Next Player | tests only (`hotseat_cover_test.lua` 8b) | tests only |
| the game's process names | measured (`Civ6_Exe_Child`) | `CivilizationVI.exe` measured 2026-12-16 (DirectX 11); `CivilizationVI_DX12.exe` from the Steam depot |
| a whole game played by the **frozen bundle** (not a checkout) | measured for 8 turns with the release's own zip, started from a shell (`app-live-20261201T1606Z`: 25 CIVVIS orders, all `source civvis`; `codesign -v Civ6.app` valid after the mod was removed). Turns played by a copy started in its own name: measured 2026-12-03 (`own-name-20261203T0652Z`): the copy in Applications, started with `open`, its App Management switch already on, asked nothing and played 8 turns (16 CIVVIS orders, `source civvis`); the game quit, the mod removed, `codesign -v Civ6.app` valid. The player's side was a stand-in, not a person | measured for 11 turns with CI's x86-64 bundle of #8135 (`hotseat-20261217T003357Z`, 2026-12-16, under emulation, a stand-in on the player's seat); the published archive with these fixes: **unmeasured** |
| a browser-downloaded copy past Gatekeeper / SmartScreen | the stop itself measured (2026-12-01, the browser's mark set by hand: "CIVVIS" Not Opened, Move to Trash / Done); Open Anyway and a real browser download **unmeasured**. A copy fetched with `curl` opens with no stop (measured) | **unmeasured** |

### Found on the way, fixed for Windows in this bundle

These were defects on the harness's non-screen path, found by reading it for
Windows; each is fixed behind a platform check, so macOS runs exactly as before.

Found by playing on a 4 GB Windows 11 ARM64 laptop on 2026-12-16 (from a
checkout; the last three are not behind a platform check):

- **The harness read the logs in the wrong folder.** The game reached turn 1
  with the mod loaded and not one event was recorded (the table above has the
  right folder).
- **Steam answered no mod folder.** The interface version asked for is now read
  from the game's own program.
- **The ARM64 download could not fetch a mod.** Steam's library is x86-64 only, and
  an ARM64 program cannot load it. Windows' own PowerShell, started as an x86-64
  program, now asks Steam instead (`tools/civ6_control/steam_workshop_x64.py`).
  Measured with mods already on the disk; a first download that way is
  **unmeasured**.
- **Founding a city ran the game out of memory.** Sukritact's
  `CityBannerManager_Suk_UI.lua` was exported under its own name and included by
  name as well. The shipped `CityBannerManager.lua` ends with
  `include("CityBannerManager_", true)`, so it loaded twice and
  `CityBanner:Initialize` called itself without end: four games of four passed
  11 GB and were ended. Exported as `CivvisSuk_CityBannerManager.lua` it loads
  once, and three games of three stayed up for their 10 or 11 turns.
- **A slow start was reported as "CIVVIS mod NOT loaded".** The component was
  logged 34.6 s into its block and the limit was 30 s; the clock now restarts
  while the log grows.
- **A ranged shot could hold its seat about 9 s.** The combat came back naming
  neither side, so the wait ran its whole grace. On the seat's own turn such a
  combat now ends the oldest shot waiting.

- **`os.kill(pid, 0)` is not a probe on Windows.** Signal 0 there is
  `CTRL_C_EVENT` (a console control event, not "does it exist") and every other
  signal is TerminateProcess. The game lock's stale-holder check
  (`tools/civ6_control/gamelock.py`) and the harness's stale-worker check used
  it; a lock left by a crashed run would never have been taken over. Windows
  now asks the system (`civ6_env.pid_alive`), and `selfcheck` takes a stale lock
  over on the Windows runner.
- **There is no `ps`.** `civ6_env.game_pids()` would have read "no game" every
  poll, and the harness ends the moment it does. Windows reads the process table
  in-process; command lines (to tell CIVVIS's workers from a reused pid) come from
  PowerShell's `Get-CimInstance Win32_Process`.
- **`--stop` sent SIGTERM**, which on Windows is TerminateProcess: no teardown,
  the lock and the mod left behind. On Windows `--stop` writes the stop request
  it always wrote and the harness polls for it.
- **The mod strips every backslash from the path it ATTACHes**
  (`sqlSafe` in `CivvisControlAgent.lua`), so a Windows path would have reached
  SQLite as `C:Usersname...` and the mod would have opened some other file. The
  harness now hands the mod that path with forward slashes on Windows, which
  Windows and SQLite both accept; `selfcheck` checks the mod would attach the
  worker's file. Apostrophes are stripped too, on every system: a runs folder
  whose path holds one cannot work (`doctor` says so; set
  `CIVVIS_HOTSEAT_RUNS`). `civ6_play.py` (the unattended lane, not in the
  bundle) still passes the plain path.
- **The mod's sources do not decode under the Windows code page.** Python on
  Windows reads files as cp1252 unless told otherwise, and
  `CivvisControlAgent.lua` holds byte 0x90, which cp1252 cannot decode, so
  `install.py` would fail on its first read. The bundle runs in Python's UTF-8
  mode; a run from a checkout on Windows needs `set PYTHONUTF8=1`. The Windows
  job records this as a finding step.
- **CRLF (`\r\n`) log relay and byte offsets on Windows.** `watch.py`
  (`LogTail`, `HotseatLogDemux`) and `civ6_hotseat.py` (`Journal`,
  `ModdingLog`) now read logs in binary UTF-8 mode with exact byte offsets and
  CRLF stripping so Windows `\r\n` lines, split `\r`/`\n` chunks, and early
  delivered JSON lines never duplicate or drift on offset, and `events.jsonl`
  always writes UTF-8 with LF endings.
- **Non-admin Windows installs under `Program Files (x86)` fell into macOS
  Finder AppleScript.** When a standard Windows user could not write to
  `<install>\DLC\CivvisControl` without UAC elevation, `install.py` previously
  attempted `_finder_replace` (`osascript`). On Windows it now never calls
  Finder and instead falls back automatically to the user-writable
  `Documents\My Games\Sid Meier's Civilization VI\Mods\CivvisControl` folder
  for person-facing Hot Seat games (while refusing to create a duplicate mod if
  an older locked copy still exists in `DLC`). `doctor` reports whether `DLC`
  is writable, lists both watched Windows executables (`CivilizationVI.exe` and
  `CivilizationVI_DX12.exe`), checks the runs folder for SQLite `ATTACH`
  apostrophes (allowing spaces like `C:\Temp\civvis runs`), and reports runtime
  signing state with platform first-run guidance.
- **A player called O'Neil could not start a game** (found 2026-12-25 by running
  the self-check with such a home folder). Civ VI drops an apostrophe from the
  path it attaches, and the runs folder is in the player's home, so the app
  stopped and asked for an environment variable. The app now keeps such a
  player's games in `%ProgramData%\CIVVIS-ONeil` (on a Mac
  `/Users/Shared/CIVVIS-ONeil`). Spaces, umlauts and Chinese characters in the
  name need nothing: the same self-check passes with them. What Civ VI itself
  does with such a path has not been tried in a game.
- **Every decision worker died on its first board** (measured: the first
  Windows run of the bundle job). `civ6_decision_trace.py` checks that the
  decider binary did not change while it hashed it by comparing `os.stat` of
  the path with `os.fstat` of the open handle. On the Windows runner the two
  disagreed for the decider copied into the run directory, so it raised
  "decision binary changed while recording provenance" on the first decision
  and the worker died. Windows now asks `os.stat` both times. The job's
  findings step compares the two: on a checkout file every field agrees, and
  on the decider copied with `shutil.copy2` (as `freeze_binary` copies it),
  idle or running, only `st_ctime_ns` differs, by 24 s (`os.stat`
  1795762985606911500 against `os.fstat` 1795762961649839800, run
  45954989582).
- **`--manual-lobby` refused every Windows path.** It stops when the orders
  path holds a quote or a backslash, which every Windows path does; it now
  checks the path as the mod is handed it (forward slashes). Its loop polls the
  Windows stop request too, and an abbreviated `--manual` re-executes the
  frozen program rather than handing it a script path it cannot run.
- **A frozen copy of the decider named `civvis_orders` would not start**:
  CreateProcess appends `.exe` to a name without one. The pinned copy keeps
  `civvis_orders.exe`.
- `civ6_env.quit_game()` refuses on Windows rather than hard-kill the game.

Seen, and left as they are:

- `install.py` writes the configured scripts in text mode, so on Windows they
  land with CRLF line endings: the seat agent is 779,549 bytes there against
  755,639 on macOS (measured in the bundle job). Lua reads either. The size
  guard against the game's silent drop of a script near 1 MiB
  (`LUA_SIZE_KNOWN_GOOD`) counts the bytes before that translation, and the
  drop itself was measured on macOS only.
- Off the bundle's path: `watch.GameLiveness` (used by `civ6_play.py`'s relay)
  still probes with `os.kill(pid, 0)`, and `--resume` looks for saves in the
  macOS folder only.

### What was measured on a Mac with the download, and what is left

Asked for before the bundle was called supported: one whole short game played
by the unpacked download, not a checkout, opened as in section 1.

- **2026-12-01, the release's own macOS zip** (sha256 `83fdb863...`, built from
  `b1e191ef`), unpacked and started from a shell with Play asked for, a
  stand-in for the person in the game's menus and at seat 0
  (`app-live-20261201T1606Z`): the window went installing, launching, loading,
  lobby, then your turn and CIVVIS's turn by turns to turn 8; the CIVVIS seat's
  25 orders read `source civvis`; after quitting Civ VI and removing the mod
  `codesign -v` on `Civ6.app` reported it valid. That start borrows the
  terminal's App Management permission.
- **2026-12-01, the same application started as a person starts it** (`open`,
  so macOS judges CIVVIS itself): with the browser's mark, the "Not Opened"
  stop of section 1; without it, straight to the window. Play then met macOS's
  refusal and the window said "macOS needs your permission". That run found
  three faults, fixed in #6221 (the first frame said the game was not found, a
  refused install left an empty mod folder in the game, and the status line
  called that folder the mod).
- **2026-12-03, a build of `main` after #6221, in Applications, with the owner
  at the switch**: the window's Open System Settings, CIVVIS switched on under
  App Management, macOS's Quit & Reopen, Play: installed in two seconds and
  the game started, with no terminal in between (`own-name-20261203T0412Z`).

- **2026-12-03, the game opening its own Hot Seat page** (#6226; a frozen
  build of that change started from a shell, with a stand-in that touched no
  menu before Confirm Settings; run by the session that wrote it,
  `app-front-20261203T0357Z` and `app-front-20261203T0532Z`): the setup page
  was open without a click, the staging room's rows were CIVVIS 1 to 5, and in
  the second run the window went opening, setup, starting and through the
  turns to stopped; Civ VI quit, the mod removed, `codesign -v Civ6.app` valid.

- **2026-12-03, turns in the application's own name** (run by the session
  that wrote the window, with the same copy in Applications, untouched;
  `own-name-20261203T0652Z`): started with `open`, so with no terminal's
  permission, it showed no permission screen, installed in under a second,
  started the game, and after a stand-in had set the Hot Seat game up played
  to turn 8 (`summary.json`: "reached turn 8"; 16 CIVVIS orders `source
  civvis`). Civ VI quit from its menu, the mod removed, `codesign -v Civ6.app`
  valid. Two earlier tries that evening had reached the lobby and failed in
  the stand-in, not in the program. Found on the way: the game does not come
  forward by itself (section 1, step 2).

- **2026-12-03, the game coming forward by itself** (#6288; run by the
  session that wrote it: a frozen build of the change started from a shell,
  and a stand-in that raised nothing for the first 41 seconds;
  `app-forward-20261203T1608Z`): Civilization VI was the program in front at
  each of seven looks, 4 to 41 seconds after its process appeared, and the
  window went from Play through the turns to stopped at turn 8 in 1 minute 46
  seconds; Civ VI quit, the mod removed, `codesign -v Civ6.app` valid. The
  control, the build before the change (`771a1fa7`) under the same script
  (`app-forward-control-20261203T1656Z`): Google Chrome was in front at all
  seven looks, the game had no window the stand-in could read at 43 seconds,
  and it played only once the stand-in had raised it (2 minutes 15 seconds).
  In both runs the two-step lobby held: the Hot Seat page open with no click,
  the rows CIVVIS 1 to 5, and the stand-in pressing only Confirm Settings and
  Start Game. **It does not always hold.** Of the sixteen runs of
  2026-12-03 and 12-04 with the change in the build (this one and the
  fifteen below, all started from a shell), the game came forward by itself
  in six and stayed behind Google Chrome or Finder in ten. Which program was
  in front before the start did not decide it: Chrome was before one run
  that came forward and six that did not, Finder before three that came
  forward and three that did not, Terminal before one that came forward (two
  runs did not record it).
  A start in the application's own name, where the window is the program
  in front, was not covered by any of these: it was run on 2026-12-04 (the
  entries on the `Mods` folder below), and the game came forward in nine
  runs of nine.

- **2026-12-03, the quick game** (#6367; run by the session that wrote it: a
  frozen build of the change started from a shell, and a stand-in that
  pressed nothing; `app-quick-20261203T1733Z` and
  `app-quick-20261203T1749Z`): with no key and no click the game opened its
  setup page, confirmed, seated five CIVVIS rows and started (its
  `Automation.log`: page, confirm, seats and start each `ok=true`), 52 and 42
  seconds after Play, and the window went through "Starting your game" and
  the turns to stopped at turn 8, 1 minute 28 and 1 minute 7 seconds after
  Play. The game it made, by the harness's own lobby record, both times: 6
  players, Small, Pangaea, Online speed, every player Prince, Gathering Storm
  rules, random leaders. Both games ran behind another program, as above; in
  the second, whose build had the notice, the window showed "Civilization VI
  is running behind your other windows. Click it in the Dock." from 7
  seconds after the game appeared until CIVVIS stopped. After the second,
  Civ VI quit from its menu, the mod was removed and `codesign -v Civ6.app`
  reported it valid; after the first the stand-in could not quit the hidden
  game from its menu ("Civ VI did not quit"). A third, with the application
  built from `main` at the merge (`d1cf9747`;
  `app-quick-main-20261203T1835Z`): the game starting 44 seconds after Play,
  turn 8 done at 1 minute 4 seconds, the notice in the trace from 9 seconds
  after Play, Civ VI quit from its menu, the mod removed, the signature
  valid. **Not covered:** a person's hands; a start in the application's own
  name.

- **2026-12-03, a row keeps its name** (#6384; the same no-touch quick game,
  `app-names-20261203T1908Z`): the harness's log has each seat claim the name
  its row had in the staging room, "seat 1 is 'CIVVIS 1'" to "seat 5 is
  'CIVVIS 5'", each applied. Before the change every seat renamed itself
  "CIVVIS jack N" on its first turn.

- **2026-12-04, the seat choices** (#6273; run by the session that wrote the
  window, the application built from `main` at `2eeed443`, started from a
  shell with Play, a quick game, a stand-in that pressed nothing; each
  stopped at "reached turn 8" with the mod removed and the signature valid
  afterwards). Read from each run's stored choice, the harness's config and
  log and its lobby record:
  - **The highest rated agent in every seat**
    (`picker-strongest-20261204T0017Z`): five seats of `holy`, named CIVVIS
    LeapOfFaith 1 to 5 in the staging room and the game, 8 turns each.
  - **A mix of specialists** (`picker-mix-20261204T0028Z`): `jack`, `holy`,
    `tourist`, `moonshot`, `siege` in row order, named CIVVIS
    JackOfAllTrades, LeapOfFaith, CultureShock, MoonshotMaven and SiegeTheDay,
    8 turns each.
  - **Choose each seat** (`picker-each-20261204T0033Z`; stored as holy, holy,
    Civ VI's AI, siege, Civ VI's AI): the game was made with 4 human and 2 AI
    players; rows 2, 3 and 5 were CIVVIS LeapOfFaith 1, CIVVIS LeapOfFaith 2
    and CIVVIS SiegeTheDay and took 8 turns each as Hot Seat humans; rows 4
    and 6 were Civ VI's own AI (`computer` in the lobby record). This game
    ran behind Finder throughout with the notice in the window's trace; the
    stand-in could not quit the hidden game from its menu and the wrapper
    closed it.

  **Not covered:** a person choosing the seats by hand in the window (the
  stored choice was written to its options file); more than 8 turns.

- **2026-12-04, a click during a quick game's setup** (the same build;
  `app-touch-20261204T0023Z`): **it did not hand the setup back.** With the
  game in front, the stand-in clicked twice on the staging room's background
  after the game had confirmed its settings; the game still wrote `start
  ok=true` and started. The reason is in the game's own files: the staging
  room's column is a box that consumes the mouse, so the page's input
  handler, where CIVVIS listens, never hears a click on it; the setup page
  listens for keys only.

- **2026-12-04, a key during a quick game's setup** (the same build;
  `app-key-20261204T0101Z`): **it handed the setup back.** With the game in
  front, the stand-in pressed Return twice once the game had opened its
  setup page; 0.8 seconds later the game wrote "confirm declined: the player
  is at the screen" and pressed nothing more, and the window went from
  "Starting your game" to "Set up your game" in a second. The page still
  showed Confirm Settings; the stand-in pressed it, the staging room's rows
  were CIVVIS 1 to 5, it pressed Start Game, and the game played to turn 8.
  The mod removed, the signature valid. A key in the staging room is tested
  only.

- **2026-12-04, your own map and leader on the new build** (the same build,
  the stored choice "I choose the map and my leader in Civ VI";
  `picker-mine-20261204T0049Z`): the harness ran without `--quick-game`, the
  Hot Seat page opened by itself, the stand-in pressed only Confirm Settings
  and Start Game, the seats claimed CIVVIS 1 to CIVVIS 5, 8 turns for every
  seat. Google Chrome was in front at all seven looks; the window showed the
  hidden-game notice from 8 seconds after Play and dropped it once the
  stand-in had brought the game forward, the first time the notice was seen
  to go.

- **2026-12-04, CI's own bundle of `main`** (the macOS archive built by
  `hotseat-bundle` run 47237945752 from `4287aac9`, 48 commits and four
  changes to the control mod after the build above; unpacked, self-check 11
  of 11, started from a shell with Play, a stand-in that pressed nothing;
  `ci-main-4287aac9-20261204T0056Z`): the default first run, a quick game
  against the all-rounder. The game started by itself 41 seconds after Play
  and was the program in front from the first look; the seats claimed
  CIVVIS 1 to CIVVIS 5; six players, Small, Pangaea, Online, Prince; 8 turns
  for every seat, done 1 minute 8 seconds after Play; Civ VI quit from its
  menu, the mod removed, `codesign -v Civ6.app` valid. This was the check
  before the rebuild of 2026-12-04 was published.

- **2026-12-04, the published download itself** (the macOS archive at the
  release's public address, sha256 `2d985801...8430ff7`, built from
  `562642b3` by run 47243407665; fetched with `curl`, its sum checked against
  `SHA256SUMS.txt`, unpacked, signature valid, self-check 11 of 11, started
  from a shell with Play, a stand-in that pressed nothing;
  `public-562642b3-20261204T0159Z`): a quick game against the all-rounder
  started by itself 43 seconds after Play; seats CIVVIS 1 to CIVVIS 5; Small,
  Pangaea, Online; turn 8 reached 1 minute 7 seconds after Play. Google
  Chrome was in front throughout and the window showed the hidden-game
  notice from 8 seconds after Play. Civ VI quit from its menu, the mod
  removed, `codesign -v Civ6.app` valid.

- **2026-12-04, your own map as the default** (#6466; the macOS archive
  built by `hotseat-bundle` run 47254008783 from `a998ddb7`; unpacked,
  signature valid, self-check 11 of 11, started from a shell with Play, the
  window's stored choices moved aside so that it ran on its own defaults, a
  stand-in that pressed nothing;
  `ci-main-a998ddb7-default-20261204T0356Z`): a quick game against the
  all-rounder started by itself 45 seconds after Play; seats CIVVIS 1 to
  CIVVIS 5; Small, Pangaea, Online, Prince; turn 8 reached 1 minute 14
  seconds after Play. The run's settings had the see-through wait on with no
  option asking for it, and the game recorded it going on at the end of each
  of the stand-in's turns and off at the start of the next (16 records over
  8 turns). Google Chrome was in front throughout, so the map during the
  wait was not looked at, and the window showed the hidden-game notice from
  8 seconds after Play. Civ VI quit from its menu, the mod removed,
  `codesign -v Civ6.app` valid.

- **2026-12-04, the same on a later `main`** (run 47263329421 from
  `3a0d4fc4`, three hot seat changes on: #6469, #6477, #6478; the same
  script; `ci-main-3a0d4fc4-default-20261204T0616Z`): started by itself 45
  seconds after Play, turn 8 at 1 minute 9 seconds, the see-through wait on
  by default with the same 16 records, Chrome in front throughout. This and
  the run above were the checks before the second rebuild was published.

- **2026-12-04, the published download with your own map as the default**
  (the macOS archive at the release's public address, sha256
  `c3dde83d...2358dcd`, built from `b42efb2c` by run 47280471847; the
  Windows archive is `f8532fc2...3dae3d4`; fetched with `curl`, both sums
  checked against `SHA256SUMS.txt`, unpacked, signature valid, self-check 11
  of 11, the guide inside it the one with #6483, started from a shell with
  Play on the window's own defaults, a stand-in that pressed nothing;
  `public-b42efb2c-20261204T0702Z`): a quick game against the all-rounder
  started by itself 42 seconds after Play; seats CIVVIS 1 to CIVVIS 5;
  Small, Pangaea, Online; turn 8 reached 1 minute 7 seconds after Play; the
  see-through wait on with no option asking for it, on at the end of each of
  the stand-in's 8 turns and off at the start of the next. Finder was in
  front throughout and the window showed the hidden-game notice from 8
  seconds after Play. Civ VI quit from its menu, the mod removed, `codesign
  -v Civ6.app` valid. `releases/latest` still answered `v0.6.1`.

- **2026-12-04, the mod in the user `Mods` folder, started in the
  application's own name** (#6531; run by the session that wrote it and read
  here from its evidence: CI's bundle of that change, run 47286917247,
  opened with `open -n` so that macOS judges CIVVIS itself, Play and nothing
  else, a stand-in that pressed nothing; `own-usermods-20261204T0745Z`,
  `...T0806Z`, `...T0811Z`): three quick games, each to turn 8. No
  permission screen in any (the window went checking, installing, launching
  with no permission step). No terminal's permission stood behind it (the
  window's parent was the system), and the copy was a fresh build with no
  App Management grant of its own (the session that ran it reports macOS's
  log refusing it one at each start; that line is not in the evidence
  folders). The mod was installed
  within a second at `.../Sid Meier's Civilization VI/Sid Meier's
  Civilization VI/Mods/CivvisControl` and the game logged loading it from
  there. At four looks per game (before Play, at the install, during play,
  after) there was no CIVVIS folder inside `Civ6.app` and `codesign -v
  Civ6.app` was valid; after each game the `Mods` folder was empty again.
  The third game began with the mod index the second had left and it was the
  same file throughout. The game was the program in front four seconds after
  it appeared, in all three, with the CIVVIS window in front before it. The
  games started 47 to 50 seconds after Play and reached turn 8 at 1 minute
  12 to 17 seconds; the see-through wait was on in each.
  **Not covered:** a person's hands; a Mac where the game has never been
  started; a copy of the mod left inside the game by an older download;
  Windows, which this does not change.

- **2026-12-04, the same with CI's bundle of `main`** (run 47300390924 from
  `ef7cfd91`, the commit that merged #6531; unpacked, signature valid,
  self-check 11 of 11, started in its own name by the same script, the
  window on its own defaults; `ci-main-ef7cfd91-default-20261204T0901Z`): no
  permission screen; the mod in the user `Mods` folder; no CIVVIS folder
  inside `Civ6.app` and `codesign -v Civ6.app` valid at all four looks; the
  game in front four seconds after it appeared; started 46 seconds after
  Play, turn 8 at 1 minute 8 seconds, the see-through wait on. This was the
  check before the third rebuild was published.

- **2026-12-04, the published download with no permission asked** (the
  macOS archive at the release's public address, sha256
  `53215e96...f1d6d5c74`, built from `82a54add` by run 47303454549; the
  Windows archive is `baaa5db6...cdce364c`; fetched with `curl`, both sums
  checked against `SHA256SUMS.txt`, unpacked, signature valid, self-check 11
  of 11, the guide inside it the one with #6558, started in its own name
  (`open -n`, the window's parent the system) with Play on the window's own
  defaults and a stand-in that pressed nothing;
  `public-82a54add-20261204T0937Z`): no permission screen (checking,
  installing and launching within two seconds); the mod installed at
  `.../Sid Meier's Civilization VI/Sid Meier's Civilization VI/Mods/
  CivvisControl` and loaded by the game from there; no CIVVIS folder inside
  `Civ6.app` and `codesign -v Civ6.app` valid before Play, at the install,
  during play and after; the user `Mods` folder empty again afterwards. The
  game was the program in front four seconds after it appeared. A quick game
  against the all-rounder started by itself 47 seconds after Play; six
  players, Small, Pangaea, Online; turn 8 reached 1 minute 13 seconds after
  Play; the see-through wait on. `releases/latest` still answered `v0.6.1`.
  That copy had never been given App Management, and this Mac's Civilization
  VI had been started many times before: the first game on a Mac that has
  never run it is still not covered.

- **2026-12-04, the fourth rebuild: the settling fixes** (the download is
  rebuilt when the CIVVIS seats' play changes too, not only when a player's
  steps do; this one carries #6534, which makes a seat finish a banked
  Builder or Settler first and arms three settling genes for hot seat games,
  and the decider and mod changes merged since `82a54add`). Before
  publishing, CI's bundle of `1e747ca9` (run 47316073997) played a game
  started in its own name (`ci-main-1e747ca9-default-20261204T1039Z`: no
  permission screen, turn 8). Then the published archive (sha256
  `b8cce414...4b93f5157`, built from `0931c387` by run 47318494082,
  published 11:19Z; the Windows archive is `b6b49a62...41d0d38f4`; fetched
  with `curl`, both sums checked against `SHA256SUMS.txt`, signature valid,
  self-check 11 of 11, started in its own name on the window's own defaults
  by a stand-in that pressed nothing; `public-0931c387-20261204T1140Z`): no
  permission screen; the mod in the user `Mods` folder; no CIVVIS folder
  inside `Civ6.app` and `codesign -v Civ6.app` valid at all four looks; the
  game in front four seconds after it appeared; the harness armed 308 of 308
  listed genes, 18 of them the hot seat list's; a quick game started 47
  seconds after Play and reached turn 8 at 1 minute 8 seconds, the
  see-through wait on. `releases/latest` still answered `v0.6.1`. Eight
  turns show that the build plays, not how it settles.

- **2026-12-04, a first start ever** (#6584; run by the session that wrote
  it and read here from its evidence. The game, the window and its harness
  were started with an empty scratch home, only Steam's folder linked in, so
  to the game it was its first start on that computer and nobody's saves or
  options were touched):
  - `fresh-home-20261204T1025Z`: with nothing in the home, the game's first
    start made its documents folder; with only `Mods/<a probe mod>` made
    there beforehand, the first start logged `Loading Mod` for it. So the
    mod can go in before the game has ever run.
  - `fresh-quick-20261204T1047Z`, the window as published then: installed
    into the scratch home's `Mods` folder with no permission asked, started
    the game, and the game sat on its own start screen. The window said
    "Opening the Hot Seat setup page" and, 76 seconds later, "Set up your
    game"; the stand-in pressed nothing and gave up after 300 seconds.
  - `fresh-continue-20261204T1145Z`, CI's bundle of #6584 (run
    47323054076): the window said "Press Continue in Civilization VI" from 6
    seconds after the game began loading. Return did not accept the screen;
    one click on Continue did, and the game's log had the Hot Seat page
    open, the settings confirmed and the five rows seated two seconds later.
    The quick game started and reached turn 8. No CIVVIS folder inside
    `Civ6.app` and `codesign -v Civ6.app` valid at all four looks; the real
    user's `Mods` folder empty throughout.
  **Not covered:** a real new install on a real home; the first start after
  a game update (reasoned from the game's own script, `IntroScreen.lua`, not
  seen); Windows.

- **2026-12-04, the fifth rebuild: a first start ever, from the published
  download** (#6584 in the download; the macOS archive at the release's
  public address, sha256 `df53fc57...dc629c8c3`, built from `c3d3a1e5` by
  run 47336049599, published 13:14Z; the Windows archive is
  `3feb8f96...40d09f304`; fetched with `curl`, both sums checked against
  `SHA256SUMS.txt`, signature valid, self-check 11 of 11, the guide inside
  it the one with #6604). Before publishing, CI's bundle of `5adb9dba` (run
  47331967909) had played both games below
  (`ci-main-5adb9dba-default-20261204T1226Z`,
  `ci-main-5adb9dba-fresh-20261204T1231Z`). The published archive then
  played them, a stand-in pressing nothing but Continue:
  - started in its own name on this Mac's own home
    (`public-c3d3a1e5-20261204T1355Z`): no permission screen, the mod in the
    user `Mods` folder, the game in front four seconds after it appeared, a
    quick game started 46 seconds after Play, turn 8 at 1 minute 11 seconds;
  - as a first start ever, in an empty scratch home
    (`public-c3d3a1e5-fresh-20261204T1425Z`): no permission screen; the
    window said "Press Continue in Civilization VI" from 10 seconds after
    the game began loading; Return, 51 seconds after the game came up, was
    not accepted; one click on Continue at 63 seconds was, and the window
    went to "Starting your game" two seconds later; the game started 85
    seconds after Play and reached turn 8 at 2 minutes 1 second. The real
    user's options and Hall of Fame were not written, and the scratch home
    was removed afterwards.
  In all four games there was no CIVVIS folder inside `Civ6.app` and
  `codesign -v Civ6.app` was valid at every look. In the check before
  publishing, the stand-in's first click on Continue, 58 seconds after the
  game came up, did nothing, and its second, at 77 seconds, was accepted;
  the session that wrote the window saw the same in a run of its own and
  reads it as the button not being there until about a minute after the
  game comes up in a new home, which is why the window says "When you see
  it". `releases/latest` still answered `v0.6.1`.

Left: Open Anyway pressed on a copy a browser really downloaded; a person
playing a game through the window by hand.

### What must be measured on a Windows machine with Civilization VI

Before Windows is called supported, someone with the game (Steam, Gathering
Storm) runs each of these and writes the result into this section and
`docs/CIV6_COMPUTER_CONTROL.md`. Commands are for the bundle unless they say
"from a checkout" (Python 3.12, `set PYTHONUTF8=1`).

1. **Where things are.** `civvis-hotseat doctor` with the game installed: is the
   install found (also from a second Steam library), is the user folder
   `Documents\My Games\Sid Meier's Civilization VI` (or its OneDrive-redirected
   copy) with `AppOptions.txt`, `Logs` and `Mods` in it, and does
   `Mods.sqlite` live there (`install.py` deletes it so the next launch rescans)?
2. **Can the mod be written there.** `civvis-hotseat --manual-lobby` with the
   game closed: does the install into `<install>\DLC\CivvisControl` succeed
   without administrator rights? Steam's default library is under
   `Program Files (x86)`.
3. **Does the game discover it, and does `Automation.Log` write.** Start the
   game, enter a Hot Seat game with one Human row after yours, and look for the
   mod's first lines:
   `findstr CIVVISJSON "%USERPROFILE%\Documents\My Games\Sid Meier's Civilization VI\Logs\Automation.log"`
   (or wherever `doctor` says the log is). A `"kind":"loaded"` line means the
   DLC folder was scanned and the log works. If nothing appears: copy the
   installed `CivvisControl` folder into the user `Mods` folder, delete
   `Mods.sqlite`, restart the game and look again, and record which location
   was scanned. Also record whether the log's lines end in CRLF or LF (the
   relay was measured on LF only).
4. **Does ATTACH reach CIVVIS's file.** In the seat's `events.jsonl`
   (`~\civvis-civ6-runs\hotseat\<tag>\<tag>-p1\`), the `orders_channel` event
   must read `"attached": true` with the forward-slash path, and the `turn`
   events must read `"orders_source": "civvis"`, not `"fallback"`. The deeper
   probe, from a checkout: run the harness with
   `--manual-lobby --play-flags=--probe-channels`, run
   `python tools/civ6_control/probe_channel.py --seconds 240` beside it, then
   `python tools/civ6_control/probe_channel.py --report <seat run dir>`; the
   `db_attach` and `db_orders` fields must name no error.
5. **Path quoting.** Repeat 4 with `set CIVVIS_HOTSEAT_RUNS=C:\Temp\civvis runs`
   (a space) to confirm a quoted path with spaces attaches; a path with an
   apostrophe is known not to.
6. **Process names.** With the game at its main menu, `civvis-hotseat doctor`
   must say "game running: yes" under both the DirectX 11 and DirectX 12
   executables; otherwise the harness believes the game closed and stops.
7. **Hot Seat menus and turns.** A whole game of a few turns: the staging-room
   wording the printed instructions use, the hand-over screen pressed for you,
   the cover over CIVVIS's turns, CIVVIS seats ending their own turns, and
   `hotseat_seat` events reading `"applied": true` (the seat names).
8. **Stopping.** `civvis-hotseat --stop` from a second window while a game runs
   (the Windows stop request), then `civvis-hotseat --status`; and Ctrl-C in
   the harness window. The game must stay up, the workers must be gone, and a
   new `--manual-lobby` must start without complaining about the game lock.

### Measured on a Windows on ARM laptop, before the game was installed (2026-12-05)

The first Windows machine outside CI: a Snapdragon X laptop (8 cores at
3.0 GHz, 4 GB RAM, Adreno GPU, Windows 11 Home 26200 ARM64), on battery,
with Steam downloading Civilization VI. The published
`civvis-hotseat-windows-x86_64.zip` (`3feb8f96...0d09f304`, matching
`SHA256SUMS.txt`) runs there under Windows' x86-64 emulation (Prism), Python,
decider and all.

- **`doctor`** reports `Windows 11 (ARM64)`, resolves the game folder from
  Steam's library under `Program Files (x86)` and the user folder from the
  OneDrive-redirected `Documents` (item 1, in part: `AppOptions.txt` and
  `Logs` were missing because the game had never been started). The first
  run took 27.9 s, the emulator translating a freshly unpacked program and
  Defender scanning it; later runs 2.7 to 5.2 s.
- **`selfcheck`**: 11 of 11 pass, 158.8 s. Its decision worker answered the
  turn-1 board in 14.0 s, and `--stop` ended the manual lobby in 31.1 s.
- **The decider on a real late game**: the 61.6 MB journal of
  `docs/performance/2026-10-15-native-base-world-cost.input.events.jsonl.gz`
  (turns 1 to 200). One turn-200 decision took 20.2 s cold and 4.2 s warm
  (3.0 s CPU), 136 MB at peak. A `--serve` decider answering turns 196 to 200
  took 11.5 s (7.7 s CPU), about 1.2 s of CPU a frame after the first, and
  held 125 MB. A decider holds about 50 MB plus 1.1 times its journal (72 MB
  on the same turns with the journal cut at turn 100), so five seats at a
  100 MB journal hold about 0.8 GB beside the game.
- **A freshly copied decider starts slowly**: `freeze_binary` copies the
  34 MB decider into every run directory, and a fresh copy's first decision
  took 8.6 and 9.6 s against 1.6 s for the original (1.3 s of CPU in each:
  the rest is outside the process). A hard link's first took 2.0 and 3.7 s.
- **Idle workers**: five frozen workers on quiet journals at the Play
  button's 10 ms poll spent 42% of a core with four of them alive.
- **Steam itself**: the Steam client (x86-64, emulated) spent about two cores
  while its window was open and 0.8 with it minimized, mid-download. On a
  machine like this, minimize Steam before playing.

## 3. What a public release still needs

- **The publisher's certificates**, so that neither system's first-open
  warning appears (owner, 2026-12-01: "we should make sure civvis clears the
  'free of malware' check on macs and windows too"). No build can pass those
  checks for itself: each asks whose program this is, and only a certificate
  issued to the publisher answers. The build is ready for them
  (`tools/package_hotseat.py`, and the release run of
  `.github/workflows/hotseat-bundle.yml`, which signs with whatever the
  repository's secrets hold and is unsigned while they hold nothing, which is
  the state on 2026-12-03: no signing identity on the build Mac, no signing
  secret in the repository).
  - **macOS: an Apple Developer Program membership** (the owner's own, 99 USD
    a year). From it: a *Developer ID Application* certificate, exported with
    its key as a `.p12` (secrets `APPLE_DEVELOPER_ID_P12`, the file in base64,
    and `APPLE_DEVELOPER_ID_P12_PASSWORD`), and an App Store Connect API key
    for the notary service (secrets `APPLE_NOTARY_KEY_P8`, the key file's
    text, `APPLE_NOTARY_KEY_ID` and `APPLE_NOTARY_ISSUER_ID`). With them a
    release run signs every one of the application's 57 Mach-O files with the
    hardened runtime and Apple's timestamp, sends the archive to the notary
    service, staples the ticket and has Gatekeeper judge the result
    (`spctl --assess`) before anything is uploaded. Tried here as far as it
    goes without a certificate (2026-12-03, `--sign-identity -`): the
    application signed ad hoc **with the hardened runtime** passed its whole
    self-check, 11 of 11, with no allowance but the one an ad hoc signature
    itself needs. Sending it to Apple and the certificate's own signature are
    **not tried**: they cannot be without the certificate. A Developer ID has
    a second gain: macOS knows a signed application by its publisher, so the
    App Management switch (section 1) should survive a newer download.
  - **Windows: a code-signing certificate or signing service** in the owner's
    name, which is theirs to choose (a certificate from a certificate
    authority, which today lives on a hardware key or in the authority's cloud;
    Microsoft's own signing service; a free service for open source projects
    that signs from the build). Whichever it is, the build takes it as one
    command, the secret `WINDOWS_SIGN_COMMAND`, run for `CIVVIS.exe`,
    `civvis-hotseat.exe` and `civvis_orders.exe` with `{file}` where the path
    goes (for example `signtool sign /fd SHA256 /tr <timestamp address> /td
    SHA256 ... {file}`). **Not tried**: the command runs on the Windows runner
    only when the secret exists. SmartScreen also weighs how many people have
    run a file, so a newly signed program may still be questioned for a while.
- **The Windows measurements above.**
- **The publishing** is run by hand ("Run workflow" on `hotseat-bundle.yml`
  with `release` set to `draft` or `publish`; first run 2026-12-01 as a
  draft, first published on 2026-12-03 from `865e2de8`, and rebuilt in place
  from `main` since: `SHA256SUMS.txt` on the release lists the archives that
  are there now, and the release's notes the revision). It builds the decider with the full release profile (a bundle check
  builds without LTO to stay fast) and puts both archives, under fixed names,
  on the GitHub Release tagged `hotseat`, so the download's address never
  changes:
  `https://civvis.ai/github/releases/download/hotseat/civvis-hotseat-macos-arm64.zip`
  (and `...-windows-x86_64.zip`). It is a prerelease and never "latest":
  civvis.ai/download resolves `releases/latest/download/<asset>` for the
  engine, and a hot seat release that became latest would break those links.
  A `draft` is visible to the owner only until its Publish button is pressed.
  Each platform runs its unpacked worker on the recorded opening and midgame
  for every Workshop strategy. Its frozen app must also write the same settings
  and ordered commands as that worker on the self-check board. Before a draft
  or publication, the job compares those results with the worker certified
  against the browser, WebAssembly and Lua, then checks the ZIPs again against
  the approved checksums. These recordings cover specific decisions only.
  Windows ARM64 may be omitted until a download exists. If it already exists
  on the release, retry a failed ARM64 build before replacing any archives.

### Operator release checklist (external prerequisites)

Everything verifiable without signing secrets or a Windows Civilization VI PC
is automated in `tools/package_hotseat.py` (`--signing-preflight` and
`--verify-signature`), `tools/hotseat_release_gate.py` (`check-secrets`,
`check-drift`, `check-workflow`, `audit-release`, `windows-checklist`, and
`gate`), and
`.github/workflows/hotseat-bundle.yml` (per-Mach-O signature + hardened-runtime
+ notarization verification on macOS, post-sign `Get-AuthenticodeSignature`
`Status == Valid` verification across `CIVVIS.exe`, `civvis-hotseat.exe`, and
`civvis_orders.exe` on Windows, and `SHA256SUMS.txt` integrity and
asset-coverage verification including `windows-arm64` when built).

Before promoting the `hotseat` release from unsigned prerelease to public
signed release, configure these **6 GitHub Actions secrets** and complete the
8-item Windows x86-64 live-game verification receipt:

| Secret | Platform | Purpose |
|---|---|---|
| `APPLE_DEVELOPER_ID_P12` | macOS | Base64-encoded `.p12` containing the *Developer ID Application* certificate and private key |
| `APPLE_DEVELOPER_ID_P12_PASSWORD` | macOS | Password protecting the `.p12` export |
| `APPLE_NOTARY_KEY_P8` | macOS | App Store Connect API `.p8` private key text for `xcrun notarytool` |
| `APPLE_NOTARY_KEY_ID` | macOS | Key ID for the App Store Connect API key |
| `APPLE_NOTARY_ISSUER_ID` | macOS | Issuer UUID for the App Store Connect API key |
| `WINDOWS_SIGN_COMMAND` | Windows | Publisher signing command with `{file}` placeholder (run on `CIVVIS.exe`, `civvis-hotseat.exe`, `civvis_orders.exe`, then verified with `Get-AuthenticodeSignature`) |

#### Single-command release gate (`tools/hotseat_release_gate.py`)

`tools/hotseat_release_gate.py` is read-only against GitHub Releases and
repository secrets, supports `--json` on every subcommand, and returns strict
exit codes (`0` = public-release ready, `1` = missing external prerequisites or
release drift, `2` = invocation or environment error):

```sh
# 1. Check which of the 6 GitHub Actions signing secrets are installed vs missing
#    (also emits exact non-sensitive `gh secret set` commands for any missing secrets):
python3 tools/hotseat_release_gate.py check-secrets --local-preflight

# 2. Check whether the published `hotseat` release has drifted behind `main` on
#    Hot Seat / desktop companion paths (reports unshipped commits & diverged branch SHAs):
python3 tools/hotseat_release_gate.py check-drift --head origin/main

# 3. Verify `.github/workflows/hotseat-bundle.yml` secret names, archive asset names,
#    permissions, `--prerelease --latest=false` guards, and PR trigger paths match 1-to-1:
python3 tools/hotseat_release_gate.py check-workflow

# 4. Audit the published `hotseat` GitHub Release read-only:
#    verifies isPrerelease=true, never "latest", SHA256SUMS.txt coverage & digests
#    (including windows-arm64 when present), commit lag vs main, critical Hot Seat
#    fixes (#9048, #9307, #9331), release-note signing status, and (optionally)
#    downloads & verifies every Mach-O signature inside the macOS zip:
python3 tools/hotseat_release_gate.py audit-release --verify-macos-signature

# 5. Export the executable 8-item Windows x86-64 Civ VI verification checklist
#    and blank machine-readable JSON receipt template:
python3 tools/hotseat_release_gate.py windows-checklist --format markdown
python3 tools/hotseat_release_gate.py windows-checklist --format receipt --out windows-receipt.json

# 6. Validate a filled-in Windows receipt (exits 0 only when all 8 proofs pass):
python3 tools/hotseat_release_gate.py windows-checklist --validate-receipt windows-receipt.json

# 7. Run all checks together as one public-release gate (separating local code &
#    workflow readiness from external operator prerequisites):
python3 tools/hotseat_release_gate.py gate --local-preflight --verify-macos-signature --windows-receipt windows-receipt.json --json
```

#### Operator signing & publish runbook

1. **Install the 6 GitHub Actions secrets** (values entered interactively or
   piped from local files so no secret lands in shell history):

   ```sh
   REPO="$(gh repo view --json nameWithOwner -q .nameWithOwner)"
   base64 -i /path/to/developer-id.p12 | tr -d '\n' | gh secret set APPLE_DEVELOPER_ID_P12 -R "$REPO"
   gh secret set APPLE_DEVELOPER_ID_P12_PASSWORD -R "$REPO"
   gh secret set APPLE_NOTARY_KEY_P8 -R "$REPO" < /path/to/AuthKey_XXXXXXXXXX.p8
   gh secret set APPLE_NOTARY_KEY_ID -R "$REPO"
   gh secret set APPLE_NOTARY_ISSUER_ID -R "$REPO"
   gh secret set WINDOWS_SIGN_COMMAND -R "$REPO"
   python3 tools/hotseat_release_gate.py check-secrets
   ```

2. **Cut a draft first, verify, then publish** (`hotseat-bundle.yml` keeps
   `--prerelease --latest=false` so `releases/latest` stays on the engine
   release for `civvis.ai/download`):

   ```sh
   gh workflow run hotseat-bundle.yml -R "$REPO" -f release=draft
   # After the run turns green, audit the draft (or after publishing):
   python3 tools/hotseat_release_gate.py audit-release --allow-draft --verify-macos-signature
   gh workflow run hotseat-bundle.yml -R "$REPO" -f release=publish
   python3 tools/hotseat_release_gate.py audit-release --verify-macos-signature
   ```

3. **Local bundle preflight & signature checks** (for local builds):

   ```sh
   python3 tools/package_hotseat.py --signing-preflight
   python3 tools/package_hotseat.py --verify-signature /path/to/CIVVIS.app --require-hardened
   # After real Developer ID signing + notarization:
   python3 tools/package_hotseat.py --verify-signature /path/to/CIVVIS.app --require-developer-id --require-hardened --check-notarization
   ```

4. **Record the 8-item Windows x86-64 live-game verification receipt** on a
   Windows x86-64 Civ VI PC (section 2 above, exported by
   `python3 tools/hotseat_release_gate.py windows-checklist`):
   1. `doctor_paths`: `doctor` and `doctor --json` Steam install, `%LOCALAPPDATA%` logs/options, and `Documents\My Games` / OneDrive `Mods` resolution.
   2. `non_admin_mod_install`: non-admin `Program Files (x86)\...\DLC` refusal falling back cleanly to `Documents\My Games\Sid Meier's Civilization VI\Mods\CivvisControl`.
   3. `automation_log_crlf`: Civ VI mod discovery (`"kind":"loaded"` in `Automation.log`), CRLF vs LF recording, and zero offset drift in `events.jsonl`.
   4. `sqlite_attach_orders`: SQLite `ATTACH` (`"attached": true`, `"orders_source": "civvis"`) in default runs folder.
   5. `sqlite_attach_spaces`: SQLite `ATTACH` with `CIVVIS_HOTSEAT_RUNS=C:\Temp\civvis runs`.
   6. `dx11_dx12_detection`: `doctor --json` detecting both DirectX 11 (`CivilizationVI.exe`) and DirectX 12 (`CivilizationVI_DX12.exe`).
   7. `hotseat_turns_and_cover`: native x86-64 Hot Seat game played past Turn 11 with cover, automatic hand-over, and `"applied": true` seat names.
   8. `stop_and_ctrl_c`: clean shutdown via `--stop` and Ctrl-C with Civ VI staying open, workers exiting, and fresh restart without a stale game lock.
   Plus: browser-downloaded signed archive through macOS Gatekeeper and Windows
   SmartScreen, and a human playing through the window by hand.

- An Intel macOS build, if Intel Macs are to be served (`macos-15-intel`).
