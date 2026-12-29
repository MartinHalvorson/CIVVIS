from variants import *
d=LAB/'feudal-pilot';m=json.loads((d/'manifest.json').read_text());seed=m['start_seed'];exe=LAB/'gene_screen.builder-model'
old=game_rows(d/'arm_baseline.jsonl')[seed];new={}
for mode in sys.argv[1:]:
 out=LAB/('walk-'+mode+'.jsonl');log=LAB/('walk-'+mode+'-detail.log');env=dict(os.environ,WALK_TRACE='1')
 if mode=='wait':env['EXPERIMENT_REPAIR_WAIT']='1'
 if mode=='budget':env['EXPERIMENT_DISTRICT_BUDGET']='1'
 if mode in ('control','budget'):env['TRACE_BUDGET']='1'
 if not out.exists():
  with log.open('w') as f:subprocess.run([str(exe),'--games',str(m['games']),'--slice','0/'+str(m['games']),'--start-seed',str(seed),'--jobs','1','--deployment-genome','--live-genome',str(d/'genome_baseline.txt'),'--out',str(out),'--quiet','--journal',str(seed),*m['profile_args']],env=env,stdout=f,stderr=subprocess.STDOUT,check=True)
 a=game_rows(out)[seed]
 assert all(a[k]==old[k] for k in ['seat','game','civ','player_target','starting_land','genome'])
 if mode=='control':assert norm(old)==norm(a)
 print(mode,a['seat'],a['civ'],a['victory'],a['turn'],a['win'],'equals control',norm(old)==norm(a))
 for l in log.read_text().splitlines():
  if l.startswith('ACTUAL ') and ' p5 ' in l and '(17, 9)' in l:print(l)
 if mode in ['control','budget']:
  records=[l.split()[1:] for l in log.read_text().splitlines() if l.startswith('BUDGET ') and l.split()[2]=='5']
  flips={tuple(q[:4]):q[4:] for q in records if q[-2]!=q[-1]}
  print(len(records),'choices, unique city-turn-family budget changes',len(flips),'first',list(flips.items())[:2])
