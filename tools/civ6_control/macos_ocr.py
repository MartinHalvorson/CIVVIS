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
import subprocess
import sys
import tempfile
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


def recognize(path: Path) -> list[dict]:
    """Return text observations in top-left normalized image coordinates."""
    global _PREFER_FAST_CPU
    binary = _native_binary()
    if _PREFER_FAST_CPU:
        return _recognize_backend(binary, path, fast_cpu=True)
    try:
        return _recognize_backend(binary, path, fast_cpu=False)
    except _RetryOnFastCPU as failed:
        # T9 Shaka 20261203T131305Z lost over three minutes to successive
        # accurate Vision failures. Accurate mode on CPU hit the same wall;
        # the fast CPU mode read those saved screens. When it works, don't
        # pay for the broken accelerator again on every crop in this process.
        observations = _recognize_backend(binary, path, fast_cpu=True)
        _PREFER_FAST_CPU = True
        print(f"[ocr] switched to fast CPU Vision after accurate Vision failed: {failed}",
              file=sys.stderr, flush=True)
        return observations
