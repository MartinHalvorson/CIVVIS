import pathlib,os,json,re,collections,sys
lab=pathlib.Path(os.environ['LAB'])
def inspect(n,arm):
 r=lab/'observe'/n;d=r/arm
 records=[];tally=collections.Counter()
 for pf in sorted(d.glob('*.jsonl')):
  seed=int(pf.name.split('-')[0]); j=r/(arm+'.jsonl.journal.'+str(seed)+'.txt')
  if not j.exists():continue
  log=j.read_text();events=collections.defaultdict(list)
  for t,res in re.findall(r'^t(\d+) p\d+ Expansion Builder repairs pillaged (\w+) improvement',log,flags=re.M):events[res].append(int(t))
  snapshots={v['turn']:v for v in map(json.loads,pf.open())}
  tally['games']+=1
  for res,turns in events.items():
   tally['actions']+=len(turns)
   groups=[]
   for t in sorted(set(turns)):
    if groups and groups[-1][-1]==t-1:groups[-1].append(t)
    else:groups.append([t])
   for group in groups:
    if len(group)<5:continue
    sets=[];byid=collections.defaultdict(list)
    for t in group:
     v=snapshots.get(t,{})
     sets.append({tuple(pos) for c in v.get('cities',[]) for pos,imp,pil,material in c['improved'] if pil and material==res})
     for uid,pos,charges,moves in v.get('builders',[]):byid[uid].append((t,tuple(pos),charges))
    common=set.intersection(*sets)
    if not common:continue
    tally['long_runs']+=1;tally['repeated_days']+=len(group)
    for pos in common:
     dist=lambda p,b: max(abs(b[0]-p[0]),abs(b[1]-p[1]),abs(sum(b)-sum(p)))
     close={uid:[(t,p,c) for t,p,c in vals if dist(pos,p)<=6] for uid,vals in byid.items()}
     records.append(dict(seed=seed,resource=res,start=group[0],end=group[-1],length=len(group),pos=pos,builders={uid:v for uid,v in close.items() if len(v)>2}))
 save=r/(arm+'.repairs.json');save.write_text(json.dumps(records,indent=1)+'\n')
 print(n,arm,dict(tally),[(x['seed'],x['resource'],x['length']) for x in records[:6]])
if __name__=='__main__':
 for n in ['feudal-pilot','feudal-unassisted']:
  for arm in ['base','test']:inspect(n,arm)
