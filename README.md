# [CIVVIS.ai](https://www.civvis.ai/) (CIV VI Simulator)

On a sidequest to fix Civ 6 AI!

All for fun. Playable [state-of-the-art Civ 6 AI Steam mod](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201) is out now. Everything from me is free, open source, and runs locally.

I'm going to try to keep this README in my words. Everything else (source code, civvis.ai website, steam mod page, etc) is liberally vibecoded, thanks to Gemini, Claude & Codex. Apologies for any mistakes. Trying to move fast, but will cleanup and fix things where I can.

The Civilization Players League (CPL) is CIVVIS's source of truth for competitive Civ 6 rules, mods and tournament conventions. [See how CIVVIS compares with CPL](docs/COMPETITIVE.md).

The intent is for CIVVIS no-cheat AI to play under all the same rules, constraints, and with the same information that a human player would have. There's a lot here and if you find any mistakes or anything questionable that you would like for me to investigate further please let me know! The swarm and I are usually pretty good about cleaning things up quickly. Less good about comms.

Please don't try to use AI or cheats against other players in multiplayer online without consent. Trying to keep the game fun, and hopefully make it even more fun with fixed AI!

## Civ AI Highlights

~12/27/26 - CIVVIS.ai beat RHAI v5.222 (beta) 9-1 in a 10 game Series 3 after giving the RHAI mod Lv 6 (Emperor) handicaps. Details and Videos on YouTube under [Series 3](https://www.youtube.com/watch?v=Dd-lc8FsDm8&list=PLFgHzFIVy5gw&index=7)

~12/25/26 - CIVVIS.ai beat RHAI v5.222 (beta) 10-0 in a 10 game Series 2 on equal footing (both mods competing at Lv 4 Prince, no handicaps). Details and Videos on YouTube under [Series 2](https://www.youtube.com/watch?v=RYNqz1fOMP4&list=PLFgHzFIVy5gw&index=17). RHAI's work was the next best AI mod I could find, but if I am missing anything please lmk.

~11/30/26 - CIVVIS.ai has won on Deity (Lv 8) across all six victory types ([Lv 8 Wins Playlist](https://www.youtube.com/playlist?list=PLWcKlP8e8iy4) — 6P Continents Online for Science, Culture, Religion, and Diplomacy; 2P Pangaea Online for Domination and Score).

11/5/26 - [First Lv 8 win](https://www.youtube.com/watch?v=Gu5cxEIGTuE&list=PLWcKlP8e8iy4&index=37)

8/25/26 - [First Lv 4 win](https://www.youtube.com/watch?v=-ft0Ah99J1g&list=PLecirlzIUSSo&index=6) (Lv 4 is the highest no-cheat AI the original Firaxis Civ 6 has)

8/16/26 - [First Lv 1 win](https://www.youtube.com/watch?v=0RSjsQb9A4I&list=PLecirlzIUSSo&index=3)

7/21/26 - Day 1, First commit

[Settings for each series](docs/SERIES.md)

My intent is for live ratings, benchmark rates, and milestones to be updated continuously on [ELO Rankings](https://civvis.ai/charts/elo-rankings/), [Win Analytics](https://civvis.ai/charts/win-analytics/), and [Project Chronology](https://civvis.ai/charts/project-chronology/), though this does oftentimes have mistakes.

<a id="play-against-civvis-in-your-own-civ-6"></a>
<a id="play-against-civvisai-agents-in-civ-6"></a>

## Battle CIVVIS AI yourself in Civ 6

**12/28/26 - v15 of the Steam mod is released. I'd recommend subscribing and playing against this as the best and simplest option.**

There are two setup paths. Either should work. In both paths, you need your own copy of the original Civ 6 with Gathering Storm (to support the original team).

Recommended Setup Path: [**Steam mod: "CIVVIS AI fix"**](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201) Available on Steam. Setup is the standard Steam mod setup: Go subscribe to the mod and I think things should just work after that. This has CIVVIS play in a Firaxis Civ 6 "AI seat".

Alternative Setup Path: **Desktop Hot Seat** runs the full CIVVIS engine and uses computer-control-like Lua scripting to control a "Human seat". Follow the [Windows](https://civvis.ai/battle-civvis-ai-in-civ-6/#windows) or [Mac](https://civvis.ai/battle-civvis-ai-in-civ-6/#mac) instructions to set up a game against CIVVIS agents (1 command and ~1 minute). [Here's](https://www.youtube.com/watch?v=gv5xTUIISX4) a 1 minute video showcasing the Mac install. (I have tested both Windows and Mac, but I obviously haven't tested this on every combination of hardware and software yet so there may be bugs :) I am also continue to work on the code and may break things that once worked :( Today's LLMs can probably work through any bugs you encounter but please let me know of anything I can help clean up by opening an issue.)

## CIVVIS (CIV VI Simulator)

Watch & design Civ 6 AI simulations yourself at [civvis.ai](https://civvis.ai).

Or try the [AI Debugger](https://civvis.ai/debugger) to walk forward and backwards through time, study the AI decision-making and explore alternative paths.

Additionally, the site has some thought exercises / minigames to play around with to explore some of the new possibilities unlocked by faster and stronger Civ AI.

## License and trademarks

CIVVIS's own code and docs are under the [MIT License](LICENSE). Work by others that the repository carries or its programs compile in keeps its own license, listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). CIVVIS is a fan project, not affiliated with or endorsed by Firaxis Games, 2K or Take-Two Interactive. Sid Meier's Civilization and Civilization VI are their trademarks. You need your own copy of the game to play against it.
