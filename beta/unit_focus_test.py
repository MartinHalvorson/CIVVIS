#!/usr/bin/env python3
"""Follow a particular flag on the viewer's own map, including between turns."""

import unittest

import first_frame_test as first_frame


class FollowAUnit(first_frame.Drawn):
    def test_focus_follows_the_flag_and_releases_it(self):
        seen = self.visits.visit()
        if not (seen["handed"] and seen["drawn"]):
            self.skipTest("no opening world to draw")
        self.visits.dev.evaluate("window.openingForFocus = state")
        self.check_follow()
        self.visits.dev.evaluate("""
          render({...openingForFocus, seed:state.seed + 1, map:{...openingForFocus.map, shape:"flat"}});
          setRot(.42); setTilt(.4); draw();
        """)
        self.check_follow()

    def check_follow(self):
        # The engine is held back. Give the page two observations by hand,
        # including a stack, and measure the same marks the pointer can hit.
        result = self.visits.dev.evaluate(r"""(() => {
          const badge = document.getElementById("unit-focus"), paused = specPaused;
          unitMoveDuration = () => 60000; // sample the walk even on a slow first paint
          const flag = unit => {
            const p = unitFlagHits.get(unit);
            return p.flat ? [p.x * cam.scale, p.y * cam.scale * cameraTiltProjection()]
                          : [p.x - MAPW / 2, p.y - MAPH / 2];
          };
          const click = unit => {
            const [dx, dy] = flag(unit), box = cv.getBoundingClientRect();
            cv.dispatchEvent(new MouseEvent("click", {
              clientX:box.left + MAPW / 2 + dx, clientY:box.top + MAPH / 2 + dy
            }));
          };
          const distance = u => Math.hypot(...flag(u));
          const first = [...unitFlagHits.keys()].sort((a, b) => distance(a) - distance(b))[0];
          const second = state.units.find(u => u.id !== first.id && u.type !== first.type);
          const stack = {...second, pos:first.pos};
          render({...state, units:[first, stack]});
          click(stack);
          const label = document.getElementById("unit-focus-name").textContent;
          const picked = !badge.hidden && unitIntel?.id === stack.id &&
            label.includes(state.players[stack.owner].civ) && label.includes(titleCase(stack.type));
          const errors = [distance(stack)];
          // Beside it on the world: on a globe two tiles one number apart can lie on
          // its two sides, where the map was cut open, and a walk there is not drawn.
          const at = pos => (planetMap() && PLANET.cells.get(key(pos))?.center) || hexXY(...pos);
          const from = at(stack.pos), far = tile => Math.hypot(...at(tile.pos).map((v, i) => v - from[i]));
          const next = state.map.tiles.filter(tile => hexDistUI(stack.pos, tile.pos) === 1)
            .reduce((best, tile) => far(tile) < far(best) ? tile : best);
          const moved = {...stack, pos:next.pos};
          render({...state, turn:state.turn + 1, units:[first, moved]});
          const move = anim.moves.get(moved.id), ground = [];
          for (const progress of [0, .5, 1]) {
            move.t0 = performance.now() - progress * move.dur;
            for (const slot of anim.slotMoves.values()) slot.t0 = move.t0;
            draw();
            errors.push(distance(moved));
            ground.push(flag(first));
          }
          const before = cam.scale;
          zoomAt(1.3, 20, 30);
          advanceUserCameraMotion();
          draw();
          const zoomed = cam.scale > before && cameraFollowManual?.id === moved.id;
          errors.push(distance(moved));
          click(first);
          const switched = cameraFollowManual?.id === first.id;
          document.dispatchEvent(new KeyboardEvent("keydown", {key:"Escape"}));
          const escaped = badge.hidden && !cameraFollowManual && !unitIntel;
          click(moved);
          badge.click();
          const exited = badge.hidden && !cameraFollowManual && !unitIntel;
          click(first);
          render({...state, units:[moved]});
          return {picked, errors, ground, zoomed, switched, escaped, exited, samePace:paused === specPaused,
                  gone:badge.hidden && !cameraFollowManual};
        })()""")
        for check in ("picked", "zoomed", "switched", "escaped", "exited", "samePace", "gone"):
            self.assertTrue(result[check], result)
        self.assertLess(max(result["errors"]), 1, result)
        self.assertEqual(len({tuple(p) for p in result["ground"]}), 3, result)


def tearDownModule():
    first_frame.tearDownModule()


if __name__ == "__main__":
    unittest.main()
