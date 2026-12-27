"""TEMPORARY, never merged. The built-in planner before and after this branch, on the same recorded games: every
answer up to turn 220 compared, and where the Lua instructions of all looks of six turns go."""
import collections, hashlib, json, multiprocessing, subprocess, sys, time
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tools'))
import planner_profile_tmp as profile
OUT, REPORT = profile.OUT, profile.REPORT
BASE = 'a9645290b8e574c24cb6237dbef7592a3199f880'
CODE = ['src', 'crates', 'data', 'Cargo.toml', 'Cargo.lock', 'build.rs']


def git(*words):
    return subprocess.run(['git', *words], cwd=ROOT, check=True, capture_output=True, text=True).stdout


class Watched(profile.Carried):
    """Carries the rival's orders out, and keeps a mark of every answer that comes by."""
    marks = None

    def answered(self, orders):
        Watched.marks.append(hashlib.sha256(json.dumps(orders).encode()).hexdigest()[:16])
        super().answered(orders)


profile.Carried = Watched


def one(job):
    way, path, wasm, pages = job
    began = time.time()
    try:
        Watched.marks = []
        plan = profile.PLAN[path.name.split('--')[0]]
        made = profile.prepare(wasm, path, plan, profile.unread())
        marks = Watched.marks
        lua = profile.engine(pages); g = lua.globals()
        rows = []
        for turn, (memory, asks) in sorted(made.items()):
            g[b'restore'](memory)
            same, looks = 0, []
            for request, want, _ in asks:
                g[b'fresh']()
                same += g[b'asked'](request) == want
                looks.append({k.decode(): v for k, v in g[b'PATHS'].items()})
            paths = dict(sum(map(collections.Counter, looks), collections.Counter()))
            g[b'restore'](memory)
            seconds = [round(g[b'plain'](request)[1], 3) for request, _, _ in asks]
            rows.append(dict(lane=path.name.split('--')[0], plan=plan, turn=turn, boards=len(asks), same=same,
                             node_ms=[round(t, 1) for _, _, t in asks], lua_s=seconds, memory=len(memory),
                             instructions=sum(paths.values()) * profile.EVERY, paths=paths, looks=looks))
        print(f'{way} {path.name[:40]} {len(marks)} answers, {len(rows)} positions, Lua equals wasm in '
              f'{sum(r["same"] for r in rows)} of {sum(r["boards"] for r in rows)} ({time.time() - began:.0f} s)', flush=True)
        return way, path.name, marks, rows
    except Exception as error:
        print(f'{way} {path.name}: {error!r}'[:1500], flush=True)
        return way, path.name, [], []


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
        print(f'{way}: built and rendered by {time.time() - began:.0f} s, {sum(map(len, texts.values())):,} characters', flush=True)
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
    jobs = [(way, path, *ways[way]) for path in paths for way in ways]
    marks, rows = {}, collections.defaultdict(list)
    with multiprocessing.Pool(3) as pool:
        for way, game, m, r in pool.imap_unordered(one, jobs, chunksize=1):
            marks[way, game] = m; rows[way] += r
    for way in ways:
        known = profile.names(ways[way][0].read_bytes())
        used = {int(i) for row in rows[way] for path in row['paths'] for i in path.split()}
        (REPORT / f'profile_{way}.json').write_text(json.dumps(dict(every=profile.EVERY, names={i: known.get(i, '?') for i in sorted(used)}, rows=rows[way])))
    total = apart = 0
    for path in paths:
        a, b = marks['mine', path.name], marks['base', path.name]
        differ = [i for i in range(max(len(a), len(b))) if a[i:i + 1] != b[i:i + 1]]
        total += len(b); apart += len(differ)
        print(f'KEPT answers {path.name[:40]}: {len(a)} and {len(b)}, {len(differ)} differ, first {differ[:3]}', flush=True)
    print(f'KEPT {apart} of {total:,} whole answers of the built-in planner differ', flush=True)
    before = {(r['lane'], r['turn']): r for r in rows['base']}
    for turn in (*profile.TURNS, None):
        pairs = [(before[r['lane'], r['turn']], r) for r in rows['mine'] if turn in (None, r['turn']) and (r['lane'], r['turn']) in before]
        if not pairs: continue
        a, b = (sum(p[i]['instructions'] for p in pairs) for i in (0, 1))
        s, t = (sum(sum(p[i]['lua_s']) for p in pairs) for i in (0, 1))
        m, n = (max(p[i]['memory'] for p in pairs) / 1e6 for i in (0, 1))
        print(f"KEPT {'all ' if turn is None else f'T{turn:3}'} positions {len(pairs)} {a / 1e6:9,.0f} -> {b / 1e6:9,.0f} M instructions ({100 * b / a - 100:+.2f}%), "
              f'{s:.1f} -> {t:.1f} s ({100 * t / s - 100:+.1f}%), largest memory {m:.1f} -> {n:.1f} MB', flush=True)
    print(f'done in {time.time() - began:.0f} s')


if __name__ == '__main__':
    main()
