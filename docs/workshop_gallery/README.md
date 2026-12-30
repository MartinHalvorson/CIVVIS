# Steam Workshop visual gallery cards

Ready-to-upload `1280×720` (16:9) visual explainer cards for the
[CIVVIS AI fix Steam Workshop page](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
so newcomers browsing the Workshop media carousel understand in seconds that
Civ VI keeps normal rules (no modded units or balance changes), how CIVVIS
replaces the Single Player AI brain offline (not an LLM), how to start in 3
steps, and all 8 zero-cheat strategies at a glance.

> Note: regenerating these cards also syncs `01-how-civvis-works.jpg`
> byte-for-byte to `beta/assets/battle-civ6-card.jpg` (the OpenGraph social
> preview card for `civvis.ai/battle-civvis-ai-in-civ-6/`).

## 1. How CIVVIS AI fix works (normal rules, AI brain, vs. Firaxis & weight-tweak mods)

![How CIVVIS AI fix works](01-how-civvis-works.jpg)

## 2. Start your first game in 3 steps (offline, top-right Reports check)

![Start your first game in 3 steps](02-three-step-setup.jpg)

## 3. Eight zero-cheat victory strategies & Choose AI lineups

![Eight distinct strategies](03-eight-strategies.jpg)

## 4. Tested in the CIVVIS simulator, proven beating Lv 8 Deity in real Civ VI

![Real Civ VI and live browser simulator](04-real-civ6-and-simulator.jpg)

## 5. Built-in tools, victory threat alerts & offline Your Elo (top-right Reports)

![Built-in tools, victory threat alerts, and offline Your Elo](05-in-game-tools-and-alerts.jpg)

## 6. Independent AI bonuses (why start at zero-bonus Prince up to Deity+2)

![Independent AI bonuses from zero-bonus Prince to Deity+2](06-independent-ai-bonuses.jpg)

## Updating the Steam Workshop carousel

1. Regenerate the cards after any setup or strategy change:
   ```sh
   python3 tools/civ6_control/workshop_gallery.py
   ```
2. **One-command upload via the signed-in Steam client** (when the Workshop item has no additional carousel images yet; does not ship a new mod version or force subscribers to re-download anything, and safely skips if additional preview media already exist):
   ```sh
   python3 tools/civ6_control/workshop_upload.py gallery
   ```
3. **Or upload/replace manually in Steam**: On the
   [CIVVIS AI fix Steam Workshop page](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201),
   open **Add/Edit Images & Videos** to upload, reorder, or replace `01-how-civvis-works.jpg`,
   `02-three-step-setup.jpg`, `03-eight-strategies.jpg`,
   `04-real-civ6-and-simulator.jpg`, `05-in-game-tools-and-alerts.jpg`, and
   `06-independent-ai-bonuses.jpg` (each is `1280×720`
   and well under Steam's 1 MiB image cap) behind the cover thumbnail
   (`tools/civ6_control/rivals/preview.jpg`).
