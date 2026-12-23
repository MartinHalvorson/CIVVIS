import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
import subprocess
db=glob.glob('/Users/civvis/Library/Application Support/Sid Meier*/Firaxis Games/*/Cache/DebugGameplay.sqlite')[0]
def q(s): return [r.split('|') for r in subprocess.run(['sqlite3','-readonly',db,s],capture_output=True,text=True).stdout.split('\n') if r]
M={u:(r,int(a or 0)) for u,r,a in q("select u.UnitType,x.ResourceMaintenanceType,x.ResourceMaintenanceAmount from Units u join Units_XP2 x using(UnitType) where x.ResourceMaintenanceAmount>0")}
if __name__=='__main__': print(M)
R=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    seen=-1;p=None
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l); t=e['turn']
        if t==seen: continue
        seen=t; cl=e.get('climate') or {}; c=cl.get('co2_ours')
        fuel=collections.Counter()
        for u in e['units']:
            m=M.get(u.get('kind') or '')
            if m: fuel[m[0][9:]]+=m[1]
        temp=sum((x.get('power') or {}).get('temporary') or 0 for x in e['cities'])
        req=sum((x.get('power') or {}).get('required') or 0 for x in e['cities'])
        n=sum(1 for x in e['cities'] if ((x.get('power') or {}).get('temporary') or 0)>0)
        pl=collections.Counter(b[9:] for x in e['cities'] for b in x['buildings'] if 'POWER_PLANT' in b)
        st=e.get('strategic_resources') or {}
        cur=(t,c,temp,n,dict(fuel),dict(pl),st if isinstance(st,dict) else st,e.get('strategic_resource_income'),e['units'][0].get('type') if e['units'] else None,req)
        if p and c is not None and p[1] is not None and t==p[0]+1: R.append((f.split('/')[-2][-22:],t,c-p[1],p,cur))
        p=cur
if __name__=='__main__':
    print(len(R)); on=[r for r in R if r[2]>0]; print('emitting turns',len(on),'games',len({r[0] for r in on}))
    # turns with plant power only
    A=[r for r in on if not r[3][4] and not r[4][4] and r[3][2]==r[4][2] and r[3][2]>0]
    print('only plants',len(A)); z=collections.Counter()
    for r in A: z[(tuple(r[3][5].items()),r[3][2],r[3][3],r[2])]+=1
    for k,v in sorted(z.items(),key=lambda x:-x[1])[:30]: print(v,'plants',k[0],'power',k[1],'cities',k[2],'emitted',k[3],'per power',round(k[3]/k[1],2))
    B=[r for r in on if r[3][2]==0 and r[4][2]==0]
    print('only units',len(B)); z=collections.Counter((tuple(r[3][4].items()),r[2]) for r in B)
    for k,v in z.most_common(25): print(v,k)
