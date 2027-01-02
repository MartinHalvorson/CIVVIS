"""The opt-in switches of a live game, one row each.

A switch is off unless a game asks for it. Its row makes every place it shows:

- `civ6_play.py --wc-join-competitions` (`add_flags`);
- `cfg.WcJoinCompetitions`, which the mod reads (`config`) and the run's summary
  repeats under `mod_arms`, so games with and without it can be told apart;
- `civ6_civvis_climb.py --wc-join-competitions` / `--no-wc-join-competitions`
  (`add_policy_flags`) and, with neither, `CIVVIS_WC_JOIN_COMPETITIONS` in the
  environment, the host's policy file or `deploy/live-policy.txt` (`settle`);
- the word the climb hands to `civ6_play.py` (`words`).

A new switch is a row here, and in the mod its `cfg.<key>` and the line of the
`loaded` event that says how the game was played.
"""

from __future__ import annotations

import argparse
import typing


class Switch(typing.NamedTuple):
    name: str       # wc_join_competitions: the parsed argument, and the mod's `loaded` field
    key: str        # WcJoinCompetitions: the mod's configuration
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
    # `CivvisCongressJoin.choose`. Without it only a Diplomatic seat or a
    # Congress racer joins them all, and the armed
    # `racer-seat-claims-the-competition` has no competition to act on.
    # Recorded as `wc_join_vote` (`votes`, `skipped`).
    Switch("wc_join_competitions", "WcJoinCompetitions",
           "a Science, Culture or Religious seat votes itself into every scored "
           "competition while the Diplomatic victory is on, and any other seat into "
           "the Aid Requests",
           "join only the lane's own competitions"),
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
