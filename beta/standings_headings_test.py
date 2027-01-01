#!/usr/bin/env python3
"""Measure the visible label in each standings column, including after a sort."""

import unittest

import first_frame_test as first_frame


class StandingsHeadings(first_frame.Drawn):
    def test_labels_stay_centered_over_their_values(self):
        dev = self.visits.dev
        self.addCleanup(dev.call, "Emulation.clearDeviceMetricsOverride")
        for width in (1440, 900):
            dev.call("Emulation.setDeviceMetricsOverride", {
                "width": width, "height": 900, "deviceScaleFactor": 1, "mobile": False})
            seen = self.visits.visit()
            if not (seen["handed"] and seen["drawn"]):
                self.skipTest("no opening world to draw")
            for sort in ("score", "civ"):
                with self.subTest(width=width, sort=sort):
                    if sort == "civ":
                        dev.evaluate("document.querySelector('[data-hud-sort=civ]').click()")
                    # The sort button fills the cell even when the label hugs one edge.
                    labels = dev.evaluate("""(async () => {
                      await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
                      const header = document.querySelector('.ribbon-stat-heading');
                      const row = document.querySelector('.diplomacy-card');
                      const range = document.createRange(), labels = {};
                      for (const cell of header.querySelectorAll('.hud-sort-cell')) {
                        const key = cell.dataset.hudCol;
                        range.selectNodeContents(cell.firstChild);
                        const text = range.getBoundingClientRect(), bar = header.getBoundingClientRect();
                        const value = row.querySelector('[data-hud-col="' + key + '"]').getBoundingClientRect();
                        labels[key] = {
                          x: (text.left + text.right - value.left - value.right) / 2,
                          y: (text.top + text.bottom - bar.top - bar.bottom) / 2,
                          space: Math.min(text.left - value.left, value.right - text.right),
                          active: cell.dataset.hudSortActive === 'true'
                        };
                      }
                      return labels;
                    })()""")
                    self.assertTrue(labels[sort]["active"])
                    for key in ("civ", "production", "production_effective", "score"):
                        self.assertIn(key, labels)
                    for key, label in labels.items():
                        self.assertLessEqual(abs(label["x"]), 1.5, (key, label))
                        self.assertLessEqual(abs(label["y"]), 1.5, (key, label))
                        if key in ("production", "production_effective"):
                            self.assertGreaterEqual(label["space"], 0, (key, label))


def tearDownModule():
    first_frame.tearDownModule()


if __name__ == "__main__":
    unittest.main()
