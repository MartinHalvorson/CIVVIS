"""TEMPORARY, never merged. What the standard WebAssembly optimizer saves in the generated Lua.

One module, several ways through wasm-opt. Every way answers the same recorded boards; its answers are compared
with the untouched module's, and its Lua instructions and seconds are counted."""
import collections, hashlib, json, multiprocessing, os, re, subprocess, sys, tarfile, time, urllib.request
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tools'))
import planner_profile_tmp as profile
OUT, REPORT = profile.OUT, profile.REPORT
TURNS = profile.TURNS = (70, 140)
VERSION = 'version_134.a'
FEATURES = ['--mvp-features', '--enable-bulk-memory', '--enable-sign-ext', '--enable-mutable-globals', '--enable-nontrapping-float-to-int']
WAYS = {
    'as it is': None,
    'Os': ['-Os'],
    'Os, no inlining': ['--no-inline=*', '-Os'],
    'O3': ['-O3'],
    'O3, no inlining': ['--no-inline=*', '-O3'],
    'O2, few inlined': ['-O2', '--always-inline-max-function-size=2', '--one-caller-inline-max-function-size=20', '--flexible-inline-max-function-size=2'],
    'Os, shared parts': ['--local-cse', '-Os', '--local-cse', '--simplify-locals', '--coalesce-locals', '--vacuum'],
}


def optimizer():
    name = f'binaryen-{VERSION}-x86_64-linux.tar.gz'
    url = f'https://github.com/WebAssembly/binaryen/releases/download/{VERSION}/{name}'
    data = urllib.request.urlopen(url, timeout=120).read()
    want = urllib.request.urlopen(url + '.sha256', timeout=60).read().decode().split()[0]
    assert hashlib.sha256(data).hexdigest() == want, 'a damaged download'
    where = OUT / 'binaryen'; where.mkdir(parents=True, exist_ok=True)
    (where / name).write_bytes(data)
    with tarfile.open(where / name) as tar: tar.extractall(where, filter='data')
    return next(where.glob('*/bin/wasm-opt'))


COUNT = rb'''
    function counted(s) local n=0; debug.sethook(function() n=n+1 end,"",10007); local r=E:decide(s,function() end); debug.sethook(); return r,n*10007 end
'''


def one(job):
    way, path, wasm, pages = job
    try:
        plan = profile.PLAN[path.name.split('--')[0]]
        made = profile.prepare(wasm, path, plan, profile.unread())
        lua = profile.engine(pages); lua.execute(COUNT); g = lua.globals()
        rows = []
        for turn, (memory, asks) in sorted(made.items()):
            g[b'restore'](memory)
            same = instructions = 0
            for request, want, _ in asks:
                got, n = g[b'counted'](request)
                same += got == want; instructions += n
            g[b'restore'](memory)
            seconds = sum(g[b'plain'](request)[1] for request, _, _ in asks)
            rows.append(dict(way=way, game=path.name, turn=turn, boards=len(asks), same=same, instructions=instructions,
                             seconds=seconds, node=sum(t for _, _, t in asks), memory=len(memory),
                             answers=hashlib.sha256(b'|'.join(want for _, want, _ in asks)).hexdigest()))
        return rows
    except Exception as error:
        return [dict(way=way, game=path.name, error=repr(error)[:400])]


def main():
    import civ6_embedded_orders as embedded
    from civ6_control import planner
    import live_decisions
    OUT.mkdir(parents=True, exist_ok=True); REPORT.mkdir(exist_ok=True)
    began = time.time()
    base = OUT / 'named.wasm'
    embedded.build(base, 4, symbols=True)
    tool = optimizer()
    print(subprocess.check_output([tool, '--version'], text=True).strip(), f'after {time.time() - began:.0f} s', flush=True)
    games = OUT / 'games'
    live_decisions.fetch_games(games, 1)
    lanes = {}
    for path in sorted(games.glob('*.gz')): lanes.setdefault(path.name.split('--')[0], path)
    paths = [path for lane, path in lanes.items() if lane in profile.PLAN]
    jobs, ways = [], {}
    for way, flags in WAYS.items():
        key = re.sub(r'\W+', '_', way)
        wasm = base if flags is None else OUT / f'{key}.wasm'
        t = time.time()
        try:
            if flags is not None:
                subprocess.run([tool, base, '-g', *FEATURES, *flags, '-o', wasm], check=True, capture_output=True, text=True)
            spent = time.time() - t
            pages = OUT / f'pages_{key}'; pages.mkdir(exist_ok=True)
            texts = planner.render(wasm.read_bytes())
            for name, text in texts.items(): (pages / name).write_text(text)
        except Exception as error:
            print(f'WAY {way}: {error!r} {getattr(error, "stderr", "")}'[:1500], flush=True)
            continue
        ways[way] = dict(wasm=wasm.stat().st_size, lua=sum(map(len, texts.values())), pages=len(texts), optimizer_s=round(spent, 1))
        print(f'WAY {way}: {ways[way]} after {time.time() - began:.0f} s', flush=True)
        jobs += [(way, path, wasm, pages) for path in paths]
    with multiprocessing.Pool(3) as pool: rows = [row for part in pool.imap_unordered(one, jobs, chunksize=1) for row in part]
    (REPORT / 'wasmopt.json').write_text(json.dumps(dict(ways=ways, rows=rows)))
    for row in rows:
        if 'error' in row: print('WAY error', row, flush=True)
    known = {(row['game'], row['turn']): row for row in rows if row.get('way') == 'as it is' and 'error' not in row}
    for way in ways:
        mine = [row for row in rows if row['way'] == way and 'error' not in row]
        if not mine: continue
        total = lambda name, turn=None: sum(row[name] for row in mine if turn in (None, row['turn']))
        first = lambda name, turn=None: sum(known[row['game'], row['turn']][name] for row in mine if turn in (None, row['turn']))
        agree = sum(row['answers'] == known[row['game'], row['turn']]['answers'] for row in mine)
        print(f"WAY {way:18} positions {len(mine)}, boards {total('boards')}, Lua equals wasm {total('same')}, answers as before in {agree}; "
              + '; '.join(f"T{turn} instructions {100 * total('instructions', turn) / first('instructions', turn) - 100:+.1f}% seconds {100 * total('seconds', turn) / first('seconds', turn) - 100:+.1f}%" for turn in TURNS)
              + f"; all {total('instructions') / 1e6:,.0f} M ({100 * total('instructions') / first('instructions') - 100:+.1f}%), {total('seconds'):.1f} s ({100 * total('seconds') / first('seconds') - 100:+.1f}%), "
              + f"Node {total('node'):.0f} ms, memory {max(row['memory'] for row in mine) / 1e6:.1f} MB", flush=True)
    print(f'done in {time.time() - began:.0f} s')


if __name__ == '__main__':
    main()
