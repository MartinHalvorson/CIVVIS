// wplay.mjs WASM SEED ROSTER TURNS GAMES : plays one game GAMES times over to turn TURNS, prints a hash of its save
import {readFileSync} from 'node:fs'; import {createHash} from 'node:crypto';
const [,,path,seedArg,roster,turns,games]=process.argv; const seed=Number(seedArg);
const worlds={default:{num_players:4,num_city_states:6,width:75,height:32,map_script:'tenins_ball'},six:{num_players:6,num_city_states:9,width:74,height:46,map_script:'continents'}};
const {instance}=await WebAssembly.instantiate(readFileSync(path),{}); const e=instance.exports, enc=new TextEncoder(), dec=new TextDecoder();
function ask(method,p,body,raw){const r=enc.encode(JSON.stringify({method,path:p,body:body===undefined?'':JSON.stringify(body),seed})); const at=e.civvis_alloc(r.length); new Uint8Array(e.memory.buffer,at,r.length).set(r); const a=e.civvis_request(at,r.length); const n=new DataView(e.memory.buffer).getUint32(a,true); const b=new Uint8Array(e.memory.buffer,a+4,n); const t=raw?createHash('sha256').update(b).digest('hex').slice(0,12):dec.decode(b); e.civvis_free(a,n+4); return raw?t:JSON.parse(t);}
let out; const ts=[];
for(let k=0;k<Number(games);k++){ const c0=process.cpuUsage(), t0=performance.now();
  ask('POST','/new',{seed,...worlds[roster],map_topology:'planet',game_speed:'online',max_turns:250,spectate:true,paused:false,force:true});
  ask('POST','/pace',{ms:0,paused:false}); let s=ask('GET','/state?painted=&viewer=h&think=0'); let cur=s.ai_reasoning?.cursor??0;
  while(!s.finished&&s.turn<=Number(turns)){const held=`${s.seed}:${s.turn}:${s.finished?1:0}:${s.frame_sequence}`; s=ask('GET',`/state?painted=&viewer=h&have=${held}&think=${cur}`); cur=s.ai_reasoning?.cursor??cur;}
  ts.push(performance.now()-t0); out=s.turn+' '+ask('GET','/save',undefined,true);
}
console.log(JSON.stringify({hash:out,first:ts[0],later:Math.min(...ts.slice(1))}));
