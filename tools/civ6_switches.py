"""The opt-in switches of a live game, one row each.

A switch is off unless a game asks for it. Its row makes every place it shows:

- `civ6_play.py --wc-join-cast` (`add_flags`);
- `cfg.WcJoinCast`, which the mod reads (`config`) and the run's summary
  repeats under `mod_arms`, so games with and without it can be told apart;
- `civ6_civvis_climb.py --wc-join-cast` / `--no-wc-join-cast`
  (`add_policy_flags`) and, with neither, `CIVVIS_WC_JOIN_CAST` in the
  environment, the host's policy file or `deploy/live-policy.txt` (`settle`);
- the word the climb hands to `civ6_play.py` (`words`).

A new switch is a row here, and in the mod its `cfg.<key>` and the line of the
`loaded` event that says how the game was played.
"""

from __future__ import annotations

import argparse
import typing


class Switch(typing.NamedTuple):
    name: str       # wc_join_cast: the parsed argument, and the mod's `loaded` field
    key: str        # WcJoinCast: the mod's configuration
    does: str       # what a game with it does
    otherwise: str  # what a game without it does

    @property
    def flag(self) -> str:
        return "--" + self.name.replace("_", "-")

    @property
    def policy_key(self) -> str:
        return "CIVVIS_" + self.name.upper()


#: In the order the climb passes them.
SWITCHES = (
    # `CivvisTrade.askDeferred`. The lost counters behind every hung rival turn
    # after a refused proposal were queued during the statement that opened the
    # session; whether asking from the tick saves the rival's counter (the hang
    # behind every `counter_not_sent`) is what turning it on measures.
    Switch("deal_ask_on_tick", "DealAskOnTick",
           "put a peace or alliance question on the next tick, not inside the "
           "statement that opened its session",
           "ask inside the opening statement"),
    # `CivvisTrade.onHoldExpired`. All nine hung rival turns after a
    # `counter_not_sent` close on 2026-11-15..16 followed a bare close of that
    # screen; whether declining instead releases the rival's pending counter is
    # what turning it on measures (ledger: `closed` `why=rejected_working_deal`).
    Switch("deal_counter_refuse", "DealCounterRefuse",
           "decline a refused peace or alliance ask left on the deal screen with "
           "REJECTED when its counter hold runs out, and let the game close the session",
           "close an expired counter wait as before"),
    # `CivvisTrade.cityPriceStart`: "what would you give me for this?" with a
    # city of ours on the table, never accepted. In 34 live Deity games of
    # December 2026 97 cities fell to an enemy after turn 60, and at over nine
    # in ten of them a rival at peace with us could have been asked; what one
    # is worth to it is on no ledger (`city_price_quote`).
    Switch("city_price_ask", "CityPriceAsk",
           "ask the rivals at peace with us what they would give for a city of ours, "
           "write the answer down and sell nothing",
           "never ask"),
    # `CivvisTrade.luxuryQuote`. The rival's own price is proposed back once, as
    # a Great Work or Open Borders quote is: 58 Lv 8 games on 2026-11-19 walked
    # away from 140 such answers inside our ceiling (ledger: `deal_quote_wait`
    # then `deal_closed` with a `RESOURCES:` want).
    Switch("luxury_quote_proposals", "LuxuryQuoteProposals",
           "take the rival's own price for a luxury it refused at ours, when that "
           "is inside our ceiling",
           "walk away from a priced luxury refusal as before"),
    # `CivvisTrade.withdraw`: REJECTED, the open session closed, the working
    # deal cleared. All three `session_closed` asks of 2026-11-20 04:00-08:20Z
    # hung that rival's turn (ledger: `unanswered_withdraw` with
    # `before`/`after`, then no `ai_phase_stall`).
    Switch("unanswered_proposal_withdraw", "UnansweredProposalWithdraw",
           "withdraw an ask whose session closed unanswered before the turn ends, "
           "when its turn hold releases",
           "end the turn after an unanswered ask's hold as before"),
    # `CivvisDvJoinWinner`. Who takes the +2 is read from each rival's Favor
    # spent this session (GetFavorEnteringCongress - GetFavor), recorded either
    # way as `wc_ballot_context.dv_prediction`. On 92 live Deity games of
    # 2026-11-19/20 a rival took option A on its own votes in about half the
    # sessions while we cast a token B or lost a claim, and 26 losses ended at
    # 17-19 points. The ballots read `join` or `outbid` as their
    # `diplomatic_resolution_mode`.
    Switch("dv_join_winner", "DvJoinWinner",
           "on the Diplomatic Victory resolution, vote A on the rival predicted to "
           "take the +2 when our bank cannot outvote it",
           "cast the Diplomatic Victory ballot as before"),
    # `CivvisWcJoinPlurality`: the free vote with the top self-voter when our
    # claim is smaller than its block, the spend-weighted government, the last
    # winning yield. On 746 regular resolutions of 55 live Deity games of
    # 2026-11-19/20 our vote matched the winner on 512, and the rivals' own
    # blocks carried 222 of the 234 misses. Recorded either way as
    # `wc_ballot_context.wc_prediction` (`would` unarmed, `choice` armed).
    Switch("wc_join_plurality", "WcJoinPlurality",
           "on the Migration Treaty, World Ideology and Mercenary Companies "
           "resolutions, vote with the block predicted to carry them",
           "cast those resolutions as before"),
    # `CivvisWcJoinCast`: same outcome, fewest of our votes, for the point a
    # matching vote earns. The review already shows the rivals' votes at our
    # ballot (equal to the settled ones on 69 of 69 Diplomatic Victory sessions
    # of 2026-12-04/05), yet on live six-player Deity games with the Diplomatic
    # victory on our vote matched Luxury 1 of 23, Trade Treaty 5 of 13 and
    # Patronage 5 of 13, about 4 points a game, the median a loss ended short of
    # twenty. Recorded either way as `wc_ballot_context.wc_cast_join` (`would`
    # unarmed, `choice` armed).
    Switch("wc_join_cast", "WcJoinCast",
           "on every regular resolution, move our vote onto the option and target "
           "the rivals' cast votes already carry",
           "cast the regular resolutions as before"),
    # `CivvisWcJoinCast` with `dv`; its +/-2 is left where it goes. On live
    # Deity games of 2026-12-02..05, 12 of 49 Diplomatic Victory votes missed
    # the result (free B votes on a rival while A carried another, brace votes,
    # lost claims of 8-12 bought votes); replayed, matched 37 -> 41 and 21
    # bought votes back. Recorded as `wc_cast_join` with `dv`, the mode
    # "cast_join".
    Switch("dv_join_cast", "DvJoinCast",
           "the Diplomatic Victory resolution moves our vote onto the option and "
           "target the rivals' cast votes already carry",
           "cast the Diplomatic Victory resolution as before"),
    # `CivvisWcJoinCast`, `carry`. On live Deity games of 2026-12-02..05 our
    # target tied for the most votes 123 times and the host picked it 61; the
    # second vote (4-10 Favor) wins it outright. Recorded as `wc_cast_join`
    # (`carry`, `carry_price`).
    Switch("wc_carry_tie", "WcCarryTie",
           "a regular resolution our own target ties for the most votes buys the "
           "one vote that carries it",
           "leave target ties to the host"),
    # `CivvisWcJoinCast`, `offer`. It takes what the join and the tie rules
    # leave: a target the rivals carry that we have not met, a tie we are one
    # of, and an option tie. Recorded as `wc_cast_join` (`offer`,
    # `offer_option`, `offer_target`, `offer_votes`, `offer_price`).
    Switch("wc_carry_offered", "WcCarryOffered",
           "a regular resolution our vote would miss buys the fewest votes that "
           "carry a target the ballot offers",
           "leave a missed resolution missed"),
    # `CivvisCongressJoin.choose`. Without it only a Diplomatic seat or a
    # Congress racer joins them all, and the armed
    # `racer-seat-claims-the-competition` has no competition to act on.
    # Recorded as `wc_join_vote` (`votes`, `skipped`).
    Switch("wc_join_competitions", "WcJoinCompetitions",
           "a Science, Culture or Religious seat votes itself into every scored "
           "competition while the Diplomatic victory is on, and any other seat into "
           "the Aid Requests",
           "join only the lane's own competitions"),
    # `CivvisWcJoinCast` with `dv`, `claim`. On live Deity games of
    # 2026-12-02..05, three of 24 sessions without a claim had it in the bank by
    # the cast votes (two "brace" votes, one "redirect"; +9 points), and the won
    # claims bought 316 Favor more than the cast votes needed. Recorded as
    # `wc_cast_join` (`claim`, `claim_votes`, `claim_price`), the mode
    # "cast_claim".
    Switch("dv_claim_cast", "DvClaimCast",
           "the Diplomatic Victory resolution claims option A on us with the fewest "
           "votes the rivals' cast votes leave winning, when the bank pays it",
           "cast the Diplomatic Victory claim as before"),
    # `CivvisWcJoinCast`, `edge`: 5 taken from the rival's class or given to
    # ours. In the T11 Deity duels (won by war; 1 of 20) the rival's one vote is
    # A on its own main class and the ballot's free vote went to A on Recon.
    # Recorded as `wc_cast_join` (`edge`, `edge_threat`, `edge_top`,
    # `edge_votes`, `edge_price`).
    Switch("wc_military_edge", "WcMilitaryEdge",
           "in a two-major game, Military Advisory votes B on the rival's own class "
           "(or A on ours) with the votes that carry it",
           "cast Military Advisory as before"),
)


def add_flags(parser: argparse.ArgumentParser) -> None:
    """`civ6_play.py`'s: each turns its switch on."""
    for switch in SWITCHES:
        parser.add_argument(switch.flag, dest=switch.name, action="store_true",
                            help=f"{switch.does} (opt-in)")


def add_policy_flags(parser: argparse.ArgumentParser) -> None:
    """The climb's: on, off, or left to the policy (`None`, for `settle`)."""
    for switch in SWITCHES:
        parser.add_argument(switch.flag, dest=switch.name, action="store_const", const=True, default=None,
                            help=f"forwarded to civ6_play.py: {switch.does} "
                                 f"(default: {switch.policy_key}, else off)")
        parser.add_argument("--no" + switch.flag[1:], dest=switch.name, action="store_const", const=False,
                            help=f"{switch.otherwise}, whatever the policy says")


def settle(args: argparse.Namespace, policy: typing.Callable[[str, bool | None], bool]) -> None:
    """Decide every switch of the next game: `policy` is given its key and what
    the command line asked for."""
    for switch in SWITCHES:
        setattr(args, switch.name, policy(switch.policy_key, getattr(args, switch.name)))


def words(args: argparse.Namespace) -> list[str]:
    """The flags `civ6_play.py` is started with for the switches that are on."""
    return [switch.flag for switch in SWITCHES if getattr(args, switch.name, False)]


def config(args: argparse.Namespace) -> dict[str, bool]:
    """Every switch as the mod reads it, off ones included."""
    return {switch.key: bool(getattr(args, switch.name, False)) for switch in SWITCHES}
