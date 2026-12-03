"""Read setup screenshots with the optional CPU-only RapidOCR interpreter.

On a seat whose Vision accelerator fails, install rapidocr-onnxruntime==1.4.4
in ~/.local/share/civvis/setup-ocr, a Python 3.12 virtual environment. The
launcher uses it only after accurate Vision fails. Inference is offline and
uses the English-capable models bundled with the package.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path


def observations(path: Path) -> list[dict]:
    import cv2
    from rapidocr_onnxruntime import RapidOCR

    image = cv2.imread(str(path), cv2.IMREAD_COLOR)
    if image is None:
        raise ValueError("could not open screenshot")
    height, width = image.shape[:2]
    result, _ = RapidOCR(intra_op_num_threads=2, inter_op_num_threads=1)(image)
    items = []
    for points, text, confidence in result or []:
        xs, ys = zip(*points)
        left, right = max(0.0, min(xs)), min(width, max(xs))
        top, bottom = max(0.0, min(ys)), min(height, max(ys))
        if right > left and bottom > top:
            items.append({
                "text": str(text), "confidence": float(confidence),
                "x": float(left / width), "y": float(top / height),
                "width": float((right - left) / width),
                "height": float((bottom - top) / height),
            })
    return items


if __name__ == "__main__":
    print(json.dumps(observations(Path(sys.argv[1]))))
