# Confirm a set of policy cards in FFA practice

Each major player in a [simulated CPL free-for-all](CPL_FFA.md) can
confirm one full set of cards per simultaneous turn. This applies to
every player in the field. The host checks the submitted orders on the
board that exists when that seat acts.

In the installed game, `Base/Assets/UI/Screens/GovernmentScreen.lua`
checks `PolicyChangeMade()` before allowing an edit (lines 842–851).
Once a change is made, it hides Confirm and Unlock (lines 1383–1402).
With any slot empty, Confirm stays disabled. The final request sends
all removals and additions together (lines 1559–1570). The separate
government change has its own check at lines 859–870. The Gathering
Storm government screen includes these callbacks.

## Read a submission

* A consecutive sequence of card edits is a single request. An intervening
  order, including a purchase, separates two requests. Only the first
  successful change can affect play. A government switch is a separate
  action and can precede the new cards.
* Each edit still occupies its own input. If the turn limit leaves a
  request with an empty slot, the whole request fails. The host also
  rejects a request if any card is unavailable, the hand is unchanged
  or the player cannot pay the [unlock price](FIDELITY.md#changing-policy-cards-between-civics-costs-gold-2026-12-24).
  The old cards, Gold and change clock stay intact.
* Each submitted edit retains its own index. Check `committed_by_kind`
  for the measured seat. Check `decisions` to see which cards took effect.
  A rejected request leaves its edits in the submitted counts and out of
  the game log. Ordinary orders still face their own legality checks.

The one-confirmation limit is conservative. The screen cannot tell us
whether an exceptional event can reset the native flag in the middle of
a turn. This simulation does not change the native controller. For the
separate host checks see the [native policy window](eval/2026-11-04-policy-change-lock.md).

Older games can have several confirmed sets of cards in a turn, or an
empty slot after the last submitted edit. Keep those results separate.
Use the same executable in both arms of a [new series](CPL_FFA_SERIES.md).
