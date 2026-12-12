from boards import *
with tempfile.TemporaryDirectory(dir=d)as tmp:
 (Path(tmp)/'events.jsonl').write_text('')
 for l in groups:
  for n in get_profiles(l):
   m,opts=options(l,n)
   q=sp.run([str(brain),'--mirror',tmp,'--turn','40']+opts,env=env,stdout=sp.PIPE,stderr=sp.PIPE)
   if q.returncode:
    print('error',l,n,q.stderr[-340:],flush=True);q.check_returncode()
   g=next((json.loads(u)for u in q.stderr.splitlines() if u.startswith(b'{"') and json.loads(u).get('kind')=='genome'),None)
   assert g and set(g['treatments'])==set(m['active']), (l,n,q.stderr[-235:])
  print(l,len(get_profiles(l)),'parsed',flush=True)
