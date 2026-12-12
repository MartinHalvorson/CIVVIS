from flight_detail import *
def market(tag,first):
 for p,(item,h)in sorted(paths.items()):
  if item!=tag:continue
  b=sp.check_output(['git','cat-file','blob',h],env=dict(os.environ,GIT_NO_LAZY_FETCH='1'))
  data={}; stats={}
  for i,line in enumerate(gzip.GzipFile(fileobj=io.BytesIO(b))):
   if b'"state"' not in line:continue
   q=json.loads(line)
   if q.get('kind')!='state' or q['turn']<first:continue
   t=q['turn']
   if t in data:continue
   data[t]=q
   print(p.split('/')[1][-6:],t,int(q['gold']),round(q['gold_per_turn']),q['strategic_resources'].get("RESOURCE_ALUMINUM"),q['strategic_resource_income'].get("RESOURCE_ALUMINUM"),[(r['id']if'id'in r else r.get('player'),int(r.get('at_war',0)),(r.get('tradeable_strategics')or {}).get('RESOURCE_ALUMINUM',0),(r.get('tradeable_strategics')or {}).get('RESOURCE_COAL',0))for r in q['rivals']],flush=True)
   if t==161:
    print([(c['name'],[z for z in c['buildings'] if 'POWER'in z])for c in q['cities']])
    print([(u.get('kind'),u['id']) for u in q['units']if any(v in u.get('kind','')for v in ['AIR','FIGHTER','BOMBER','HELICOPTER'])])
if __name__=='__main__':market(sys.argv[1],int(sys.argv[2]))
