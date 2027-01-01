// play.mjs ENGINE SEED ROSTER GAMES TURNS : plays the site's game GAMES times; prints one JSON line
import {readFileSync} from 'node:fs'; import {createHash} from 'node:crypto';
const [, , path, seedText, roster, gamesText, turnsText='251', topo='planet'] = process.argv;
const seed = Number(seedText), limit = Number(turnsText);
const {instance} = await WebAssembly.instantiate(readFileSync(path), {});
const w = instance.exports, enc = new TextEncoder(), dec = new TextDecoder();
const cpu = () => { const c = process.threadCpuUsage(); return (c.user + c.system) / 1000; };
let ms = 0;
function ask(method, p, body, raw) {
  const r = enc.encode(JSON.stringify({method, path: p, body: body ? JSON.stringify(body) : '', seed}));
  const at = w.civvis_alloc(r.length); new Uint8Array(w.memory.buffer, at, r.length).set(r);
  const t0 = cpu(); const a = w.civvis_request(at, r.length); ms = cpu() - t0;
  const n = new DataView(w.memory.buffer).getUint32(a, true);
  const text = dec.decode(new Uint8Array(w.memory.buffer, a + 4, n)); w.civvis_free(a, n + 4);
  if (raw) return text; const v = JSON.parse(text); if (v.error) throw new Error(v.error); return v;
}
const worlds = {default:{num_players:4,num_city_states:6,width:75,height:32,map_script:'tenins_ball'}, six:{num_players:6,num_city_states:9,width:74,height:46,map_script:'continents'}, eight:{num_players:8,num_city_states:12,width:84,height:54,map_script:'continents'}};
const drop = ['server_commit','server_commit_time','server_built_at','server_instance','server_artifact_bytes','turn_compute_ms'];
let out; const perTurn = [];
for (let g = 0; g < Number(gamesText); g++) {
  ask('POST', '/new', {seed, ...worlds[roster], map_topology: topo, game_speed:'online', max_turns:250, spectate:true, paused:false, force:true});
  ask('POST', '/pace', {ms:0, paused:false});
  let s = ask('GET', '/state?painted=&viewer=h&think=0'), cur = s.ai_reasoning?.cursor ?? 0, early = 0, late = 0, nl = 0;
  const h = createHash('sha256'); const times = []; perTurn.push(times);
  while (!s.finished && s.turn < limit) {
    const held = `${s.seed}:${s.turn}:0:${s.frame_sequence}`;
    const n = ask('GET', `/state?painted=&viewer=h&have=${held}&think=${cur}`); const t = ms; times.push([n.turn, +t.toFixed(3)]);
    if (n.turn > 100) { late += t; nl++; } else early += t;
    cur = n.ai_reasoning?.cursor ?? cur; for (const k of drop) delete n[k];
    if (g === 0) h.update(JSON.stringify(n));
    s = n;
  }
  const save = createHash('sha256').update(ask('GET', '/save', undefined, true)).digest('hex').slice(0, 12);
  out = {seed, roster, turn: s.turn, victory: s.victory_type, frames: g === 0 ? h.digest('hex').slice(0, 12) : out.frames, save, early: +early.toFixed(1), late: +late.toFixed(1), lateTurns: nl};
}
console.log(JSON.stringify({...out, perTurn}));
