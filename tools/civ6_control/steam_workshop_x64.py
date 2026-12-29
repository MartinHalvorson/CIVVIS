"""The Steam helper for a Windows ARM64 CIVVIS: `steam_workshop._child`'s work, by
a program Steam's library can be loaded into.

Civilization VI ships one `steam_api64.dll`, built for x86-64, and an ARM64
process cannot load it: the ARM64 download could use Workshop mods already on
the disk and never fetch one. Windows 11 on ARM starts its own PowerShell as an
x86-64 program when asked (`start /machine amd64`, measured 2026-12-16 on a
Snapdragon laptop: PROCESSOR_ARCHITECTURE=AMD64, and the library loads), so the
same calls are made from there and nothing more is shipped.

The request is a file beside the script, never an argument: the library's path
holds spaces, parentheses and an apostrophe, and passes through `cmd`.
"""
from __future__ import annotations

import os
import sysconfig
from pathlib import Path

SCRIPT_NAME = "civvis-steam.ps1"
REQUEST_NAME = "civvis-steam.txt"


def needed(platform: str | None = None) -> bool:
    """Whether this Python is a Windows ARM64 one. `platform.machine()` names
    the computer, which is ARM64 for an emulated x86-64 Python as well."""
    return (sysconfig.get_platform() if platform is None else platform) == "win-arm64"


def prepare(folder: Path, library: Path, interface: bytes, timeout_s: float,
            ids: list[str], *, state_only: bool = False) -> list[str]:
    """Write the script and its request in `folder`; the command that runs them
    with `folder` as the working directory."""
    Path(folder, SCRIPT_NAME).write_text(SCRIPT, encoding="ascii")
    Path(folder, REQUEST_NAME).write_text(
        "\n".join([str(library), interface.decode("ascii"), str(int(timeout_s)), ",".join(ids)])
        + ("\nstate" if state_only else ""),
        encoding="utf-8")
    system = Path(os.environ.get("SystemRoot") or r"C:\Windows") / "System32"
    return [str(system / "cmd.exe"), "/d", "/c", "start", "", "/b", "/wait", "/machine", "amd64",
            str(system / "WindowsPowerShell" / "v1.0" / "powershell.exe"), "-NoProfile",
            "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", SCRIPT_NAME]


#: Windows PowerShell 5.1, so C# 5. One JSON line, `_child`'s, in plain ASCII.
SCRIPT = r"""$ErrorActionPreference = 'Stop'
try {
$request = [IO.File]::ReadAllLines((Join-Path $PSScriptRoot 'civvis-steam.txt'), [Text.Encoding]::UTF8)
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class CivvisUgc {
  const string Dll = "steam_api64.dll";
  const CallingConvention C = CallingConvention.Cdecl;
  [DllImport("kernel32", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern IntPtr LoadLibraryEx(string path, IntPtr zero, uint flags);
  [DllImport(Dll, CallingConvention = C)] [return: MarshalAs(UnmanagedType.I1)] static extern bool SteamAPI_Init();
  [DllImport(Dll, CallingConvention = C)] static extern void SteamAPI_Shutdown();
  [DllImport(Dll, CallingConvention = C)] static extern void SteamAPI_RunCallbacks();
  [DllImport(Dll, CallingConvention = C)] static extern int SteamAPI_GetHSteamUser();
  [DllImport(Dll, CallingConvention = C, CharSet = CharSet.Ansi)]
  static extern IntPtr SteamInternal_FindOrCreateUserInterface(int user, string version);
  [DllImport(Dll, CallingConvention = C)] [return: MarshalAs(UnmanagedType.I1)]
  static extern bool SteamAPI_ISteamUGC_DownloadItem(IntPtr ugc, ulong id, [MarshalAs(UnmanagedType.I1)] bool high);
  [DllImport(Dll, CallingConvention = C)] static extern uint SteamAPI_ISteamUGC_GetItemState(IntPtr ugc, ulong id);
  [DllImport(Dll, CallingConvention = C)] [return: MarshalAs(UnmanagedType.I1)]
  static extern bool SteamAPI_ISteamUGC_GetItemInstallInfo(IntPtr ugc, ulong id, out ulong size, byte[] folder, uint length, out uint stamp);

  static string Quote(string text) {
    var b = new StringBuilder("\"");
    foreach (char c in text)
      if (c == '"' || c == '\\' || c < 32 || c > 126) b.Append("\\u" + ((int)c).ToString("x4")); else b.Append(c);
    return b.Append('"').ToString();
  }
  static string Failed(string why) { return "{\"error\": " + Quote(why) + "}"; }

  public static string Run(string library, string version, double timeout, string ids, bool stateOnly) {
    if (IntPtr.Size != 8) return Failed("the Steam helper did not start as a 64-bit program");
    if (LoadLibraryEx(library, IntPtr.Zero, 8) == IntPtr.Zero)
      return Failed("could not load Steam API library " + library + ": error " + Marshal.GetLastWin32Error());
    if (!SteamAPI_Init())
      return Failed("SteamAPI_Init failed: is Steam running and signed in to an account that owns Civilization VI?");
    try {
      IntPtr ugc = SteamInternal_FindOrCreateUserInterface(SteamAPI_GetHSteamUser(), version);
      if (ugc == IntPtr.Zero) return Failed("Steam has no " + version + " interface");
      var results = new List<string>();
      var pending = new List<ulong>();
      foreach (string raw in ids.Split(',')) {
        ulong id = ulong.Parse(raw, CultureInfo.InvariantCulture);
        if (stateOnly) {
          results.Add("\"" + id + "\": {\"state\": " + SteamAPI_ISteamUGC_GetItemState(ugc, id) + "}");
          continue;
        }
        if (SteamAPI_ISteamUGC_DownloadItem(ugc, id, true)) pending.Add(id);
        else results.Add("\"" + id + "\": " + Failed("Steam refused to download item " + id
          + ". Check the item ID and sign in to Steam online."));
      }
      var clock = Stopwatch.StartNew();
      if (pending.Count > 0) { SteamAPI_RunCallbacks(); Thread.Sleep(250); }
      while (pending.Count > 0 && clock.Elapsed.TotalSeconds < timeout) {
        SteamAPI_RunCallbacks();
        foreach (ulong id in pending.ToArray()) {
          uint state = SteamAPI_ISteamUGC_GetItemState(ugc, id);
          if ((state & 4) == 0 || (state & (8 | 16 | 32)) != 0) continue;
          ulong size; uint stamp; var folder = new byte[4096];
          if (!SteamAPI_ISteamUGC_GetItemInstallInfo(ugc, id, out size, folder, 4096, out stamp)) continue;
          int end = Array.IndexOf(folder, (byte)0);
          if (end <= 0) continue;
          results.Add("\"" + id + "\": {\"folder\": " + Quote(Encoding.UTF8.GetString(folder, 0, end)) + ", \"size\": " + size
            + ", \"time_updated\": " + stamp + ", \"state\": " + state + ", \"legacy\": " + ((state & 2) != 0 ? "true" : "false") + "}");
          pending.Remove(id);
        }
        Thread.Sleep(250);
      }
      foreach (ulong id in pending)
        results.Add("\"" + id + "\": " + Failed("item " + id + " was not installed within " + (int)timeout + "s (state "
          + SteamAPI_ISteamUGC_GetItemState(ugc, id) + ")"));
      return "{\"items\": {" + string.Join(", ", results) + "}}";
    } finally { SteamAPI_Shutdown(); }
  }
}
'@
$stateOnly = $request.Length -gt 4 -and $request[4] -eq 'state'
[Console]::Out.WriteLine([CivvisUgc]::Run($request[0], $request[1], [double]$request[2], $request[3], $stateOnly))
} catch {
[Console]::Out.WriteLine('{"error": "the Steam helper failed: ' + $_.Exception.GetType().Name + '"}')
}
"""
