"""Find a visible checkbox outline near a calibrated setup coordinate."""

import math

# How far a box's height may differ from its width, as a share of the width.
# The game draws a square, but the window it is shown in is scaled to whatever
# frame the harness placed: live 2026-12-11 a 1920x1200 game shown at 88% drew
# its boxes 15 wide and 14 tall, and the exact-square test this replaced found
# one box of eight on every launch.
SQUARENESS_SLACK = 0.15

# The scales `locate_row` tries when the calibrated one does not show every
# box. A row is found while its farthest box sits within the search radius,
# about 15% of scale either way, so 6% steps cannot step over it; twelve of
# them reach twice and half the calibrated scale.
SCALE_STEP = 1.06
SCALE_STEPS = 12


def checkbox_center(image, center, scale):
    radius = math.ceil(24 * scale)
    minimum = max(6, round(12 * scale))
    maximum = max(minimum, round(22 * scale))
    left = max(0, round(center[0]) - radius - maximum)
    right = min(image.width, round(center[0]) + radius + maximum)
    top = max(0, round(center[1]) - radius - maximum)
    bottom = min(image.height, round(center[1]) + radius + maximum)
    gold = set()
    for vertical in range(top, bottom):
        for horizontal in range(left, right):
            red, green, blue = image.getpixel((horizontal, vertical))[:3]
            if red > 75 and green > 55 and red > blue * 1.3 and green > blue * 1.2:
                gold.add((horizontal, vertical))
    candidates = []
    for vertical in range(top, bottom):
        horizontal = left
        while horizontal < right:
            if (horizontal, vertical) not in gold:
                horizontal += 1
                continue
            start = horizontal
            while horizontal < right and (horizontal, vertical) in gold:
                horizontal += 1
            width = horizontal - start
            if not minimum <= width <= maximum:
                continue
            slack = max(1, round(width * SQUARENESS_SLACK))
            # Nearest to square first: the outline is two pixels thick, so a
            # true square also passes one row short and must not be read so.
            for height in sorted(range(width - slack, width + slack + 1),
                                 key=lambda tall: abs(tall - width)):
                lower = vertical + height - 1
                if lower >= bottom:
                    continue
                edges = [
                    sum((column, lower) in gold for column in range(start, horizontal)) / width,
                    sum((start, row) in gold for row in range(vertical, lower + 1)) / height,
                    sum((horizontal - 1, row) in gold for row in range(vertical, lower + 1)) / height,
                ]
                if min(edges) < 0.7:
                    continue
                candidate = ((start + horizontal - 1) / 2, (vertical + lower) / 2)
                distance = math.dist(candidate, center)
                if distance <= radius:
                    candidates.append((distance, candidate, width))
                break
    if not candidates:
        return None
    _, center, width = min(candidates)
    return center[0], center[1], width


def row_boxes(image, label, offsets, scale):
    """Each offset's own checkbox as (x, y, width), or None unless all are there.

    `label` is the row's anchor in image pixels and `offsets` are measured from
    it at scale 1. Two offsets that land on one outline mean the scale is
    wrong, not that the row has fewer boxes, so that is a miss as well.
    """
    found = []
    for across, down in offsets:
        box = checkbox_center(
            image, (label[0] + across * scale, label[1] + down * scale), scale)
        if box is None:
            return None
        if any(math.dist(box[:2], other[:2]) < max(box[2], other[2]) for other in found):
            return None
        found.append(box)
    return found


def locate_row(image, label, offsets, scale):
    """The row's boxes at the calibrated `scale`, else at the scale that shows them.

    The calibrated scale assumes the interface grows with the game's window.
    It does not: the interface is a fixed size in the game's own render
    pixels, and the window only stretches that render. Live 2026-12-11 the
    same half-screen window held a 1280x800 game at 132% and a 1920x1200 one
    at 88%, their rows 1.47 and 0.98 times the calibrated spacing, and the
    first was never found. So when the calibrated scale misses, the row is
    looked for at the scales around it and the one whose eight boxes sit
    closest to where that scale predicts them is the row.
    """
    boxes = row_boxes(image, label, offsets, scale)
    if boxes is not None:
        return boxes
    best = None
    for step in range(1, SCALE_STEPS + 1):
        for candidate in (scale * SCALE_STEP ** step, scale / SCALE_STEP ** step):
            boxes = row_boxes(image, label, offsets, candidate)
            if boxes is None:
                continue
            miss = sum(
                math.dist(box[:2], (label[0] + across * candidate, label[1] + down * candidate))
                for box, (across, down) in zip(boxes, offsets)) / candidate
            if best is None or miss < best[0]:
                best = (miss, boxes)
    return None if best is None else best[1]
