import json,glob,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
def run(a):
    b,f=a; d=json.loads(subprocess.run(['nice','-n','10',S+b,f],capture_output=True,text=True).stdout); return b,f.split('/')[-2][-22:],{q['turn']:(q['live'],q['sim']) for q in d['subsystems']['empire_favor_delta']['pairs']}
F=sorted(glob.glob(S+'logs/*/events.jsonl')); B=sys.argv[1:]
with ThreadPoolExecutor(4) as ex: R=list(ex.map(run,[(b,f) for b in B for f in F]))
for b in B:
    e=[abs(l-s) for bb,r,P in R if bb==b for l,s in P.values()]; print(b,len(e),'mean',round(sum(e)/len(e),3),'exact',round(sum(x<.5 for x in e)/len(e),3))
    print('   ',[(r,round(sum(abs(l-s) for l,s in P.values())/max(1,len(P)),2)) for bb,r,P in R if bb==b and r[-16:-1] in('20261222T180605','20261222T183345','20261222T121758','20261222T161709')])
