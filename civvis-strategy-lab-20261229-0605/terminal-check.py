from watch_source import LAB,read,digest,game,norm
import json,subprocess as sp,os
from pathlib import Path
def faith(s,bel):
 return {civ:[c[1]for c in cities if c[3]==bel]for pid,civ,alive,own,cities in s['nations']if alive}
def inspect(label,seed,arm):
 root=LAB/label;d=LAB/'terminal'/('bundle-'+arm);wb=read(d/'manifest.json')
 m=read(root/'manifest.json');i=seed-m['start'];n=m['n'];key=16*(i%(n//16))
 orig=root/f'{arm}-{key:03d}.jsonl';assert digest(orig)==orig.with_suffix('.sha256').read_text().strip()
 opts=read(orig.with_suffix('.cmd'));p=d/str(seed);p.mkdir(exist_ok=True)
 assert wb['app']==m['arms'][opts[0]] and digest(d/'watch')==wb['observer']
 out=p/'game.jsonl'
 opts[0]=str(d/'watch');opts[opts.index('--out')+1]=str(out);opts[opts.index('--slice')+1]=f'{i}/{n}';opts[opts.index('--journal')+1]=str(seed)
 if not (p/'terminal.json').exists():
  with open(p/'check.log','w')as stream:sp.run(opts,env={**os.environ,'OBSERVE_ECON':str(p)},stdout=stream,stderr=stream,check=True)
 a=game(orig,seed);b=game(out,seed)
 suffix=f'.journal.{seed}.txt'
 assert norm(a)==norm(b) and digest(Path(str(out)+suffix))==digest(Path(str(orig)+suffix))
 record=read(p/'terminal.json');assert record['seed']==seed and record['seat']==list(map(json.loads,out.open()))[-1]['seat'] and record['turn']==a['turn'] and any(pid==a['seat'] and civ==a['civ'] for pid,civ,*_ in record['nations'])
 first=LAB/f'measured-boards/{label}/{seed}-{arm}/{seed}-{a["seat"]}.jsonl'
 data=list(map(json.loads,first.open()))
 final=faith(record,'Buddhism');older=faith(data[-1],'Buddhism')
 print(arm,'turns',a['turn'],data[-1]['turn'],record['turn'],'final',{k:len(v)for k,v in final.items()})
 print('Phoenicia',older['Phoenicia'],final['Phoenicia'])
 print('spreads',[(i,pid,u)for i,(pid,u)in enumerate(record['actions_reversed'])if 'Spread'in u or 'Theological'in u][:5])
 return record
for arm in ['test','base']:inspect('bundle-whole',1870800034,arm)
