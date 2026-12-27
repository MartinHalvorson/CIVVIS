"""TEMPORARY, never merged. Which engine functions the Lua instructions belong to, line by line, and who calls each helper.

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
    local e0=CivvisPlanner.new(0)
    local F=up(e0.decide,"F")
    local who={}; for i=0,200000 do if F[i] then who[F[i]]=i end end
    e0=nil
    PATHS={}
    local info,concat=debug.getinfo,table.concat
    local function add(k) PATHS[k]=(PATHS[k] or 0)+1 end
    local function hook()
        local a=info(2,"fSl"); local w=who[a.func]
        if w and a.source:find("CivvisPlanner%d") then add("L|"..w.."|"..a.source:match("CivvisPlanner%d+").."|"..a.currentline) return end
        -- A helper, or one of the engine's functions written by hand: who asked for it?
        local h=w and "F"..w or tostring(a.linedefined)
        local at,first,s,n=w and 3 or 3,nil,{},0
        for l=at,40 do
            local b=info(l,"fSl"); if not b then break end
            local v=who[b.func]
            if v then
                if not first then first=v.."|"..(b.source:match("CivvisPlanner%d+") or "CivvisPlanner").."|"..b.currentline end
                n=n+1; s[n]=v; if n==7 then break end
            end
        end
        add("H|"..h.."|"..(first or "-1||0")); add("C|"..h.."|"..concat(s," "))
    end
    function asked(s) debug.sethook(hook,"",EVERY); local r=E:decide(s,function() end); debug.sethook(); return r end
    function plain(s) local b=os.clock(); local r=E:decide(s,function() end); return r,os.clock()-b end
    function fresh() PATHS={} end
    '''.replace(b'EVERY', str(EVERY).encode()))
    return lua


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
    # Without the renumbering, so that F[i] is the module's function i.
    def chunks(m):
        yield from planner._image(m); yield from planner._functions(m); yield from planner._links(m)
    planner._chunks = chunks
    pages = OUT / 'pages'; pages.mkdir(exist_ok=True)
    for name, text in planner.render(wasm.read_bytes()).items(): (pages / name).write_text(text)
    print(f'rendered by {time.time() - began:.0f} s', flush=True)
    games = OUT / 'games'
    if not games.is_dir(): live_decisions.fetch_games(games, 1)
    jobs = [(path, wasm, pages) for path in sorted(games.glob('*.gz')) if path.name.split('--')[0] in PLAN]
    print(len(jobs), 'games', [p.name for p, _, _ in jobs], flush=True)
    with multiprocessing.Pool(3) as pool: rows = [row for one_game in pool.imap_unordered(one, jobs) for row in one_game]
    known = names(wasm.read_bytes())
    book = {}
    def text(page, line):
        if page not in book:
            f = pages / (page + '.lua'); book[page] = f.read_text(encoding='latin-1').split('\n') if f.is_file() else ['']
        return book[page][int(line) - 1] if 0 < int(line) <= len(book[page]) else ''
    lines, helpers, chains = collections.Counter(), collections.Counter(), collections.Counter()
    for row in rows:
        for key, n in row['paths'].items():
            kind, rest = key.split('|', 1)
            if kind == 'L': f, page, line = rest.split('|'); lines[int(f), text(page, line)] += n
            elif kind == 'H':
                h, f, page, line = rest.split('|'); helpers[h, int(f), text(page, line)] += n
            else: h, chain = rest.split('|'); chains[h, chain] += n
    total = sum(lines.values()) + sum(helpers.values())
    print('all samples', total, 'in helpers', sum(helpers.values()))
    title = {h: (known.get(int(h[1:]), '?') if h[0] == 'F' else text('CivvisPlanner', h)) for h, _, _ in helpers}
    used = {f for f, _ in lines} | {f for _, f, _ in helpers} | {int(i) for _, c in chains for i in c.split()}
    (REPORT / 'who.json').write_text(json.dumps(dict(every=EVERY, total=total, title=title, names={i: known.get(i, '?') for i in sorted(used)},
        lines=[[f, t, n] for (f, t), n in lines.most_common(90000)], helpers=[[h, f, t, n] for (h, f, t), n in helpers.most_common(60000)],
        chains=[[h, c, n] for (h, c), n in chains.most_common(60000)],
        rows=[{k: v for k, v in row.items() if k not in ('paths', 'looks')} for row in rows])))
    by = collections.Counter()
    for (h, _, _), n in helpers.items(): by[h] += n
    for h, n in by.most_common(30): print(f'{100 * n / total:5.2f}%  {title[h][:110]}')
    print(f'done in {time.time() - began:.0f} s')


if __name__ == '__main__':
    main()
