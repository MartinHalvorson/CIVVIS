"""Project coupled tournament diagnostics. Use only complete rows on the final pass."""
from package_study import *
from modelrun import get, validate, start
from priorrun import verify

def build(arms,n,dest):
 dest.mkdir(parents=True,exist_ok=True)
 common=validate(['old','contact','current'],allow_part=n==3)
 headers={}; results=[]; seats=[]; blocks=[]
 kept=['seed','seat','civ','player_target','win','alive','techs_researched','techs_boosted','civics_adopted','civics_inspired','tourists','domestic','rival_tourists']
 select=['players','width','height','turns','city_states','speed','map','baseline','randomize_civs','victories','all_seats','design','p_on','p_default_on','contested_field','native_competitions','victory_mask','difficulty','barbarian_difficulty','rivals','target_mix','player_contract','genes','families']
 h0,baseline=get('current')
 headers={k:h0[k] for k in select}
 headers['arms']={}
 headers['commit']='342f7659d859f774d910b0930709efd7103586d5'
 headers['defaults']=(d/'priorBase.txt').read_text().split()
 headers['gene_sha256']=h0['build']['genes_sha256']
 assert h0['genes']==h0['screened']
 for key in arms:
  h,rows=get(key)
  assert all(h[k]==h0[k]for k in select)
  assert h0['build']['genes_sha256']==h['build']['genes_sha256']
  selection=range(start,start+(3 if key=='priorBase'else n))
  if n!=3:assert len(rows)==len(selection)*6
  if key.startswith('prior'):assert set(verify(key,complete=n!=3))>=set(selection)
  elif key=='sources':
   assert h['prior']==h0['prior']
   assert all(all(v[t]==baseline[j][t] for t in ('civ','player_target','genome')) for j,v in rows.items())
  else:assert set(common[key])>=set(selection)
  meta=dict(binary_sha256=h['build']['binary_sha256'],prior=h['prior'])
  if key.startswith('prior'):
   meta['added']=sorted(set((d/(key+'.txt')).read_text().split())-set(headers['defaults']))
  headers['arms'][key]=meta
  for f in sorted((d/'model'/key).glob('*.meta')):
   if int(f.stem) not in selection:continue
   z=read(f);assert z['sha']==meta['binary_sha256']
   args=z['args']
   assert args.index('--quiet')==1
   flags=['TRIAL_'+q for q in z['flags']]
   blocks.append(dict(arm=key,first=int(f.stem),games=int(args[args.index('--games')+1]),jobs=int(args[args.index('--jobs')+1]),enable=' '.join(flags)))
  for seed in selection:
   x=[rows[seed,i] for i in range(6)]
   assert len(set((r['victory'],r['winner'],r['turn'])for r in x))==1
   win=[r for r in x if r['win']];assert len(win)<=1
   row=x[0]
   results.append(dict(arm=key,seed=seed,victory=row['victory'],winner=row['winner'],winner_target=win[0]['player_target']if win else None,turn=row['turn'],cpu_seconds=row['cpu_secs']))
   for r in x:
    old=baseline[seed,r['seat']]['genome']
    new=r['genome']
    assert len(new)==len(old)==len(h0['genes'])
    change=[i for i,(a,b)in enumerate(zip(old,new)) if a!=b]
    assert all(new[i]=='1'for i in change)
    # Bit i in left-to-right order, leading zeroes filled to header length.
    code=format(int(new,2),'x')if key=='current'else ''
    seats.append(dict(arm=key,**{k:r[k]for k in kept},control_hex=code,added=' '.join(map(str,change))))
 dump_csv(dest/'matches.csv',results)
 dump_csv(dest/'seats.csv',seats)
 dump_csv(dest/'blocks.csv',blocks)
 dump_json(dest/'design.json',headers)
 print('wrote',len(results),'tournament games,',len(seats),'seat records')
if __name__=='__main__':
 arms=['old','contact','current','priorBase','priorLate','priorBoth','sources']
 if sys.argv[1:]==['test']:
  build(arms[:4],3,d/'modeltest')
 else:
  build(arms,192,out/'tournament')
