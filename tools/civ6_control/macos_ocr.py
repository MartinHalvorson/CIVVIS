"""Read text positions from a screenshot with macOS's built-in Vision API.

The Civ VI leader picker is populated from installed content and therefore has
no stable row number.  Vision gives the launcher the rendered label and its
position without adding a Homebrew or Python OCR dependency.
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import time
from pathlib import Path


class OCRUnavailable(RuntimeError):
    """Raised when the host cannot run the native text recognizer."""


_SWIFT_SOURCE = r'''
import Foundation
import Vision

let args = Array(CommandLine.arguments.dropFirst())
guard args.count == 1 || (args.count == 2 && args[1] == "--fast-cpu") else { exit(64) }
let fastCPU = args.count == 2

let url = URL(fileURLWithPath: args[0])
var output: [[String: Any]] = []
var recognitionError: Error? = nil
let request = VNRecognizeTextRequest { request, error in
    if let error = error {
        recognitionError = error
        return
    }
    guard let observations = request.results as? [VNRecognizedTextObservation] else {
        return
    }
    for observation in observations {
        guard let candidate = observation.topCandidates(1).first else { continue }
        let box = observation.boundingBox
        output.append([
            "text": candidate.string,
            "confidence": candidate.confidence,
            "x": box.origin.x,
            "y": 1.0 - box.origin.y - box.height,
            "width": box.width,
            "height": box.height
        ])
    }
}
if fastCPU { request.usesCPUOnly = true }
request.recognitionLevel = fastCPU ? .fast : .accurate
request.recognitionLanguages = ["en-US"]
request.usesLanguageCorrection = !fastCPU

do {
    try VNImageRequestHandler(url: url, options: [:]).perform([request])
    if let error = recognitionError { throw error }
    let data = try JSONSerialization.data(withJSONObject: output)
    FileHandle.standardOutput.write(data)
} catch {
    FileHandle.standardError.write(Data(String(describing: error).utf8))
    exit(1)
}
'''.strip()

_NATIVE_BINARY: Path | None = None
_PREFER_FAST_CPU = False
_PREFER_PORTABLE: Path | None = None
_SHARED_PORTABLE_CHECKED = False
_PENDING_PORTABLE_WITNESS = False
# The next game gets the working reader without reliving a known device
# stall. Reuse does not renew the hint, so accelerated Vision gets another
# chance on the next launch after this interval.
_PORTABLE_HINT_SECONDS = 20 * 60
# Healthy calls on the verification Mac normally take under two seconds.
# Give each backend a bounded attempt so a blocked accelerator cannot consume
# the caller's entire screen polling budget on each of two crops.
_BACKEND_TIMEOUT = 6.0


def _native_binary() -> Path:
    global _NATIVE_BINARY

    if _NATIVE_BINARY and _NATIVE_BINARY.is_file():
        return _NATIVE_BINARY
    if sys.platform != "darwin":
        raise OCRUnavailable("native screenshot OCR requires macOS")
    compiler = shutil.which("swiftc")
    if not compiler:
        raise OCRUnavailable("Apple Command Line Tools (swiftc) are required")

    digest = hashlib.sha256(_SWIFT_SOURCE.encode()).hexdigest()[:16]
    cache = Path(tempfile.gettempdir()) / "civvis-ocr"
    cache.mkdir(mode=0o700, parents=True, exist_ok=True)
    binary = cache / f"vision-ocr-{digest}"
    if binary.is_file() and os.access(binary, os.X_OK):
        _NATIVE_BINARY = binary
        return binary

    source = cache / f"vision-ocr-{digest}.swift"
    source.write_text(_SWIFT_SOURCE + "\n")
    temporary = cache / f"vision-ocr-{digest}-{os.getpid()}"
    try:
        result = subprocess.run(
            [compiler, "-O", str(source), "-o", str(temporary)],
            capture_output=True,
            text=True,
            timeout=90,
        )
    except subprocess.TimeoutExpired as error:
        temporary.unlink(missing_ok=True)
        raise OCRUnavailable(f"compiling native screenshot OCR timed out after {error.timeout} s") from error
    if result.returncode:
        temporary.unlink(missing_ok=True)
        detail = (result.stderr or result.stdout).strip()
        raise OCRUnavailable(f"could not compile native screenshot OCR: {detail}")
    os.replace(temporary, binary)
    _NATIVE_BINARY = binary
    return binary


class _RetryOnFastCPU(OCRUnavailable):
    """The native backend failed in a way that another Vision mode may avoid."""


def _recognize_backend(binary: Path, path: Path, *, fast_cpu: bool) -> list[dict]:
    args = [str(binary), str(path)]
    if fast_cpu:
        args.append("--fast-cpu")
    return _observations(args)


def _observations(args: list[str]) -> list[dict]:
    try:
        result = subprocess.run(
            args,
            capture_output=True,
            text=True,
            timeout=_BACKEND_TIMEOUT,
        )
    except subprocess.TimeoutExpired as error:
        raise _RetryOnFastCPU(
            f"native screenshot OCR timed out after {error.timeout} s") from error
    if result.returncode:
        detail = result.stderr.strip() or "native screenshot OCR failed"
        if "e5rterror" in detail.lower():
            raise _RetryOnFastCPU(detail)
        raise OCRUnavailable(detail)
    try:
        observations = json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise OCRUnavailable(f"native screenshot OCR returned invalid JSON: {error}") from error
    if not isinstance(observations, list):
        raise OCRUnavailable("native screenshot OCR returned a non-list result")
    return [item for item in observations if isinstance(item, dict)]


def _portable_python() -> Path | None:
    python = Path.home() / ".local/share/civvis/setup-ocr/bin/python"
    return python if python.is_file() and os.access(python, os.X_OK) else None


def _recognize_portable(python: Path, path: Path) -> list[dict]:
    helper = Path(__file__).with_name("portable_ocr.py").resolve()
    try:
        return _observations([str(python), str(helper), str(path)])
    except OSError as error:
        raise OCRUnavailable(f"could not start the alternate OCR reader: {error}") from error


def _portable_hint_path(python: Path) -> Path:
    return python.parent.parent / ".civvis-portable-ocr-recovery-v1"


def _portable_hint_is_recent(python: Path) -> bool:
    try:
        witness = _portable_hint_path(python).lstat()
        return stat.S_ISREG(witness.st_mode) and 0 <= time.time() - witness.st_mtime < _PORTABLE_HINT_SECONDS
    except OSError:
        return False


def _remember_portable_recovery(python: Path) -> None:
    marker = _portable_hint_path(python)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=marker.parent, prefix=marker.name + "-",
                                         delete=False) as witness:
            temporary = Path(witness.name)
        os.replace(temporary, marker)
    except OSError:
        if temporary is not None:
            try:
                temporary.unlink(missing_ok=True)
            except OSError:
                pass


def _forget_portable_recovery(python: Path) -> None:
    try:
        _portable_hint_path(python).unlink(missing_ok=True)
    except OSError:
        pass


def recognize(path: Path) -> list[dict]:
    """Return text observations in top-left normalized image coordinates."""
    global _PREFER_FAST_CPU, _PREFER_PORTABLE
    global _SHARED_PORTABLE_CHECKED, _PENDING_PORTABLE_WITNESS
    reused = False
    if not _SHARED_PORTABLE_CHECKED:
        _SHARED_PORTABLE_CHECKED = True
        if sys.platform == "darwin" and _PREFER_PORTABLE is None:
            local_reader = _portable_python()
            if local_reader is not None and _portable_hint_is_recent(local_reader):
                _PREFER_PORTABLE = local_reader
                reused = True
    if _PREFER_PORTABLE is not None:
        try:
            observations = _recognize_portable(_PREFER_PORTABLE, path)
        except OCRUnavailable as error:
            _forget_portable_recovery(_PREFER_PORTABLE)
            _PREFER_PORTABLE = None
            _PENDING_PORTABLE_WITNESS = False
            _PREFER_FAST_CPU = not reused
            retry = "accurate" if reused else "fast"
            print(f"[ocr] alternate CPU reader failed; trying {retry} Vision: {error}",
                  file=sys.stderr, flush=True)
        else:
            if observations and _PENDING_PORTABLE_WITNESS:
                _remember_portable_recovery(_PREFER_PORTABLE)
                _PENDING_PORTABLE_WITNESS = False
            if reused:
                print("[ocr] reused the recent alternate CPU setup reader",
                      file=sys.stderr, flush=True)
            return observations
    binary = _native_binary()
    if _PREFER_FAST_CPU:
        return _recognize_backend(binary, path, fast_cpu=True)
    try:
        return _recognize_backend(binary, path, fast_cpu=False)
    except _RetryOnFastCPU as failed:
        # Fast Vision could navigate the menus but kept reading Prince as
        # Prlnce on T9 20261203T143223Z. An independent CPU reader preserves
        # exact setup labels without guessing from fuzzy matches.
        python = _portable_python()
        if python is not None:
            try:
                observations = _recognize_portable(python, path)
            except OCRUnavailable as error:
                print(f"[ocr] alternate CPU reader unavailable: {error}", file=sys.stderr, flush=True)
            else:
                _PREFER_PORTABLE = python
                _PENDING_PORTABLE_WITNESS = not observations
                if observations:
                    _remember_portable_recovery(python)
                print(f"[ocr] switched to alternate CPU OCR after accurate Vision failed: {failed}",
                      file=sys.stderr, flush=True)
                return observations
        observations = _recognize_backend(binary, path, fast_cpu=True)
        _PREFER_FAST_CPU = True
        print(f"[ocr] switched to fast CPU Vision after accurate Vision failed: {failed}",
              file=sys.stderr, flush=True)
        return observations
