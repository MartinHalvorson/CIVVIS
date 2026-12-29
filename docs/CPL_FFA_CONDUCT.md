# Military Emergencies in private FFA practice

The [CPL exploit rules](https://cpl.gg/rules/exploits/) prohibit calling
a Military Emergency. If a computer calls one, players must vote against
it. The same page prohibits third-party tools. Use these simulator checks
for private practice. They do not grant permission to enter a lobby.

The simulator applies this restriction when the
[FFA profile](CPL_FFA_MARKET.md) is selected. Test a game with
`duel_trades` set to `cpl-ffa`. A capture can still create a request.
Every seat should see the following behavior.

* The Military Emergency is absent from the menu to call a Special Session.
  Sending the same call directly fails without spending Diplomatic Favor.
* If another controller already called it, an eligible voter can oppose
  it. A vote in favor fails even after a save and reload. Both the basic
  and advanced controllers choose opposition on this ballot.
* A Military Aid Request is a separate kind. It and a disaster Aid Request
  keep their usual eligibility. Religious, Nuclear, Betrayal and City-State
  Emergencies also keep their existing votes.

In a practice replay, inspect the request kind, caller, submitted ballot
and recorded vote. A missing recorded vote is not evidence of opposition.
For an agreed exhibition, check the event's rules, time controls, permitted
controllers and game settings before play. Record unstacking decisions
and contested moves for review. This check cannot establish compliance
with turn timing or all restrictions on sequences of actions.
