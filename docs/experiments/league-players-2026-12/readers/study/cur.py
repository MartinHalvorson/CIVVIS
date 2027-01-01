import gzip,json,os,statistics as st
from concurrent.futures import ProcessPoolExecutor
import os; S=os.path.dirname(os.path.abspath(__file__))  # inputs: README.md beside this file
tags=[r['tag'] for r in json.load(open(S+'/rows.json'))][-80:]
def one(tag):
    got={}
    with gzip.open(f'{S}/games/{tag}.gz','rt') as fh:
        for l in fh:
            if '"kind": "state"' in l:
                i=l.find('"techs": ['); 
                if i<0: continue
                seg=l[i:l.find(']',i)]; t=int(l[l.rfind('"turn":')+7:].split(',')[0].strip(' }\n'))
                for k in('TECH_CURRENCY','TECH_WRITING','TECH_CELESTIAL_NAVIGATION','TECH_APPRENTICESHIP'):
                    if k in seg and k not in got: got[k]=t
                if t>110: break
    return got
if __name__=='__main__':
    with ProcessPoolExecutor(3) as ex: r=list(ex.map(one,tags))
    for k in('TECH_WRITING','TECH_CURRENCY','TECH_CELESTIAL_NAVIGATION','TECH_APPRENTICESHIP'):
        v=sorted(x.get(k,111) for x in r); print(k,'median',st.median(v),'quarter',v[len(v)//4],'three quarters',v[3*len(v)//4])
