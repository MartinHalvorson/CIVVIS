from readlive import *
import subprocess as sp
sys.path[:0]=[str(d/'pinned-score'),str(repo/'beta')]
import research_page as r, home_rankings as rank
src="8de8568736cf1ffd15e9007fdc174d1213c6313c"
specs=r.rated_specs(json.loads(ls.show(repo,src,'data/tournaments.json'))['tournaments'])
rank.RESULTS_REF=ref+':results.jsonl'
tags=[]
rows=rank.results(repo)
game=r.tournament_games(rows,specs,tags.extend)if False else r.tournament_games(rows,specs,lambda v:tags.extend(v)or{})
def request():
 paths={f'runs/{t}/summary.json':t for t in tags}
 tree=sp.check_output(['git','ls-tree','-r',ref,'--','runs'],text=True)
 ids={p:v.split()[2] for l in tree.splitlines() for v,p in[l.split('\t',1)] if p in paths}
 oids=sorted(set(ids.values()))
 raw=sp.check_output(['git','cat-file','--batch-check'],env=dict(os.environ,GIT_NO_LAZY_FETCH='1'),input=''.join(oid+'\n'for oid in oids),text=True)
 missing=[oid for oid,line in zip(oids,raw.splitlines(),strict=True) if line.endswith(' missing')]
 print('benchmark',len(rows),'raw',len(tags),'runs',len(oids),'unique summaries',len(missing),'need cache',flush=True)
 if 'fetch'in sys.argv:
  for i in range(0,len(missing),180):
   sp.run(['git','fetch','--quiet','--no-tags','--no-write-fetch-head','--no-recurse-submodules','--filter=blob:none','origin','--stdin'],text=True,input=''.join(x+'\n' for x in missing[i:i+180]),check=True)
   print(i+len(missing[i:i+180]),'cached',flush=True)
if __name__=='__main__':request()
