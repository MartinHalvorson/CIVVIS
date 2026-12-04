# CIVVIS

On a quest to fix Civ 6 AI.

**Latest: CIVVIS has won on Deity (Lv 8) on all six victory types:** Science, Culture, Religious, Diplomatic, Domination (2P), and score (2P). [Lv 8 Wins Playlist](#deity-wins).

[Playable today](#battle-civvis-ai-in-civ-6)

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
| Score | 250 | Sumeria, 1 v 1, Pangaea: ahead on score at the turn limit | [watch](https://youtu.be/pnwhpIOEkrQ) |

Winning once is not winning often. Against five Deity AIs CIVVIS wins about 1 game in 7 right now, a little under the 1 in 6 an even seat would get, so I wouldn't call Deity beat yet.

| Level | Won / played | Rate |
|---|---:|---:|
| Lv 4 Prince | 50 / 50 | 100% |
| Lv 5 King | 36 / 49 | 73% |
| Lv 6 Emperor | 35 / 66 | 53% |
| Lv 7 Immortal | 16 / 63 | 25% |
| Lv 8 Deity | 60 / 441 | 14% |

Benchmark through 2026-12-03, every game since 11-22: 1 CIVVIS agent + 5 Firaxis AI, 6P Continents Online (`python3 tools/live_status.py --since all --tag civvis-t7- --tag civvis-t8-`). The Deity row mixes ordinary games with harder tables that switch Diplomatic victory off, or Diplomatic and Religious both. In one-on-one duels at Deity (Tournament 9) it has won 8 of 119 so far: seven by Domination and one on Score. Current numbers: `python3 tools/live_status.py` and [civvis.ai/tournaments/](https://civvis.ai/tournaments/).

Progress videos go on the YouTube channel [CIVVIS](https://www.youtube.com/@civvis): the [Lv 8 wins playlist](https://www.youtube.com/playlist?list=PLWcKlP8e8iy4) and the [self-play performance demos](https://www.youtube.com/playlist?list=PLPI7k77hCAR4). Video production is all automated; I just stamp the ones that go to the channel. Most videos don't have audio and are simply screen recordings of games with Civ 6 and CIVVIS side-by-side.

<a id="play-against-civvis-in-your-own-civ-6"></a>
<a id="play-against-civvisai-agents-in-civ-6"></a>

## Battle CIVVIS AI in Civ 6

You take the first seat of a Hot Seat game in your own copy of Civ 6, and CIVVIS agents play the other seats. It's brand new, so expect rough edges.

**Setup steps for Windows, Mac and Linux: [civvis.ai/battle-civvis-ai-in-civ-6](https://civvis.ai/battle-civvis-ai-in-civ-6/).** Get Civ 6 on Steam, download CIVVIS, press Play: CIVVIS adds its mod to the game by itself. Mac is the tested path (the download has played real games there, and since 2026-12-04 it asks for no permission); the Windows download is built and self-checked but has not been played with the game yet. That page is where the setup steps are kept; this README doesn't repeat them.

Until the front page of civvis.ai is next updated, the same page is at [civvis.ai/test/battle-civvis-ai-in-civ-6](https://civvis.ai/test/battle-civvis-ai-in-civ-6/).

The downloads are on the [`hotseat` release](https://github.com/MartinHalvorson/CIVVIS/releases/tag/hotseat). What has and hasn't been tested, and how it works: [the full guide](docs/CIV6_HOTSEAT_RELEASE.md).

## Watch

Quick real-time demos of CIVVIS.ai: a full match in 14 seconds from the single player POV, then a self-play game in 14 seconds that ends in a Phoenicia culture win (4K on YouTube: [single player POV](https://www.youtube.com/watch?v=9c8m87e3rCg&list=PLPI7k77hCAR4), [self-play](https://www.youtube.com/watch?v=2K2mHKYZ9Rg&list=PLPI7k77hCAR4), or click the clip):

[![CIVVIS.ai — a full Civ 6 match from the single player point of view, from a lone settler to an England culture victory on turn 154, then a four-civilization self-play game on a planet world that ends in a Phoenicia culture victory on turn 143](https://github.com/MartinHalvorson/CIVVIS/releases/download/media-exhibition/singleplayer-selfplay.avif)](https://www.youtube.com/watch?v=9c8m87e3rCg&list=PLPI7k77hCAR4)

## Licence and trademarks

CIVVIS's own code and docs are under the [MIT License](LICENSE). Work by others that the repository carries or its programs compile in keeps its own licence, listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md): Stockfish in Wizard Chess is GPL-3.0, for one.

CIVVIS is a fan project, not affiliated with or endorsed by Firaxis Games, 2K or Take-Two Interactive. Sid Meier's Civilization and Civilization VI are their trademarks. You need your own copy of the game to play against it.
