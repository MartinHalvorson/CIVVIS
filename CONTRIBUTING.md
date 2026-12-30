# Contributing

I'm going to hold off on accepting direct code contributions from others right now. There's an elevated risk from outside code and it's not that hard for me to whip things up with today's LLMs. Particularly with this code running on other people's machines, I'll probably keep it this way. Everything is open source. Feel free to clone or fork this repo. Maybe in the future this will change.

If you have ideas, I'd love to hear them! No promises but I'll try my best. Maybe just open an issue and the swarm and/or I will take a look.

The Acknowledgements list below attempts to recognize the contributions from others to CIVVIS, mostly from reported issues or specific bugs, though I've received valuable non-technical feedback too. Please know I very much appreciate all the contributions of others, recognized or not. I try to roughly rank the contributors — I don't personally want to be the arbitrator of the ranking so I pass that duty off to the AI. If your name & contributions are missing or you wish for your name to be changed or taken off, open an [issue](https://civvis.ai/github/issues) or use the [report form](https://civvis.ai/home/?kind=issue#report) which needs no account.

\- MH

## Acknowledgements

(Everything below here was analyzed, written & managed by AI. I will review things too semi-frequently.)

These reports from people outside the project led to changes:

| Who | What they reported | What changed |
|---|---|---|
| [phulin](https://github.com/phulin) | Five lists, 207 points in all, where the simulator's rules differed from Gathering Storm, each with the rule and the code concerned: [#9962](https://civvis.ai/github/issues/9962), [#10727](https://civvis.ai/github/issues/10727), [#10766](https://civvis.ai/github/issues/10766), [#11321](https://civvis.ai/github/issues/11321), [#12155](https://civvis.ai/github/issues/12155) | Nearly all held up against the installed game and recorded games, and are fixed. They cover Loyalty, Barbarians, religion, Tourism, combat, city-states, Free Cities, disasters and map generation. The issues link to the changes. |
| [phulin](https://github.com/phulin) | Civ VI's own AI priced trades for CIVVIS rivals, and would sell 20 Diplomatic Favor for 1 Gold. The report came with a design for the fix: [#10725](https://civvis.ai/github/issues/10725) | CIVVIS rivals judge trades by their own prices, on the trade screen and in Quick Deals ([#10771](https://civvis.ai/github/pull/10771), [#11455](https://civvis.ai/github/pull/11455), [#11755](https://civvis.ai/github/pull/11755)). |
| Smeagol136, on Steam | In Single Player, rivals' yields and discovery sounds leaked out between turns, and turns were slow: [End-turn odd behaviour](https://steamcommunity.com/workshop/filedetails/discussion/3859997201/341875186464825074/) | Version 14 of the mod keeps them private ([#11995](https://civvis.ai/github/pull/11995)). Version 15 improves slow turns ([#12004](https://civvis.ai/github/pull/12004)). [Shorter map reads and fewer player switches](https://civvis.ai/github/pull/12872). |
| Moniker, on Steam | The interface flickered as the turn passed from rival to rival: [same discussion](https://steamcommunity.com/workshop/filedetails/discussion/3859997201/341875186464825074/) | **Hide HUD between turns** in Advanced Setup ([#12386](https://civvis.ai/github/pull/12386)). Added after version 15. [Fewer map redraws while waiting](https://civvis.ai/github/pull/12872). |
| A visitor to civvis.ai, unnamed | A waiting screen covered the empire while rivals played: [#11799](https://civvis.ai/github/issues/11799) | Since version 14 you can look around while rivals plan ([#11995](https://civvis.ai/github/pull/11995)). |
| A visitor to civvis.ai, unnamed | Leaders and civilizations should have abilities: [#5303](https://civvis.ai/github/issues/5303) | They had them, but the site did not say so while you watched. A civilization's window now does ([#9781](https://civvis.ai/github/pull/9781)). |

CIVVIS also stands on other people's software and data, listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
