"""Read Windows CPU counters for the single game process requested by civ6_thread_time."""

from __future__ import annotations

import ctypes
from ctypes import wintypes
from functools import cache
import time


class ThreadEntry(ctypes.Structure):
    """PSS_THREAD_ENTRY, with the SDK's native pointer and FILETIME alignment."""
    _fields_ = [
        ("status", wintypes.DWORD), ("teb", ctypes.c_void_p),
        ("pid", wintypes.DWORD), ("tid", wintypes.DWORD), ("affinity", ctypes.c_size_t),
        ("priority", ctypes.c_int), ("base", ctypes.c_int), ("argument", ctypes.c_void_p),
        ("call", wintypes.WORD), ("birth", wintypes.FILETIME), ("exit", wintypes.FILETIME),
        ("kernel", wintypes.FILETIME), ("user", wintypes.FILETIME), ("start", ctypes.c_void_p),
        ("capture", wintypes.FILETIME), ("flags", wintypes.DWORD), ("suspended", wintypes.WORD),
        ("length", wintypes.WORD), ("context", ctypes.c_void_p),
    ]


@cache
def _kernel():
    """Only the Windows API bindings are shared across readings."""
    api = ctypes.WinDLL("kernel32", use_last_error=True)
    handle, dword, boolean = wintypes.HANDLE, wintypes.DWORD, wintypes.BOOL
    filetime = ctypes.POINTER(ctypes.c_uint64)

    def bind(function, result, *parameters):
        function.restype = result
        function.argtypes = parameters

    bind(api.OpenProcess, handle, dword, boolean, dword)
    bind(api.WaitForSingleObject, dword, handle, dword)
    bind(api.GetProcessTimes, boolean, handle, filetime, filetime, filetime, filetime)
    bind(api.GetCurrentProcess, handle)
    bind(api.PssCaptureSnapshot, dword, handle, dword, dword, ctypes.POINTER(handle))
    bind(api.PssWalkMarkerCreate, dword, ctypes.c_void_p, ctypes.POINTER(handle))
    bind(api.PssWalkSnapshot, dword, handle, dword, handle, ctypes.POINTER(ThreadEntry), dword)
    bind(api.PssWalkMarkerFree, dword, handle)
    bind(api.PssFreeSnapshot, dword, handle, handle)
    bind(api.OpenThread, handle, dword, boolean, dword)
    bind(api.GetProcessIdOfThread, dword, handle)
    bind(api.GetThreadTimes, boolean, handle, filetime, filetime, filetime, filetime)
    if hasattr(api, "GetThreadDescription"):
        bind(api.GetThreadDescription, wintypes.LONG, handle, ctypes.POINTER(ctypes.c_void_p))
        bind(api.LocalFree, handle, handle)
    bind(api.CloseHandle, boolean, handle)
    return api


def _check(error: int) -> None:
    if error:
        raise ctypes.WinError(error)


def _ids(api, process) -> list[int]:
    """Capture just the target's thread IDs. A system-wide walk is costly on Windows ARM."""
    snapshot, marker = wintypes.HANDLE(), wintypes.HANDLE()
    _check(api.PssCaptureSnapshot(process, 0x80, 0, ctypes.byref(snapshot)))  # PSS_CAPTURE_THREADS
    try:
        _check(api.PssWalkMarkerCreate(None, ctypes.byref(marker)))
        try:
            ids = []
            entry = ThreadEntry()
            while True:
                # PSS_WALK_THREADS
                result = api.PssWalkSnapshot(snapshot, 3, marker, ctypes.byref(entry), ctypes.sizeof(entry))
                if result == 259:  # ERROR_NO_MORE_ITEMS
                    return ids
                _check(result)
                ids.append(entry.tid)
        finally:
            _check(api.PssWalkMarkerFree(marker))
    finally:
        # The recorder owns the snapshot even when recording a different process.
        _check(api.PssFreeSnapshot(api.GetCurrentProcess(), snapshot))


def _times(query, handle) -> tuple[int, float]:
    born, ended, kernel, user = (ctypes.c_uint64() for _ in range(4))
    if not query(handle, ctypes.byref(born), ctypes.byref(ended), ctypes.byref(kernel), ctypes.byref(user)):
        raise ctypes.WinError(ctypes.get_last_error())
    return born.value, (kernel.value + user.value) / 10_000_000  # FILETIME ticks


def _name(api, handle) -> str:
    text = ctypes.c_void_p()
    if not hasattr(api, "GetThreadDescription") or api.GetThreadDescription(handle, ctypes.byref(text)) < 0:
        return ""
    if not text.value:
        return ""
    try:
        return ctypes.wstring_at(text)
    finally:
        api.LocalFree(text)


def snapshot(pid: int) -> dict | None:
    """The process total includes threads that already finished between samples."""
    if not 0 < pid < 2**32:
        raise ValueError("expected a positive Windows process ID")
    api = _kernel()
    process = api.OpenProcess(0x100000 | 0x0400, False, pid)  # SYNCHRONIZE and PROCESS_QUERY_INFORMATION
    if not process:
        error = ctypes.get_last_error()
        if error == 87:  # ERROR_INVALID_PARAMETER for a process that has gone
            return None
        raise ctypes.WinError(error)
    try:
        threads = {}
        for tid in _ids(api, process):
            thread = api.OpenThread(0x0800, False, tid)  # THREAD_QUERY_LIMITED_INFORMATION
            if not thread:
                continue
            try:
                # Threads can exit and their IDs can be reused even during a sample.
                if api.GetProcessIdOfThread(thread) != pid:
                    continue
                born, used = _times(api.GetThreadTimes, thread)
                threads[f"{tid:x}-{born:x}"] = {"name": _name(api, thread), "seconds": used}
            finally:
                api.CloseHandle(thread)
        started, total = _times(api.GetProcessTimes, process)
        at = time.time()
        state = api.WaitForSingleObject(process, 0)
        if state == 0:  # exited
            return None
        if state != 258:  # WAIT_TIMEOUT is still running
            raise ctypes.WinError(ctypes.get_last_error())
        return {"at": at, "process": f"{pid:x}-{started:x}", "cpu_seconds": total, "threads": threads}
    except OSError:
        # Another handle can keep an exited process around. Capturing its
        # thread IDs may fail with ERROR_NOT_FOUND even after OpenProcess worked.
        if api.WaitForSingleObject(process, 0) == 0:
            return None
        raise
    finally:
        api.CloseHandle(process)
