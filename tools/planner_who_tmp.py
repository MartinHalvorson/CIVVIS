"""TEMPORARY, never merged. Where the Lua instructions of the built-in planner go, by line of the generated Lua.

Every recorded live game is played by one named plan. The module plays up to a turn in Node, its memory
is loaded into the generated Lua, and the boards of that turn are answered under an instruction hook."""
import collections, gzip, json, multiprocessing, os, re, struct, subprocess, sys, time
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tools'))
from carry_out_tmp import Carried
OUT = ROOT / 'target/profile'
REPORT = ROOT / 'workshop-reports'
TURNS = (40, 70, 100, 140, 180, 220)
PLAN = {'science': 'moonshot', 'culture': 'tourist', 'diplomatic': 'swing', 'domination': 'siege',
        'religious': 'holy', 'civvis': 'jack', 'score': 'foundry'}
EVERY = 5003
RUNNER = r"""
const fs=require("fs");
const e=new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(process.argv[1]))).exports;
function read(n){const b=Buffer.alloc(n);for(let i=0;i<n;){const g=fs.readSync(0,b,i,n-i,null);if(!g)process.exit(i?1:0);i+=g;}return b;}
function put(b){for(let i=0;i<b.length;){i+=fs.writeSync(1,b,i,b.length-i);}}
while(true){
  const n=read(4).readUInt32LE();
  if(n===0xffffffff){const s=Buffer.alloc(4);s.writeUInt32LE(e.memory.buffer.byteLength);put(s);put(Buffer.from(e.memory.buffer));continue;}
  const bytes=read(n),start=e.input(n);new Uint8Array(e.memory.buffer,start,n).set(bytes);
  const t0=process.hrtime.bigint();const ptr=e.decide(n),len=e.output_len();const t=Number(process.hrtime.bigint()-t0);
  const h=Buffer.alloc(12);h.writeUInt32LE(len,0);h.writeDoubleLE(t,4);put(h);put(Buffer.from(e.memory.buffer,ptr,len));
}
"""


def unread():
    text = (ROOT / 'tools/civ6_control/mod/CivvisSoloEmbedded.lua').read_text()
    kinds = re.search(r'for kind in \(\[\[(.*?)\]\]\)', text, re.S)[1].split()
    assert len(kinds) > 15, kinds
    return set(kinds)


def frames(path, plan, dropped, own):
    pending = bytearray()
    last, seat = None, 0
    for line in gzip.open(path, 'rb'):
        state = b'"kind":"state"' in line or b'"kind": "state"' in line
        if not state:
            kind = re.search(rb'"kind": ?"(\w+)"', line)
            if kind and kind[1].decode() in dropped:
                continue
        if not state:
            pending += line
        if b'"seat"' in line and not state:
            row = json.loads(line)
            if row.get('kind') == 'seat':
                seat = row.get('local_player', 0)
        if not state:
            continue
        row = json.loads(line)
        stamp = (row['turn'], row.get('frame', 0))
        if stamp == last:
            continue
        pending += json.dumps(own.state(row), separators=(',', ':')).encode() + b'\n'
        if last and stamp < last:
            return
        last = stamp
        head = dict(seat=seat, turn=stamp[0], frame=stamp[1], plan='workshop:' + plan, format='tsv')
        yield head, json.dumps(head, separators=(',', ':')).encode() + b'\n' + bytes(pending)
        pending.clear()


def names(b):
    def leb(p):
        r = s = 0
        while True:
            c = b[p]; p += 1; r |= (c & 127) << s; s += 7
            if c < 128: return r, p
    p, out = 8, {}
    while p < len(b):
        t = b[p]; n, p = leb(p + 1); e = p + n
        if t == 0:
            k, q = leb(p); nm = b[q:q + k]; q += k
            if nm == b'name':
                while q < e:
                    s = b[q]; m, q = leb(q + 1); z = q + m
                    if s == 1:
                        c, q = leb(q)
                        for _ in range(c):
                            i, q = leb(q); l, q = leb(q); out[i] = b[q:q + l].decode(errors='replace'); q += l
                    q = z
        p = e
    return out


def prepare(wasm, path, plan, dropped):
    """turn -> (memory before its first board, [(request, answer, ms)])"""
    p = subprocess.Popen(['node', '-e', RUNNER, str(wasm)], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    def ask(req):
        p.stdin.write(struct.pack('<I', len(req)) + req); p.stdin.flush()
        n, t = struct.unpack('<Id', p.stdout.read(12))
        return p.stdout.read(n), t / 1e6
    made, own = {}, Carried()
    def orders(text):
        for line in text.decode().split('\n')[1:]:
            if line:
                kind, subject, verb, x, y = line.split('\t')
                yield dict(kind=kind, subject=subject or None, verb=verb or None,
                           x=int(x) if x else None, y=int(y) if y else None)
    for head, request in frames(path, plan, dropped, own):
        turn = head['turn']
        if turn > max(TURNS): break
        if turn in TURNS and turn not in made:
            p.stdin.write(struct.pack('<I', 0xffffffff)); p.stdin.flush()
            n, = struct.unpack('<I', p.stdout.read(4))
            made[turn] = (p.stdout.read(n), [])
        answer, ms = ask(request)
        own.answered(list(orders(answer)))
        if turn in made: made[turn][1].append((request, answer, ms))
    p.stdin.close(); p.wait()
    return made


def engine(pages):
    import lupa.lua51 as lupa
    lua = lupa.LuaRuntime(encoding=None, unpack_returned_tuples=True)
    lua.execute(b'local dofile=dofile; function include(name) dofile("' + str(pages).encode() + b'/"..name..".lua") end')
    lua.execute(b'include("CivvisPlanner")')
    lua.execute(rb'''
    local function up(f,want) for i=1,60 do local n,v=debug.getupvalue(f,i); if not n then return end; if n==want then return v end end end
    function restore(s)
        E=nil; collectgarbage("collect")
        E=CivvisPlanner.new(0); local m=E.memory; local M=up(E.decide,"M")
        local pages=#s/65536
        if pages>m.size then assert(M.grow(m,pages-m.size)~=4294967295) end
        for i=0,pages-1 do M.write(m,i*65536,s:sub(i*65536+1,i*65536+65536)) end
    end
    PATHS={}
    local info=debug.getinfo
    local function hook()
        local a=info(2,"Sl"); local k=a.source.."|"..a.currentline
        PATHS[k]=(PATHS[k] or 0)+1
    end
    function asked(s) debug.sethook(hook,"",EVERY); local r=E:decide(s,function() end); debug.sethook(); return r end
    function plain(s) local b=os.clock(); local r=E:decide(s,function() end); return r,os.clock()-b end
    function fresh() PATHS={} end
    '''.replace(b'EVERY', str(EVERY).encode()))
    return lua


OPS = ("MOVE LOADK LOADBOOL LOADNIL GETUPVAL GETGLOBAL GETTABLE SETGLOBAL SETUPVAL SETTABLE NEWTABLE SELF ADD SUB MUL DIV MOD POW UNM NOT LEN "
       "CONCAT JMP EQ LT LE TEST TESTSET CALL TAILCALL RETURN FORLOOP FORPREP TFORLOOP SETLIST CLOSE CLOSURE VARARG").split()


def by_line(page):
    """line -> how many instructions of each kind stand on it"""
    import lupa.lua51 as lupa
    lua = lupa.LuaRuntime(encoding=None)
    b = lua.eval(b'function(f) return string.dump(assert(loadfile(f))) end')(str(page).encode())
    assert b[:5] == b'\x1bLua\x51' and b[7:11] == b'\x04\x08\x04\x08', b[:12]
    at, out = 12, {}
    def u32():
        nonlocal at
        v = struct.unpack_from('<I', b, at)[0]; at += 4; return v
    def text():
        nonlocal at
        n = struct.unpack_from('<Q', b, at)[0]; at += 8 + n
    def function():
        nonlocal at
        text(); u32(); u32(); at += 4
        n = u32(); code = struct.unpack_from(f'<{n}I', b, at); at += 4 * n
        for _ in range(u32()):
            kind = b[at]; at += 1
            if kind == 1: at += 1
            elif kind == 3: at += 8
            elif kind == 4: text()
            else: assert kind == 0, kind
        for _ in range(u32()): function()
        n = u32(); lines = struct.unpack_from(f'<{n}I', b, at); at += 4 * n
        for w, line in zip(code, lines):
            row = out.setdefault(line, {}); op = OPS[w & 63]; row[op] = row.get(op, 0) + 1
        for _ in range(u32()): text(); u32(); u32()
        for _ in range(u32()): text()
    sys.setrecursionlimit(10000)
    function()
    assert at == len(b), (at, len(b))
    return out


def one(job):
    path, wasm, pages = job
    lane = path.name.split('--')[0]
    plan = PLAN[lane]
    began = time.time()
    made = prepare(wasm, path, plan, unread())
    lua = engine(pages); g = lua.globals()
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
        rows.append(dict(lane=lane, plan=plan, turn=turn, boards=len(asks), same=same, node_ms=[round(t, 1) for _, _, t in asks],
                         lua_s=seconds, memory=len(memory), instructions=sum(paths.values()) * EVERY, paths=paths, looks=looks))
        print(f'{lane:11} {plan:9} T{turn:3} boards {len(asks)} same {same} memory {len(memory) / 1e6:5.1f} MB node {sum(t for _, _, t in asks):6.0f} ms '
              f'lua {sum(seconds):6.2f} s {rows[-1]["instructions"] / 1e6:8.1f} M instructions  ({time.time() - began:.0f} s)', flush=True)
    return rows


def main():
    import civ6_embedded_orders as embedded
    from civ6_control import planner
    import live_decisions
    OUT.mkdir(parents=True, exist_ok=True); REPORT.mkdir(exist_ok=True)
    began = time.time()
    wasm = OUT / 'named.wasm'
    embedded.build(wasm, 4, symbols=True)
    print(f'built in {time.time() - began:.0f} s', flush=True)
    planner._compact = lambda code: code
    pages = OUT / 'pages'; pages.mkdir(exist_ok=True)
    for name, text in planner.render(wasm.read_bytes()).items(): (pages / name).write_text(text)
    print(f'rendered by {time.time() - began:.0f} s', flush=True)
    games = OUT / 'games'
    if not games.is_dir(): live_decisions.fetch_games(games, 1)
    jobs = [(path, wasm, pages) for path in sorted(games.glob('*.gz')) if path.name.split('--')[0] in PLAN]
    print(len(jobs), 'games', [p.name for p, _, _ in jobs], flush=True)
    with multiprocessing.Pool(3) as pool: rows = [row for one_game in pool.imap_unordered(one, jobs) for row in one_game]
    lines = collections.Counter(); per = {}
    for row in rows:
        turn = per.setdefault(row['turn'], collections.Counter())
        for key, n in row['paths'].items(): lines[key] += n; turn[key] += n
    total = sum(lines.values())
    book, texts, ops = {}, {}, collections.Counter()
    for key in lines:
        name, line = key.rsplit('|', 1)
        name = name.lstrip('@').rsplit('/', 1)[-1]
        if name not in book:
            f = pages / name
            book[name] = (f.read_text(encoding='latin-1').split('\n'), by_line(f)) if f.is_file() else None
        if book[name] is None: texts[key] = [name, {}]; continue
        text, mix = book[name][0][int(line) - 1], book[name][1].get(int(line), {})
        texts[key] = [text, mix]
    for key, n in lines.items():
        mix = texts[key][1]; size = sum(mix.values())
        for op, k in mix.items(): ops[op] += n * k / size
        if not size: ops['unknown'] += n
    print('dynamic share of each opcode')
    for op, n in ops.most_common(): print(f'  {op:10} {100 * n / total:5.2f}%')
    same = {}
    for key, n in lines.items():
        text, mix = texts[key]
        row = same.setdefault(text, [0, sum(mix.values()), mix]); row[0] += n
    top = sorted(same.items(), key=lambda kv: -kv[1][0])
    (REPORT / 'lines.json').write_text(json.dumps(dict(every=EVERY, total=total, ops=ops, lines=[[t, *r] for t, r in top[:80000]],
        rest=sum(r[0] for _, r in top[80000:]), rows=[{k: v for k, v in row.items() if k not in ('paths', 'looks')} for row in rows])))
    (REPORT / 'places.json').write_text(json.dumps(dict(places=[[k.rsplit('/', 1)[-1], n] for k, n in lines.most_common(60000)])))
    print(f'done in {time.time() - began:.0f} s')


if __name__ == '__main__':
    main()
