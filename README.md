# [CIVVIS.ai](https://www.civvis.ai/) (CIV VI Simulator)

On a quest to fix Civ 6 AI

All for fun. Everything is free, open source, and runs locally. Only ask is that you don't use AI against other players in multiplayer online.

CIVVIS has won on Deity (Lv 8) across all six victory types ([Lv 8 Wins Playlist](https://www.youtube.com/playlist?list=PLWcKlP8e8iy4) — 6P Continents Online for Science, Culture, Religion, and Diplomacy; 2P Pangaea Online for Domination and Score). Live ratings, benchmark rates, and milestones are updated continuously on [ELO Rankings](https://civvis.ai/charts/elo-rankings/), [Win Analytics](https://civvis.ai/charts/win-analytics/), and [Project Chronology](https://civvis.ai/charts/project-chronology/).

<a id="play-against-civvis-in-your-own-civ-6"></a>
<a id="play-against-civvisai-agents-in-civ-6"></a>

## Battle CIVVIS AI in Civ 6

[**CIVVIS AI fix on the Steam Workshop**](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201) ([docs](docs/CIV6_WORKSHOP.md)) packages five
CIVVIS strategies as normal single-player computer opponents inside Civ VI (public beta).

**The CIVVIS app** runs the full CIVVIS engine beside Civ 6 and plays every turn itself. It needs the Steam version of the game, on 64-bit Windows or an Apple silicon Mac (M1 or later). Choose **Single Player** to have it play your computer opponents in a normal game, or play against it in **Hot Seat**. It has played whole games on a Mac. Windows support is newer: the longest game so far ran to turn 57.

It's not a polished process yet but roughly:
1. Buy or make sure you already own Civ 6 with Gathering Storm (to support the original team).
2. Follow the [Windows](https://civvis.ai/battle-civvis-ai-in-civ-6/#windows) or [Mac](https://civvis.ai/battle-civvis-ai-in-civ-6/#mac) instructions to set up a game against CIVVIS agents (1 command and ~1 minute).

[Here's](https://www.youtube.com/watch?v=gv5xTUIISX4) a 1 minute video showcasing the Mac install.

At present, it's probably the most fun for Lv 7 Immortal players.

(I haven't tested this on every combination of hardware and software yet so there may be bugs :) Today's LLMs can probably work through any bugs you encounter but please let me know of anything I can help clean up by opening an issue.)

## CIVVIS (CIV VI Simulator)

Watch & design Civ 6 AI simulations yourself at [civvis.ai](https://civvis.ai).

Or try the [AI Debugger](https://civvis.ai/debugger) to walk forward and backwards through time, study the AI decision-making and explore alternative paths.

Additionally, the site has some thought exercises / minigames to play around with to explore some of the new possibilities unlocked by faster and stronger Civ AI.

## Get the code

A plain `git clone` also downloads the log of every game CIVVIS has played, about 40 GB. [These steps](https://civvis.ai/download/#build) get the code alone, about 80 MB, and build it.

## License and trademarks

CIVVIS's own code and docs are under the [MIT License](LICENSE). Work by others that the repository carries or its programs compile in keeps its own license, listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). CIVVIS is a fan project, not affiliated with or endorsed by Firaxis Games, 2K or Take-Two Interactive. Sid Meier's Civilization and Civilization VI are their trademarks. You need your own copy of the game to play against it.
