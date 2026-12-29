from pairs import LAB,digest,summary
import gzip,sys,json,collections as C
def load(p):return json.loads(p.read_text())
root=LAB/'uu-host';study=root/(sys.argv[1]if len(sys.argv)>1 else 'matched')
q=load(study/'report.json');out=[]
for row in q:
 key=row['game'];diff={(r['t'],r['f']):r for r in row['diffs']};assert len(diff)==len(row['diffs'])
 for l in gzip.open(root/(key+'.gz')):
  if b'"kind":"state"'not in l and b'"kind": "state"'not in l:continue
  b=json.loads(l);t=b['turn'];f=b.get('frame',0)
  if t>60:break
  if (t,f)not in diff:continue
  r=diff[t,f]
  if not r['offer']:continue
  for u in r['after']:
   if u[:2]!=['produce',row['unit']]:continue
   c=next(p for p in b['cities'] if str(p['id'])==u[2]);current=c.get('producing')
   new,=[a for a in c.get('buildable',[])if a['t']==row['unit']]
   was=next((x[1]for x in r['before'] if x[0]=='produce'and x[2]==u[2]),None)
   old=next((a for a in c.get('buildable',[]) if a['t']==current),None)
   head=next((a for a in c.get('buildable',[]) if a['t']==was),None)
   soldiers=C.Counter(w['kind']for w in b['units']if w.get('ranged',0)>=25)
   active=sum(p.get('producing')==row['unit']for p in b['cities'])
   out.append(dict(tag=key,t=t,f=f,unit=row['unit'],city=c['name'],cid=c['id'],start=(t,f)==min(diff),head=current,baseline=was,old_t=c.get('production_turns'),old_q=old,next_q=head,spent=c.get('production_progress'),new=new,soldiers=soldiers,active=active,war=any(w.get('at_war')for w in b.get('rivals',[]))))
(study/'host-details.json').write_text(json.dumps(out,indent=1)+'\n')
print('replays',len(q),'frames',sum(b['n'] for b in q),'changed',sum(len(r['diffs'])for r in q),'orders',len(out),'turns',len(set((r['tag'],r['t'])for r in out)))
print('baseline',C.Counter(r['baseline']for r in out).most_common(12),'turns',C.Counter(r['new']['p']for r in out))
for r in out:
 if not(r['start'] or r['head'] in ['BUILDING_WALLS','UNIT_SETTLER']):continue
 print(r['tag'][-14:],r['t'],r['f'],'*'if r['start']else' ',r['head'],r['old_t'],(r['old_q']or{}).get('p'),r['spent'],'base',r['baseline'],'new',r['new']['p'],'held',sum(r['soldiers'].values()),r['active'])
