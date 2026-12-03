# CIVVIS

On a quest to fix Civ 6 AI.

[Better than Deity AI](https://www.youtube.com/watch?v=HgqxiWQKCqc) that plays by all the same rules as human players.

**Latest: CIVVIS has won on Deity (Lv 8) by five of the six victory types:** Science, Culture, Religious, Diplomatic and Domination. Only Score is left. [Watch the wins](#deity-wins).

**And you can play against it** in your own copy of Civ 6: [get the app and press Play](#play-against-civvisai-agents-in-civ-6).

All for fun. Everything is free, open source, and runs locally. Only ask is don't use AI against other players in multiplayer online.

Design & watch Civ 6 AI simulations yourself at [civvis.ai](https://civvis.ai). Or try the [AI Debugger](https://civvis.ai/debugger) to walk forward and backwards through time to study the AI decision-making and explore alternative paths. The sim debugger is still a WIP.

## Deity wins

Deity is Civ 6's top level: the game's own AI gets its biggest bonuses, and CIVVIS, in a human player's seat, gets none. The first win of each victory type, all at Online speed:

| Victory | Turn | Game | Video |
|---|---:|---|---|
| Science | 206 | Korea, 6 players, Continents | [watch](https://www.youtube.com/watch?v=Gu5cxEIGTuE) |
| Diplomatic | 173 | Greece, 6 players, Continents | [watch](https://www.youtube.com/watch?v=CQQM2uk4AkA) |
| Religious | 167 | Russia, 6 players, Continents | [watch](https://youtu.be/a12Fevo-0DM) |
| Culture | 179 | Greece, 6 players, Continents | [watch](https://youtu.be/uMxb-OPSKy8) |
| Domination | 211 | Gran Colombia, 1 v 1, Pangaea | [watch](https://youtu.be/v60gdJSQfCg) |
| Score | not yet | highest so far is Lv 6 Emperor: Rome, capped at turn 180 | [watch](https://www.youtube.com/watch?v=d6zFjTwR_10) |

Winning once is not winning often. Against five Deity AIs CIVVIS wins about 1 game in 7 right now, a little under the 1 in 6 an even seat would get, so I wouldn't call Deity beat yet.

| Level | Won / played | Rate |
|---|---:|---:|
| Lv 4 Prince | 50 / 50 | 100% |
| Lv 5 King | 36 / 49 | 73% |
| Lv 6 Emperor | 35 / 66 | 53% |
| Lv 7 Immortal | 16 / 63 | 25% |
| Lv 8 Deity | 60 / 441 | 14% |

Benchmark through 2026-12-03, every game since 11-22: 1 CIVVIS agent + 5 Firaxis AI, 6P Continents Online (`python3 tools/live_status.py --since all --tag civvis-t7- --tag civvis-t8-`). The Deity row mixes ordinary games with harder tables that switch Diplomatic victory off, or Diplomatic and Religious both. In one-on-one Domination duels at Deity (Tournament 9) it has won 5 of 55 so far. Current numbers: `python3 tools/live_status.py` and [civvis.ai/tournaments/](https://civvis.ai/tournaments/).

Progress videos go on the YouTube channel [CIVVIS](https://www.youtube.com/@civvis): the [Lv 8 wins playlist](https://www.youtube.com/playlist?list=PLWcKlP8e8iy4) and the [self-play performance demos](https://www.youtube.com/playlist?list=PLPI7k77hCAR4). Video production is all automated; I just stamp the ones that go to the channel. Most videos don't have audio and are simply screen recordings of games with Civ 6 and CIVVIS side-by-side.

<a id="play-against-civvis-in-your-own-civ-6"></a>

## Play against CIVVIS.ai agents in Civ 6

You take the first seat of a Hot Seat game in your own copy of Civ 6, and CIVVIS agents play the other seats. It's brand new, so expect rough edges.

You need Civ 6 from Steam with Gathering Storm. A Mac with Apple silicon is what it's tested on. There is a Windows download too, but nobody has played a game with it yet.

### Mac

1. Get the app. Paste this into Terminal; it puts `CIVVIS.app` in Applications and opens it:

   ```bash
   curl -L https://github.com/MartinHalvorson/CIVVIS/releases/download/hotseat/civvis-hotseat-macos-arm64.zip -o /tmp/civvis.zip && unzip -oq /tmp/civvis.zip -d /Applications && open /Applications/CIVVIS.app
   ```

   Or [download the zip](https://github.com/MartinHalvorson/CIVVIS/releases/download/hotseat/civvis-hotseat-macos-arm64.zip), unzip it, move `CIVVIS.app` to Applications and open it. The app isn't signed with Apple yet, so a copy downloaded in a browser is stopped the first time ("Apple could not verify..."): press **Done**, then **Open Anyway** under System Settings → Privacy & Security.
2. Press **Play**. The first time, the window says macOS needs your permission, because CIVVIS adds its mod inside the Civ 6 app: press **Open System Settings**, switch **CIVVIS** on under App Management, choose **Quit & Reopen**, and press **Play** again.
3. Civ 6 starts and, within a minute, opens its Hot Seat setup page by itself. Pick any map and settings, then **Confirm Settings**.
4. The first row is you. The rows under it are already CIVVIS's, named CIVVIS 1 and up (one for each opponent the map has, up to five). To have the game's own AI in a row instead, switch that row to AI. Then **Start Game**.

If the setup page doesn't open by itself, the CIVVIS window lists the way to do it by hand: **Multiplayer → Hot Seat**, and a player set to **Human** for each seat CIVVIS should play.

Your turns play like single player. A cover hides the screen while CIVVIS takes its turns, and the CIVVIS window says whose turn it is. Under the Play button you pick your opponents: the all-rounder in every seat, the highest rated agent, a mix of specialists, or an agent of your choice for each seat. **Stop CIVVIS**, or closing the window, stops the agents and leaves your game alone. **Remove CIVVIS from Civ VI** takes the mod out again once Civ 6 is closed.

### Windows (not tested with the game yet)

[Download the zip](https://github.com/MartinHalvorson/CIVVIS/releases/download/hotseat/civvis-hotseat-windows-x86_64.zip), unzip it and run `CIVVIS.exe` in the `civvis-hotseat` folder. It isn't signed yet either, so SmartScreen warns the first time: **More info**, then **Run anyway**. Press **Play** and follow steps 3 and 4. CI builds it and runs its self-check, but it has never played a game, so please [say how it went](https://github.com/MartinHalvorson/CIVVIS/issues).

### Good to know

- Steam only, on an Apple silicon Mac or 64-bit Windows. Not Epic, Linux or Intel Macs.
- While the mod is installed, your Civ 6 mod groups are back at their defaults, and a UI mod of yours that replaces one of the same screens won't load.
- From source instead of the download (needs Apple's Command Line Tools and [Rust](https://rustup.rs)): `git clone --depth 1 https://github.com/MartinHalvorson/CIVVIS`, then in that folder `cargo build --release --locked --bin civvis_orders` and `python3 tools/civ6_hotseat.py --manual-lobby --front-lobby`. Start Civ 6 and follow steps 3 and 4. Ctrl-C stops CIVVIS.
- What has and hasn't been tested, and everything else: [the full guide](docs/CIV6_HOTSEAT_RELEASE.md).

## Watch

Quick real-time demos of CIVVIS.ai: a full match in 14 seconds from the single player POV, then a self-play game in 14 seconds that ends in a Phoenicia culture win (4K on YouTube: [single player POV](https://www.youtube.com/watch?v=9c8m87e3rCg&list=PLPI7k77hCAR4), [self-play](https://www.youtube.com/watch?v=2K2mHKYZ9Rg&list=PLPI7k77hCAR4), or click the clip):

[![CIVVIS.ai — a full Civ 6 match from the single player point of view, from a lone settler to an England culture victory on turn 154, then a four-civilization self-play game on a planet world that ends in a Phoenicia culture victory on turn 143](https://github.com/MartinHalvorson/CIVVIS/releases/download/media-exhibition/singleplayer-selfplay.avif)](https://www.youtube.com/watch?v=9c8m87e3rCg&list=PLPI7k77hCAR4)

## Licence and trademarks

CIVVIS's own code and docs are under the [MIT License](LICENSE). Work by others that the repository carries or its programs compile in keeps its own licence, listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md): Stockfish in Wizard Chess is GPL-3.0, for one.

CIVVIS is a fan project, not affiliated with or endorsed by Firaxis Games, 2K or Take-Two Interactive. Sid Meier's Civilization and Civilization VI are their trademarks. You need your own copy of the game to play against it.
