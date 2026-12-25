"""Visible checkbox borders, not nearby artwork, determine game modes."""

from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

try:
    from PIL import Image, ImageDraw
except ImportError:
    Image = None

import civ6_play
from civ6_control.game_mode_boxes import checkbox_center, locate_row, row_boxes


class PixelImage:
    def __init__(self, width, height):
        self.width = width
        self.height = height
        self.pixels = {}

    def getpixel(self, position):
        return self.pixels.get(position, (12, 20, 25))

    def border(self, left, top, size, thickness=2, missing_left=False):
        for horizontal in range(left, left + size + 1):
            for vertical in range(top, top + size + 1):
                if (vertical < top + thickness or vertical > top + size - thickness
                        or horizontal > left + size - thickness
                        or (not missing_left and horizontal < left + thickness)):
                    self.pixels[horizontal, vertical] = (160, 125, 50)


class CheckboxCenterTests(unittest.TestCase):
    def test_finds_a_displaced_outline_at_different_scales(self):
        for scale in [0.5, 1.0, 2.0]:
            with self.subTest(scale=scale):
                image = PixelImage(200, 200)
                size = round(16 * scale)
                image.border(60, 60, size, max(1, round(2 * scale)))
                found = checkbox_center(image, (60 + size, 60), scale)
                self.assertIsNotNone(found)
                self.assertAlmostEqual(found[0], 60 + size / 2, delta=1)
                self.assertAlmostEqual(found[1], 60 + size / 2, delta=1)

    def test_an_outline_a_scaled_window_left_one_pixel_off_square_is_found(self):
        # Live 2026-12-11, a 1920x1200 game shown at 88%: 15 wide and 14 tall.
        image = PixelImage(100, 100)
        for horizontal in range(40, 55):
            for vertical in range(40, 54):
                if horizontal in (40, 41, 53, 54) or vertical in (40, 41, 52, 53):
                    image.pixels[horizontal, vertical] = (160, 125, 50)
        found = checkbox_center(image, (50, 50), 1.0)
        self.assertIsNotNone(found)
        self.assertEqual((found[0], found[2]), (47.0, 15))
        # The outline is two pixels thick, so its middle is read to half a pixel.
        self.assertAlmostEqual(found[1], 46.5, delta=0.5)

    def test_an_oblong_is_not_a_checkbox(self):
        image = PixelImage(100, 100)
        for horizontal in range(40, 56):
            for vertical in range(40, 50):
                if horizontal in (40, 41, 54, 55) or vertical in (40, 41, 48, 49):
                    image.pixels[horizontal, vertical] = (160, 125, 50)
        self.assertIsNone(checkbox_center(image, (48, 45), 1.0))

    def test_missing_or_partial_border_is_not_a_checkbox(self):
        image = PixelImage(100, 100)
        self.assertIsNone(checkbox_center(image, (50, 50), 1.0))
        image.border(40, 40, 16, missing_left=True)
        self.assertIsNone(checkbox_center(image, (48, 48), 1.0))


@unittest.skipUnless(Image, "requires Pillow")
class GameModeBoxesTests(unittest.TestCase):
    def test_live_scaled_menu_reads_the_eight_actual_centers(self):
        fixture = Path(__file__).parent / "fixtures/game_modes_scaled.png"
        image = Image.new("RGB", (3456, 2234), (12, 20, 25))
        with Image.open(fixture) as crop:
            image.paste(crop, (740, 785))
        with tempfile.TemporaryDirectory() as raw:
            capture = Path(raw) / "game-modes.png"
            image.save(capture)
            with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play, "_observed_label_point", return_value=(452, 384)):
                boxes = civ6_play._game_mode_boxes(capture, (0, 33, 905, 613))
        self.assertIsNotNone(boxes)
        self.assertEqual(len(boxes), 8)
        self.assertEqual([box[2] for box in boxes], [False] * 8)
        expected_centers = [(783, 832), (850, 832), (917, 832), (984, 832),
                            (1051, 832), (783, 899), (850, 899), (917, 899)]
        for actual, expected in zip(boxes, expected_centers):
            self.assertAlmostEqual(actual[0] * 2, expected[0], delta=2)
            self.assertAlmostEqual(actual[1] * 2, expected[1], delta=2)

    def boxes_in_live_capture(self, fixture, corner, label):
        """The row as the setup reads it from a 2026-12-11 capture's crop.

        Both captures are one half-screen window, `(0, 33, 864, 542)` on a
        1728x1117 desktop; only the size the game rendered at differs.
        """
        image = Image.new("RGB", (3456, 2234), (12, 20, 25))
        with Image.open(Path(__file__).parent / "fixtures" / fixture) as crop:
            image.paste(crop, corner)
        with tempfile.TemporaryDirectory() as raw:
            capture = Path(raw) / "game-modes.png"
            image.save(capture)
            with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play, "_observed_label_point", return_value=label):
                return civ6_play._game_mode_boxes(capture, (0, 33, 864, 542))

    def assert_row(self, boxes, columns, rows):
        self.assertIsNotNone(boxes)
        expected = [(across, rows[0]) for across in columns] \
            + [(across, rows[1]) for across in columns[:3]]
        self.assertEqual(len(boxes), len(expected))
        for actual, wanted in zip(boxes, expected):
            self.assertAlmostEqual(actual[0], wanted[0], delta=1)
            self.assertAlmostEqual(actual[1], wanted[1], delta=1)
            self.assertFalse(actual[2])

    def test_a_game_shown_smaller_than_it_renders_has_all_eight_boxes_read(self):
        # 1920x1200 at 88%: the calibrated scale fits, the boxes are not square.
        boxes = self.boxes_in_live_capture(
            "game_modes_shown_at_88.png", (690, 640), (432, 326))
        self.assert_row(boxes, [380, 408, 437, 466, 495], [352, 379])

    def test_a_game_shown_larger_than_it_renders_is_found_at_its_own_scale(self):
        # 1280x800 at 132%: the row is 1.47 times the calibrated spacing.
        boxes = self.boxes_in_live_capture(
            "game_modes_shown_at_132.png", (630, 770), (432, 377))
        self.assert_row(boxes, [354, 397, 440, 483, 526], [416, 458])

    def test_a_scale_that_puts_two_offsets_on_one_box_is_not_the_row(self):
        image = Image.new("RGB", (400, 200), (12, 20, 25))
        draw = ImageDraw.Draw(image)
        for left in (100, 160):
            draw.rectangle((left, 100, left + 16, 116), outline=(160, 125, 50), width=2)
        offsets = [(0, 0), (60, 0)]
        self.assertEqual([box[:2] for box in row_boxes(image, (108, 108), offsets, 1.0)],
                         [(108.0, 108.0), (168.0, 108.0)])
        self.assertIsNone(row_boxes(image, (108, 108), offsets, 0.2))
        self.assertEqual([box[:2] for box in locate_row(image, (108, 108), offsets, 0.7)],
                         [(108.0, 108.0), (168.0, 108.0)])

    def test_a_ticked_box_is_read_from_its_interior(self):
        image = Image.new("RGB", (100, 100), (12, 20, 25))
        draw = ImageDraw.Draw(image)
        draw.rectangle((40, 40, 56, 56), outline=(160, 125, 50), width=2)
        draw.line((44, 48, 47, 52, 53, 44), fill=(200, 190, 150), width=3)
        found = checkbox_center(image, (54, 43), 1.0)
        self.assertIsNotNone(found)
        self.assertAlmostEqual(found[0], 48, delta=1)
        self.assertAlmostEqual(found[1], 48, delta=1)

    def test_live_menu_reports_a_real_tick_without_toggling_empty_boxes(self):
        fixture = Path(__file__).parent / "fixtures/game_modes_scaled.png"
        image = Image.new("RGB", (3456, 2234), (12, 20, 25))
        with Image.open(fixture) as crop:
            image.paste(crop, (740, 785))
        ImageDraw.Draw(image).line((779, 831, 783, 835, 788, 827),
                                  fill=(200, 190, 150), width=3)
        with tempfile.TemporaryDirectory() as raw:
            capture = Path(raw) / "game-modes.png"
            image.save(capture)
            with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play, "_observed_label_point", return_value=(452, 384)):
                boxes = civ6_play._game_mode_boxes(capture, (0, 33, 905, 613))
        self.assertIsNotNone(boxes)
        self.assertEqual([box[2] for box in boxes], [True] + [False] * 7)

    def test_missing_borders_refuse_the_entire_row(self):
        with tempfile.TemporaryDirectory() as raw:
            capture = Path(raw) / "blank.png"
            Image.new("RGB", (3456, 2234), (12, 20, 25)).save(capture)
            with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play, "_observed_label_point", return_value=(452, 384)):
                self.assertIsNone(civ6_play._game_mode_boxes(capture, (0, 33, 905, 613)))

    def test_standard_and_rise_and_fall_have_shorter_rows(self):
        for ruleset, count in (("RULESET_STANDARD", 5), ("RULESET_EXPANSION_1", 7)):
            with self.subTest(ruleset=ruleset), tempfile.TemporaryDirectory() as raw:
                image = Image.new("RGB", (3456, 2234), (12, 20, 25))
                with Image.open(Path(__file__).parent / "fixtures/game_modes_scaled.png") as crop:
                    image.paste(crop, (740, 785))
                draw = ImageDraw.Draw(image)
                # Remove unavailable DLC boxes. Mark one of the remaining ones.
                draw.rectangle((740 if count == 5 else 890, 870, 1100, 940), fill=(12, 20, 25))
                draw.line((779, 831, 783, 835, 788, 827), fill=(200, 190, 150), width=3)
                capture = Path(raw) / "game-modes.png"
                image.save(capture)
                with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                     patch.object(civ6_play, "_observed_label_point", return_value=(452, 384)):
                    bounds = (0, 33, 905, 613)
                    boxes = civ6_play._game_mode_boxes(capture, bounds, ruleset)
                    self.assertIsNotNone(boxes)
                    self.assertEqual([b[2] for b in boxes], [True] + [False] * (count - 1))
                    self.assertIsNone(civ6_play._game_mode_boxes(capture, bounds))


if __name__ == "__main__":
    unittest.main()
