#!/usr/bin/env python3
"""Lv 8 YouTube masters on this host (operator goal 2026-12-11, session civvis-3c):
"Record Lv 8 science, culture, domination, and score victories on Lv 8 to desktop.
produce youtube quality productionize videos using our process and save them to
desktop/ (just the final youtube videos)".

The fleet's clip keeper (~/.local/share/civvis-clip-recorder) is not on this Mac,
so this daemon stands in for its recording half and drives the repo's own
renderer (tools/recording/youtube_master.swift -> ~/.local/bin/civvis-youtube-master)
and on-screen story (tools/recording/civvis_video_story.py) the way
civvis_youtube_publisher.py does:

* every new T11/T12 run is filmed from its launch (ffmpeg, the 3456x1028 band
  of the two 1728x1028 panels: Civ VI upper-left, the CIVVIS viewer upper-right
  in its own Chrome app window); a run whose seat is not Deity is dropped;
* a Deity game WON by Science/Culture/Domination/Score becomes a 4K/60 master,
  turn 1 to the end screen, with title band, per-turn scoreboard and call-outs,
  saved as ~/Desktop/lv 8 <Civ> <Victory> <date>.mp4 plus a .txt (YouTube title,
  description, chapters). Nothing is uploaded. Other raws are deleted.

Usage: civvis-lv8-video.py            (daemon)
       civvis-lv8-video.py --render JOB.json
"""
import glob
import json
import os
import re
import signal
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

HOME = Path.home()
RUNS = HOME / "civvis-civ6-runs/control"
CLIPS = HOME / "civvis-civ6-runs/clips/lv8"
DESKTOP = HOME / "Desktop"
LOG = HOME / "civvis-lv8-video.log"
MASTER = HOME / ".local/bin/civvis-youtube-master"
TOOLS = HOME / "civvis-main/tools"
WANT = {"VICTORY_TECHNOLOGY": "Science", "VICTORY_CULTURE": "Culture",
        "VICTORY_CONQUEST": "Domination", "VICTORY_SCORE": "Score"}
CROP = "crop=3456:1028:0:122"  # both windows' content: (0|864, 33) pt + 28 pt title bar, Retina x2
VIEWER = "http://127.0.0.1:8610/?display=dedicated"
BOUNDS = "{864, 33, 1728, 575}"  # the Civ VI window's bounds, mirrored on the right
FFMPEG = "/opt/homebrew/bin/ffmpeg"


def log(msg):
    with open(LOG, "a") as fh:
        fh.write(f"[lv8-video] {datetime.now(timezone.utc):%Y-%m-%dT%H:%M:%SZ} {msg}\n")


def stamp_of(path):
    m = re.search(r"civvis-t1[12]-(\d{8}T\d{6}Z)", str(path))
    return m.group(1) if m else ""


def roots():
    found = [p for p in glob.glob(str(RUNS / "civvis-t1[12]-2026*")) if not re.search(r"-cont\d+$", p)]
    return sorted(found, key=stamp_of)


def segments(root):
    conts = glob.glob(root + "-cont*")
    conts = sorted(conts, key=lambda p: int(re.search(r"-cont(\d+)$", p).group(1)) if re.search(r"-cont(\d+)$", p) else 0)
    return [root] + [c for c in conts if re.search(r"-cont\d+$", c)]


def events(seg, kinds=None):
    try:
        with open(Path(seg) / "events.jsonl", errors="replace") as fh:
            for line in fh:
                if kinds and not any(f'"kind": "{k}"' in line for k in kinds):
                    continue
                try:
                    yield json.loads(line)
                except ValueError:
                    continue
    except OSError:
        return


def seat(root):
    for e in events(root, ("seat",)):
        return e
    return None


def epoch(e):
    u = e.get("utc")
    if isinstance(u, str):
        try:
            return datetime.fromisoformat(u.replace("Z", "+00:00")).timestamp()
        except ValueError:
            pass
    return float(e.get("t") or 0)


def decided(root):
    """The last segment's summary once the game is decided (won True/False)."""
    last = segments(root)[-1]
    try:
        s = json.load(open(Path(last) / "summary.json"))
    except (OSError, ValueError):
        return None
    o = s.get("outcome") or {}
    return s if o.get("won") in (True, False) else None


def osa(script):
    return subprocess.run(["osascript", "-e", script], capture_output=True, text=True, timeout=30).stdout.strip()


def ensure_windows():
    """The CIVVIS viewer in its own Chrome app window at the Civ VI window's bounds
    mirrored right (the operator's layout, 12-09), then Civ VI back in front."""
    place = ('tell application "Google Chrome"\nset n to 0\nrepeat with w in windows\n'
             f'if (URL of active tab of w) contains "127.0.0.1:8610" then\nset bounds of w to {BOUNDS}\n'
             'set index of w to 1\nset n to n + 1\nend if\nend repeat\nreturn n\nend tell')
    try:
        if osa(place) in ("", "0"):
            subprocess.run(["open", "-na", "Google Chrome", "--args", f"--app={VIEWER}"], timeout=30)
            time.sleep(4)
            osa(place)
        osa('tell application "System Events" to set frontmost of process "Civ6_Exe_Child" to true')
    except (subprocess.SubprocessError, OSError) as error:
        log(f"window setup: {error}")


class Recording:
    def __init__(self, root):
        self.root = root
        self.tag = Path(root).name
        self.checked = False
        CLIPS.mkdir(parents=True, exist_ok=True)
        self.raw = CLIPS / f"{self.tag}.mkv"
        ensure_windows()
        self.proc = subprocess.Popen(
            [FFMPEG, "-hide_banner", "-loglevel", "error", "-y", "-f", "avfoundation", "-capture_cursor", "0",
             "-framerate", "60", "-i", "Capture screen 0:none", "-vf", CROP, "-c:v", "hevc_videotoolbox",
             "-b:v", "45M", "-tag:v", "hvc1", str(self.raw)],
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=open(CLIPS / f"{self.tag}.ffmpeg.log", "w"))
        self.start = time.time()
        log(f"{self.tag}: recording to {self.raw}")

    def stop(self):
        if self.proc.poll() is None:
            self.proc.send_signal(signal.SIGINT)
            try:
                self.proc.wait(60)
            except subprocess.TimeoutExpired:
                self.proc.kill()

    def drop(self, why):
        self.stop()
        self.raw.unlink(missing_ok=True)
        (CLIPS / f"{self.tag}.ffmpeg.log").unlink(missing_ok=True)
        log(f"{self.tag}: dropped ({why})")


def finish(rec, summary):
    rec.stop()
    o = (summary or {}).get("outcome") or {}
    vt = o.get("victory_type")
    if not (summary and o.get("won") is True and summary.get("difficulty") == "DIFFICULTY_DEITY" and vt in WANT):
        why = "undecided" if not summary else f"{'won' if o.get('won') else 'lost'} {vt} at {summary.get('difficulty')}"
        rec.raw.unlink(missing_ok=True)
        (CLIPS / f"{rec.tag}.ffmpeg.log").unlink(missing_ok=True)
        log(f"{rec.tag}: not a Lv 8 Science/Culture/Domination/Score win ({why}); raw deleted")
        return
    job = CLIPS / f"{rec.tag}.job.json"
    job.write_text(json.dumps({"root": rec.root, "raw": str(rec.raw), "start": rec.start, "end": time.time()}))
    log(f"{rec.tag}: Lv 8 {WANT[vt]} WIN, rendering the master")
    subprocess.Popen([sys.executable, __file__, "--render", str(job)], stdin=subprocess.DEVNULL,
                     stdout=open(CLIPS / f"{rec.tag}.render.log", "a"), stderr=subprocess.STDOUT,
                     start_new_session=True)


def daemon():
    log(f"up (pid {os.getpid()})")
    seen = set(roots())  # the game already running when we start is not filmed from turn 1
    rec = None
    while True:
        try:
            all_roots = roots()
            newest = all_roots[-1] if all_roots else None
            if rec and newest != rec.root:
                finish(rec, decided(rec.root))
                rec = None
            if newest and newest not in seen:
                seen.add(newest)
                rec = Recording(newest)
            if rec:
                if rec.proc.poll() is not None:
                    log(f"{rec.tag}: ffmpeg exited rc={rec.proc.returncode}; not filmed")
                    rec.raw.unlink(missing_ok=True)
                    rec = None
                elif not rec.checked:
                    s = seat(rec.root)
                    if s:
                        rec.checked = True
                        if s.get("difficulty") != "DIFFICULTY_DEITY":
                            rec.drop(f"seat {s.get('difficulty')}")
                            rec = None
                        else:
                            ensure_windows()  # Civ VI is up now: re-raise it over Chrome
                    elif time.time() - rec.start > 900:
                        rec.drop("no seat after 15 min")
                        rec = None
                else:
                    s = decided(rec.root)
                    if s:
                        time.sleep(2)
                        finish(rec, s)
                        rec = None
        except Exception as error:  # noqa: BLE001 - keep the daemon alive
            log(f"loop error: {error!r}")
        time.sleep(2)


# ---------------------------------------------------------------- rendering

LEVEL_NAMES = {4: "Prince", 5: "King", 6: "Emperor", 7: "Immortal", 8: "Deity"}
PHRASE = {"Domination": "wins by Domination", "Score": "wins on Score", "Culture": "wins a Culture victory",
          "Science": "wins a Science victory"}


def pretty(ident, prefix):
    s = str(ident or "").removeprefix(prefix).replace("_", " ").title()
    return re.sub(r"\s+Stk$", "", s)


def stub_keeper(stage):
    """civvis_video_story imports the fleet keeper only for K.CONTROL and K.civ_name."""
    (stage / "civvis_clip_keeper.py").write_text(
        "from pathlib import Path\n"
        f"CONTROL = Path({str(stage / 'control')!r})\n"
        "def civ_name(civ, leader=None):\n"
        "    import re\n"
        "    s = str(civ or '').removeprefix('CIVILIZATION_').replace('_', ' ').title()\n"
        "    return re.sub(r'\\s+Stk$', '', s)\n")


def render(job_path):
    job = json.loads(Path(job_path).read_text())
    root, raw, t0 = job["root"], Path(job["raw"]), job["start"]
    tag = Path(root).name
    stage = CLIPS / f"{tag}.stage"
    (stage / "control" / tag).mkdir(parents=True, exist_ok=True)
    segs = segments(root)
    summary = decided(root)
    o = summary["outcome"]
    victory = WANT[o["victory_type"]]
    st = seat(root) or {}
    civ, leader = pretty(st.get("civ"), "CIVILIZATION_"), pretty(st.get("leader"), "LEADER_")

    # Timeline in raw seconds: turn instants, the cuts between a stalled segment and its reload.
    turns, cuts, prev_end = {}, [], None
    for i, seg in enumerate(segs):
        evs = list(events(seg, ("turn", "victory")))
        tturns = [e for e in evs if e.get("kind") == "turn" and isinstance(e.get("turn"), int)]
        if not tturns:
            continue
        first = epoch(tturns[0]) - t0
        if prev_end is not None and first - 2.0 > prev_end + 1.0:
            cuts.append((prev_end + 1.0, first - 2.0))
        for e in tturns:
            turns[e["turn"]] = epoch(e) - t0
        prev_end = max(epoch(e) for e in evs) - t0
    vic = next((e for seg in reversed(segs) for e in events(seg, ("victory",)) if e.get("won") is True), None)
    final_turn = int((vic or {}).get("turn") or o.get("turn") or max(turns))
    start = max(0.0, turns[min(turns)] - 3.0)
    # The end screen: the renderer itself ends 1 s after the last frame whose game half is lit.
    end = (epoch(vic) - t0 + 45.0) if vic else (job["end"] - t0)
    cuts = [(a, b) for a, b in cuts if start < a < b < end]

    def master_t(x):
        return x - start - sum(min(b, x) - a for a, b in cuts if x > a)

    duration = master_t(end)
    offsets = {str(k): round(master_t(v), 3) for k, v in sorted(turns.items()) if start <= v <= end}

    # The repo's on-screen story, from the game's events (all segments, in order).
    with open(stage / "control" / tag / "events.jsonl", "w") as out:
        for seg in segs:
            try:
                out.write(Path(seg, "events.jsonl").read_text(errors="replace"))
            except OSError:
                pass
    stub_keeper(stage)
    sys.path[:0] = [str(stage), str(TOOLS / "recording"), str(TOOLS)]
    story = None
    try:
        import civvis_video_story as video_story
        story = video_story.build(tag, victory, civ, offsets, final_turn, duration)
    except Exception as error:  # noqa: BLE001 - the story is polish
        log(f"{tag}: on-screen story failed ({error!r}); rendering without it")
    hud = None
    if story:
        hud = stage / "hud.json"
        hud.write_text(json.dumps({"items": story["items"], "callouts": story["callouts"]}))

    date = datetime.fromtimestamp(epoch(vic) if vic else job["end"], timezone.utc).strftime("%Y-%m-%d")
    players = st.get("players") if isinstance(st.get("players"), int) else len(st.get("players") or []) or 6
    size = pretty(st.get("size") or st.get("map_size"), "MAPSIZE_")
    mapname = str(st.get("map") or "Continents.lua").removesuffix(".lua")
    try:  # a game against an AI mod (RHAI, Real Strategy, AI+) says so
        rival = json.loads((RUNS / root / "summary.json").read_text()).get("rival_mods") or []
    except (OSError, ValueError):
        rival = []
    against = {"rhai": "RHAI", "real-strategy": "Real Strategy", "ai-plus": "AI+"}
    names = " + ".join(against.get(str(m), str(m)) for m in rival)
    vs = f" vs {names}{'' if names.endswith('AI+') else ' AI'}" if rival else ""
    opponent = f"the {names} mod's AI" if rival else "Firaxis' own AI"
    title = "CIVVIS AI " + PHRASE.get(victory, f"wins a {victory} victory")
    subtitle = " · ".join([f"{civ} ({leader})", "Deity (Lv 8)" + vs, f"{players}-player {size} {mapname}".replace("  ", " "),
                           f"turn {final_turn}", date])
    banner = f"{victory.upper()} VICTORY · TURN {final_turn}"
    yt_title = f"CIVVIS AI: {civ} ({leader}) {victory} Victory on Deity (Lv 8){vs}, turn {final_turn}"

    # AVFoundation reads MP4, not Matroska: remux (no re-encode). The tag must be
    # hvc1: ffmpeg's own default, hev1, fails every export with -11838 (12-13).
    src = stage / "raw.mp4"
    subprocess.run([FFMPEG, "-hide_banner", "-loglevel", "error", "-y", "-i", str(raw), "-c", "copy", "-tag:v", "hvc1",
                    "-movflags", "+faststart", str(src)], check=True)
    tmp = stage / "master.mp4"
    cmd = ["/usr/bin/nice", "-n", "15", str(MASTER), "--in", str(src), "--out", str(tmp), "--title", title,
           "--subtitle", subtitle, "--banner", banner, "--start", f"{start:.2f}", "--end", f"{end:.2f}",
           "--hold-final", "3"]
    for a, b in cuts:
        cmd += ["--cut", f"{a:.3f}:{b:.3f}"]
    if hud:
        cmd += ["--hud", str(hud)]
    log(f"{tag}: rendering {victory} t{final_turn}: window {start:.1f}-{end:.1f}s, {len(cuts)} cut(s), "
        f"{len(offsets)} turns, story={'yes' if story else 'no'}")
    rc = subprocess.call(cmd)
    if rc != 0 or not tmp.exists():
        log(f"{tag}: render FAILED rc={rc}; raw kept at {raw}")
        return 1
    probe = subprocess.run(["/opt/homebrew/bin/ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
                            "stream=width,height,r_frame_rate:format=duration", "-of", "json", str(tmp)],
                           capture_output=True, text=True).stdout
    info = json.loads(probe or "{}")
    v = (info.get("streams") or [{}])[0]
    dur = float((info.get("format") or {}).get("duration") or 0)
    if (v.get("width"), v.get("height")) != (3840, 2160) or dur < 60:
        log(f"{tag}: master failed its check ({v}, {dur:.0f}s); kept in {stage}")
        return 1
    label = f"lv 8 {civ} {victory} {date}"
    dest = DESKTOP / f"{label}.mp4"
    n = 2
    while dest.exists():
        dest = DESKTOP / f"{label} ({n}).mp4"
        n += 1
    os.replace(tmp, dest)
    chapters = (story or {}).get("chapters") or []
    lines = (story or {}).get("story") or []
    desc = "\n".join([
        yt_title, "",
        f"The CIVVIS AI plays {civ} ({leader}) in Civilization VI at Deity difficulty, the game's hardest level, "
        f"against {opponent} with no AI bonuses for CIVVIS, and wins a {victory} victory on turn {final_turn}.",
        "Left: the live Civilization VI game. Right: CIVVIS, the AI's own view of the same game.",
        "The bar along the bottom tracks the turn, the era and the race to victory; gold captions mark the turning points.",
        "", *((["Chapters:"] + chapters + [""]) if chapters else []),
        *((["How the game went:"] + [f"- {x}" for x in lines] + [""]) if lines else []),
        f"Game: {tag} · recorded {date}"])
    dest.with_suffix(".txt").write_text(f"TITLE\n{yt_title}\n\nDESCRIPTION\n{desc}\n\n"
                                        "STATUS: awaiting operator review (not posted)\n")
    archived = CLIPS / "raw-wins"
    archived.mkdir(exist_ok=True)
    os.replace(raw, archived / raw.name)
    for f in (src, hud):
        if f:
            Path(f).unlink(missing_ok=True)
    log(f"{tag}: saved {dest.name} ({dest.stat().st_size / 1e9:.2f} GB, {dur / 60:.1f} min); raw -> {archived}")
    return 0


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--render":
        sys.exit(render(sys.argv[2]))
    daemon()
