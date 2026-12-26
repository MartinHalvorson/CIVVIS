// pairs.mjs A B ROUNDS : both engines play the same games by turns in one process each, thread time of games 2 and 3
import {spawnSync} from 'node:child_process';
const [,,a,b,rounds]=process.argv, me=new URL('./play.mjs',import.meta.url).pathname;
const run=(w,ros,seed)=>{const r=spawnSync(process.execPath,[me,w,String(seed),ros,'100','3'],{encoding:'utf8'}); if(r.status) throw new Error(r.stderr); return JSON.parse(r.stdout);};
const med=x=>[...x].sort((p,q)=>p-q)[x.length>>1], all=[], first=[];
const games=[['six',7311001],['default',8],['six',7],['default',9]];
for(let k=0;k<Number(rounds);k++) for(const [ros,seed] of games){
  const x=k%2?[run(b,ros,seed),run(a,ros,seed)].reverse():[run(a,ros,seed),run(b,ros,seed)];
  if(x[0].hash!==x[1].hash) console.log('GAMES DIFFER',ros,seed);
  all.push(x[1].later/x[0].later); first.push(x[1].first/x[0].first);
  console.log(ros,seed,x.map(v=>v.later.toFixed(0)).join(' v '),'ms later games, ratio',(x[1].later/x[0].later).toFixed(3));
}
console.log('B over A, later games: median',med(all).toFixed(4),'quarter to three quarters',[...all].sort((p,q)=>p-q)[all.length>>2].toFixed(3),[...all].sort((p,q)=>p-q)[(3*all.length)>>2].toFixed(3),'| first games: median',med(first).toFixed(4),'pairs',all.length);
