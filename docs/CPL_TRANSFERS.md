# Transfer rules in CPL practice

For major players on teams in the simulator’s `CplPractice` profile, a
trade may never include a city or a captured spy. A relic becomes tradable
on turn 20. These checks apply to gifts, exchanges and peace terms, in
both directions. The [terms check](../src/game/city_capture/league.rs)
runs when generating prices and when processing orders. It checks
acceptance again, including a proposal already waiting in a save.
Players can still reject that proposal.

The AI uses an additional precaution in CPL practice and in simultaneous
BBG team games. It negotiates in lump sums because it cannot guarantee
future solvency. Direct orders still use the ordinary affordability checks
for recurring Gold. A direct order in a regular BBG game also retains the
ordinary choice of goods.

The [tests](../src/game/city_capture/league/cash_tests.rs) include a
simultaneous plan that submits a captive exchange to the game without
first asking the planner to validate it.

The [Premier rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
and [CPL exploit rules](https://cpl.gg/rules/exploits/) govern league
play. The simulator has no authority over trades between Firaxis AI
players. The [private match reviewer](CPL_CONDUCT.md) checks those
transactions in the host’s log and flags them for review.
