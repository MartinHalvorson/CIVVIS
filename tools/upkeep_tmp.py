"""TEMPORARY, never merged. The built-in planner before and after this branch, on the same recorded games: every
answer up to turn 220 compared, where the Lua instructions of all looks of six turns go, and the time of each look
with the two builds taking turns in one process."""
import collections, hashlib, json, multiprocessing, subprocess, sys, time
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tools'))
import planner_profile_tmp as profile
OUT, REPORT = profile.OUT, profile.REPORT
BASE = '5088d9a81a3283836831b29f43873b277691df9e'
CODE = ['src', 'crates', 'data', 'Cargo.toml', 'Cargo.lock', 'build.rs']


def git(*words):
    return subprocess.run(['git', *words], cwd=ROOT, check=True, capture_output=True, text=True).stdout


CIVICS = sorted(('CIVIC_' + name.upper(), sorted('CIVIC_' + need.upper() for need in row['requires']))
                for name, row in json.loads((ROOT / 'data/civics.json').read_text()).items() if row['era'] < 8)


class Watched(profile.Carried):
    """Carries the rival's orders out, and keeps a mark of every answer that comes by. The boards are given what the
    mod exports today and these older recordings lack: the civic tree, and no technologies of other players by name."""
    marks = None

    def state(self, event):
        for rival in event.get('rivals') or []:
            rival.pop('tech_names', None); rival.pop('civic_names', None)
        known = set(event.get('civics') or [])
        event['civic_tree'] = [dict(t=t, requires=needs, can_progress=t not in known and all(n in known for n in needs))
                               for t, needs in CIVICS]
        return super().state(event)

    def answered(self, orders):
        Watched.marks.append(hashlib.sha256(json.dumps(orders).encode()).hexdigest()[:16])
        super().answered(orders)


profile.Carried = Watched


def one(job):
    path, ways = job
    began = time.time()
    try:
        plan = profile.PLAN[path.name.split('--')[0]]
        made, marks, engines, rows = {}, {}, {}, {way: [] for way in ways}
        for way, (wasm, pages) in ways.items():
            Watched.marks = []
            made[way] = profile.prepare(wasm, path, plan, profile.unread())
            marks[way] = Watched.marks
            engines[way] = profile.engine(pages).globals()
        for turn in sorted(set.intersection(*(set(m) for m in made.values()))):
            counted = {}
            for way, g in engines.items():
                memory, asks = made[way][turn]
                g[b'restore'](memory)
                same, looks = 0, []
                for request, want, _ in asks:
                    g[b'fresh']()
                    same += g[b'asked'](request) == want
                    looks.append({k.decode(): v for k, v in g[b'PATHS'].items()})
                counted[way] = same, looks
            seconds = {way: [] for way in ways}
            for turnabout in range(4):
                for way, g in engines.items(): g[b'restore'](made[way][turn][0])
                took = {way: [] for way in ways}
                for i in range(min(len(m[turn][1]) for m in made.values())):
                    for way in (list(ways) if (i + turnabout) % 2 else list(ways)[::-1]):
                        took[way].append(engines[way][b'plain'](made[way][turn][1][i][0])[1])
                for way in ways: seconds[way].append(sum(took[way]))
            for way in ways:
                memory, asks = made[way][turn]
                same, looks = counted[way]
                paths = dict(sum(map(collections.Counter, looks), collections.Counter()))
                rows[way].append(dict(lane=path.name.split('--')[0], plan=plan, turn=turn, boards=len(asks), same=same,
                                      node_ms=[round(t, 1) for _, _, t in asks], lua_s=[round(min(seconds[way]), 4)],
                                      all_s=[round(s, 4) for s in seconds[way]], memory=len(memory),
                                      instructions=sum(paths.values()) * profile.EVERY, paths=paths, looks=looks))
        for way in ways:
            print(f'{way} {path.name[:40]} {len(marks[way])} answers, {len(rows[way])} positions, Lua equals wasm in '
                  f'{sum(r["same"] for r in rows[way])} of {sum(r["boards"] for r in rows[way])} ({time.time() - began:.0f} s)', flush=True)
        return path.name, marks, rows
    except Exception as error:
        print(f'{path.name}: {error!r}'[:1500], flush=True)
        return path.name, {way: [] for way in ways}, {way: [] for way in ways}


def main():
    import civ6_embedded_orders as embedded
    from civ6_control import planner
    import live_decisions
    OUT.mkdir(parents=True, exist_ok=True); REPORT.mkdir(exist_ok=True)
    began = time.time()

    def chunks(m):  # Without the renumbering, so that F[i] is the module's function i.
        yield from planner._image(m); yield from planner._functions(m); yield from planner._links(m)
    planner._chunks = chunks

    def made(way):
        wasm = OUT / f'{way}.wasm'
        embedded.build(wasm, 4, symbols=True)
        pages = OUT / f'pages_{way}'; pages.mkdir(exist_ok=True)
        texts = planner.render(wasm.read_bytes())
        for name, text in texts.items(): (pages / name).write_text(text)
        print(f'{way}: built and rendered by {time.time() - began:.0f} s, {len(wasm.read_bytes()):,} bytes of wasm with names, {sum(map(len, texts.values())):,} characters, '
              f'natives {sorted(planner.natives(planner.Module.read(wasm.read_bytes())).values())}', flush=True)
        return wasm, pages
    ways = {'mine': made('mine')}
    git('fetch', '--quiet', '--depth', '1', '--filter=blob:none', 'origin', BASE)
    changed = [line.split('\t') for line in git('diff', '--name-status', BASE, 'HEAD', '--', *CODE).splitlines()]
    print('this branch changes', changed, flush=True)
    for state, name in changed:
        if state == 'A': (ROOT / name).unlink()
        else: git('checkout', BASE, '--', name)
    ways['base'] = made('base')
    assert ways['mine'][0].read_bytes() != ways['base'][0].read_bytes()
    games = OUT / 'games'
    live_decisions.fetch_games(games, 1)
    lanes = {}
    for path in sorted(games.glob('*.gz')): lanes.setdefault(path.name.split('--')[0], path)
    paths = [path for lane, path in lanes.items() if lane in profile.PLAN]
    marks, rows = {}, collections.defaultdict(list)
    with multiprocessing.Pool(3) as pool:
        for game, m, r in pool.imap_unordered(one, [(path, ways) for path in paths], chunksize=1):
            for way in ways:
                marks[way, game] = m[way]; rows[way] += r[way]
    for way in ways:
        known = profile.names(ways[way][0].read_bytes())
        used = {int(i) for row in rows[way] for path in row['paths'] for i in path.split()}
        (REPORT / f'profile_{way}.json').write_text(json.dumps(dict(every=profile.EVERY, names={i: known.get(i, '?') for i in sorted(used)}, rows=rows[way])))
    total = apart = 0
    for path in paths:
        a, b = marks['mine', path.name], marks['base', path.name]
        differ = [i for i in range(max(len(a), len(b))) if a[i:i + 1] != b[i:i + 1]]
        total += len(b); apart += len(differ)
        print(f'UPKEEP answers {path.name[:40]}: {len(a)} and {len(b)}, {len(differ)} differ, first {differ[:3]}', flush=True)
    print(f'UPKEEP {apart} of {total:,} whole answers of the built-in planner differ', flush=True)
    before = {(r['lane'], r['turn']): r for r in rows['base']}
    for turn in (*profile.TURNS, None):
        pairs = [(before[r['lane'], r['turn']], r) for r in rows['mine'] if turn in (None, r['turn']) and (r['lane'], r['turn']) in before]
        if not pairs: continue
        a, b = (sum(p[i]['instructions'] for p in pairs) for i in (0, 1))
        s, t = (sum(sum(p[i]['lua_s']) for p in pairs) for i in (0, 1))
        m, n = (max(p[i]['memory'] for p in pairs) / 1e6 for i in (0, 1))
        print(f"UPKEEP {'all ' if turn is None else f'T{turn:3}'} positions {len(pairs)} {a / 1e6:9,.0f} -> {b / 1e6:9,.0f} M instructions ({100 * b / a - 100:+.2f}%), "
              f'{s:.1f} -> {t:.1f} s ({100 * t / s - 100:+.1f}%), largest memory {m:.1f} -> {n:.1f} MB', flush=True)
    print(f'done in {time.time() - began:.0f} s')


if __name__ == '__main__':
    main()
