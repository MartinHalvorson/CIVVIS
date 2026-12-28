# Reyna under Better Balanced Game

The Merchant takes four turns to establish. Land Acquisition accelerates
border growth by 20% and grants four Gold for every foreign Trade Route
ending in or passing through her city. Harbormaster doubles Commercial Hub
and Harbor adjacency and adds a route slot if both the Market and Lighthouse
work there. Forestry Management pays two Gold on each Breathtaking tile or
tile with an unimproved feature, once even when both are true. It retains
the bonus to adjacent Appeal.

Either title opens Tax Collector, which adds two Gold per citizen and one
route slot while established. Both final titles require Tax Collector.

* Foreign Exchange replaces Renewable Subsidizer. Each foreign route counted
  for Land Acquisition adds one Science and one Culture, rising to two each
  when the player learns Economics.
* Contractor keeps Gold district purchases. It halves modeled building and
  support unit purchase costs. Both league databases attach one modifier
  per support unit, including the Jahazi in Premier. The checks compare
  their exact sets before projecting a common discount.

The installed description names Gold. The resolved cost effects have no
currency argument. The model applies the discount to otherwise legal
purchases, following the existing handling of these effects. Treatment of
eligible Faith purchases needs confirmation on a live board. Reported host
prices, refusals and route capacity always take precedence.

See the [projection](../tools/civ6_bbg_reyna.py),
[host checks](../tools/test_civ6_cpl_reyna.py) and
[city tests](../src/game/governor_runtime_tests/reyna.rs).
