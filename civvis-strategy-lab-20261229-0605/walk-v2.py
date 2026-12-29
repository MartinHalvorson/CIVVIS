from variants import *
n='feudal-pilot'
d=LAB/n;out=LAB/'walk-v2.jsonl';exe=LAB/'board-study/target/games/gene_screen'
m=json.load((d/'manifest.json').open());seed=m['start_seed']
subprocess.run([str(exe),'--games','1','--start-seed',str(seed),'--jobs','1','--deployment-genome','--live-genome',str(d/'genome_baseline.txt'),'--out',str(out),'--quiet',*m['profile_args']],env=dict(os.environ,WALK_TRACE='1'),check=True)
a=game_rows(d/'arm_baseline.jsonl')[seed];b=game_rows(out)[seed];assert norm(a)==norm(b),(a['seat'],b['seat'])
print('Unchanged finish, milestones and turn trace',n,seed,a['seat'])
