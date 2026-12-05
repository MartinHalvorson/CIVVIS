"""Retain the first, sampled, and latest native leader-intro evidence.

A live Create Game stall produced 88 full desktop captures plus 88 enlarged
OCR crops (692 MB) without reaching the intro. The launcher still takes and
reads every scheduled probe. Only redundant artifacts stay in bounded scratch,
leaving the canonical names for the useful sequence and its last two frames.
"""

from collections import deque
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

BUTTON_CROP_SUFFIX = "-begin-game-crop.png"
KEEP_FIRST = 2
KEEP_EVERY = 8
KEEP_LAST = 2


def button_crop(path: Path) -> Path:
    return path.with_name(path.stem + BUTTON_CROP_SUFFIX)


class IntroProbeArtifacts:
    """Own one probe loop's scratch and never remove published captures."""

    def __init__(self, run_dir: Path, attempt: int):
        self.run_dir = run_dir
        self.attempt = attempt
        self._scratch = None
        self._scratch_tried = False
        self._tail: deque[tuple[Path, Path]] = deque()

    def _probe_path(self, retry: int, destination: Path) -> Path:
        if retry < KEEP_FIRST or retry % KEEP_EVERY == 0:
            return destination
        if not self._scratch_tried:
            self._scratch_tried = True
            try:
                self._scratch = TemporaryDirectory(prefix=".intro-probes-", dir=self.run_dir)
            except OSError:
                # Artifact management is not a game-start prerequisite.
                return destination
        if self._scratch is None:
            return destination
        return Path(self._scratch.name) / destination.name

    @staticmethod
    def _drop_temporary(path: Path, destination: Path) -> None:
        if path != destination:
            for item in (path, button_crop(path)):
                try:
                    item.unlink(missing_ok=True)
                except OSError:
                    pass

    @contextmanager
    def probe(self, retry: int):
        destination = self.run_dir / f"leader-intro-attempt{self.attempt}-{retry}.png"
        path = self._probe_path(retry, destination)
        try:
            yield path
        finally:
            try:
                if path.is_file():
                    self._tail.append((path, destination))
                    if len(self._tail) > KEEP_LAST:
                        self._drop_temporary(*self._tail.popleft())
            except OSError:
                pass

    def close(self) -> None:
        """Publish the last two available frames, then discard private scratch."""
        if self._scratch is None:
            return
        try:
            for path, destination in self._tail:
                if path != destination:
                    for source, target in ((path, destination), (button_crop(path), button_crop(destination))):
                        try:
                            source.replace(target)
                        except OSError:
                            # A failed capture or crop may not have left a file.
                            pass
        finally:
            try:
                self._scratch.cleanup()
            except OSError:
                pass
            self._scratch = None
