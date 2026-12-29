from variants import *
d=LAB/'feudal-pilot';m=json.loads((d/'manifest.json').read_text());seed=m['start_seed'];assert seed==1862925000
base,exps=[game_rows(LAB/('walk-'+mode+'.jsonl'))[seed] for mode in ('control','wait')]
root=LAB/'repair-exact';root.mkdir(exist_ok=True);report=[]
for name,exe,prior in [('base',LAB/'repair-pre/target/ci/gene_screen',base),('test',pathlib.Path('target/ci/gene_screen').resolve(),exps)]:
 path=root/(name+'.jsonl'); args=[str(exe),'--games',str(m['games']),'--slice','0/'+str(m['games']),'--start-seed',str(seed),'--jobs','1','--deployment-genome','--live-genome',str(d/'genome_baseline.txt'),'--out',str(path),'--quiet','--journal',str(seed),*m['profile_args']]
 if not path.exists():
  with (root/(name+'.log')).open('w') as log:subprocess.run(args,check=True,stdout=log,stderr=subprocess.STDOUT)
 a=game_rows(path)[seed]
 assert all(a[k]==base[k] for k in ['seat','game','civ','player_target','starting_land'])
 diff=[k for k in norm(a).keys()|norm(prior).keys() if a.get(k)!=prior.get(k)]
 journal=pathlib.Path(str(path)+'.journal.'+str(seed)+'.txt')
 lines=[l for l in journal.read_text().splitlines() if 'pillaged iron' in l]
 print(name,a['civ'],a['turn'],a['victory'],a['win'],'diff with pilot',diff,len(lines),lines[:4])
 report.append(dict(args=args,exe=digest(exe),games=digest(path),journal=digest(journal),compare=diff,civ=a['civ'],turn=a['turn'],win=a['win'],iron=lines))
(root/'report.json').write_text(json.dumps(report,indent=2))
