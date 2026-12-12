from live_events import *
def paths():
 study=json.loads((d/'cohorts.json').read_bytes())
 return {f'runs/{seg}/events.jsonl.gz':r['tag'] for r in study if r['cohort']in ('T7 pre','T7 cut','T7 return') and r['lane']=='science' and r['level']==8 and not r['dpi'] for seg in r['seg']}
if __name__=='__main__':
 import live_events,parse_events
 requested=paths()
 orig=live_events.requests()
 live_events.requests=lambda:dict(orig,**requested)
 parse_events.requests=live_events.requests
 if 'check'in sys.argv:
  files=sp.check_output(['git','ls-tree','-r',ref,'--','runs'],text=True)
  oids={p:v.split()[2] for l in files.splitlines() for v,p in [l.split('\t',1)] if p in requested}
  inp=''.join(oid+'\n' for oid in oids.values())
  data=sp.check_output(['git','cat-file','--batch-check'],env=dict(os.environ,GIT_NO_LAZY_FETCH='1'),input=inp,text=True)
  print('matches',len(oids),len(requested),'cached',sum(not l.endswith('missing') for l in data.splitlines()))
 else:
  live_events.cache()
  sys.argv=['parse_events.py',*sorted(requested)]
  parse_events.main()
  import marks
  marks.cache_marks()
