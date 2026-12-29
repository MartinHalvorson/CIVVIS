from pathlib import Path
import os,json,statistics as st
l=Path(os.environ['LAB']);r=(l/'report-intro.md').read_text()
r=r.replace("with the current slots in use", "with exactly as many specialty districts, including foundations, as the host's current capacity")
r=r.replace("On 44 of the 96 occasions at least one offered pair shortened that estimate. Six were at the current origin, and all six selected a qualifying route.", "On 41 of the 96 occasions at least one offered pair shortened that estimate. Five were at the current origin. The seat chose a qualifying route on all five.")
r=r.replace("The others require moving first.","The other 36 require moving first.")
r=r.replace("The [midgame priorities]", """Counting completed districts alone and including cities above capacity would give 44 and six. At turn 119 of `civvis-t12-20261224T205307Z`, Macedon had six citizens, 31 of 33 Food, zero surplus and two allowed slots. The Campus, Commercial Hub and Industrial Zone were already standing. Six Food would have brought back a seventh citizen next turn. The next **free** slot still needed population ten. Going the other way, a foundation can occupy the last current slot before its building is finished.

The [midgame priorities]""")
r=r.replace('All six finishers','All six seats that reached Feudalism')
r=r.replace('The [competitive opening guide', "Herson's [competitive opening guide")
r=r.replace("The tests below use matched maps to measure their effects.", "The tests below use matched maps. Only a live head-to-head experiment could measure the change to the live ledger.")
r+="""
## Housing, amenities and the research queue

Take the first board of each turn from 50 through 140 while the seven Science seats were still playing. Of 3,650 city observations, 15.7% had a negative happiness yield modifier and 5.0% a positive one. In 41.7% there were fewer than two units of Housing to spare. A city can have several constraints at once. A Food route valuation has to check all of them. A city appears once per turn in these counts, so larger empires and longer games contribute more.

For the seats that reached Education, these are the first turns with the technology or **completed** building or district. A dash means it never appeared during the recording. The names and start times identify the games in the earlier table.

| Run ending | Education | University | Industrialization | Chemistry | Lab | Rocketry | Spaceport |
|---|---:|---:|---:|---:|---:|---:|---:|
"""
for a in json.load(open(l/'science-finish.json')):
 if a['education']:
  r+='| `'+a['tag'][-10:]+'` | '+' | '.join(str(a[z] or '—') for z in ['education','university','industrialization','chemistry','research_lab','rocketry','spaceport'])+' |\n'
r+="""
Herson's [discussion of midgame development](https://www.youtubesummary.com/summary/z2IctrOY0sU) prompted a test of whether moving Chemistry up would unlock Research Labs sooner. Replay each first board without current research from Education until Chemistry, Rocketry or the end of turn 160, whichever comes first. Use only that board and earlier events, without reusing planner state between samples. Adding `chemistry-before-the-rocket` changed **none of 158** research orders. The existing Science plan can already take Chemistry after Industrialization and a University. Other priorities also act earlier. Fresh proposals repeat until the recording changes, so the 158 decisions are neither independent games nor 158 technologies actually completed.

The Machinery priority for standing Archers illustrates why an early research choice needs a check against the board. On turn 70 of `civvis-20261224T012700Z`, a Diplomatic seat had two Archers and Engineering. The host listed Iron Working as another prerequisite and marked Machinery unavailable. The old AI took Iron Working for the two-Archer exception that assumes Machinery is one step away. The correction checks the actual list of requirements and the host's answer. The normal case with three Archers can still pursue a multi-step upgrade.
"""
(l/'intro.md').write_text(r)
