import re,collections,sys
sys.argv=['x','10']; exec(open('wheel6.py').read().split("if __name__=='__main__'")[0])
DATA=[(g,rolls,ev,row) for g,rolls,ev,row in games(('races1','races2','std1'))]
known={e[0] for e in EV}-{'Tornado Family','Jungle Fire'}
rowsx=[]
for g,rolls,ev,row in DATA:
    had=set()
    for t in sorted(set(rolls)|set(ev)):
        e=[z.strip('*') for z in ev.get(t,[])]
        if t in rolls and t in row and row[t][8]==0: rowsx.append((g,t,rolls[t][1],[z for z in e if z in known],int(row[t][13]),int(row[t][11]),frozenset(had)))
        had|=set(e)
def run(fF,fV,fS,B,bad=None):
    ok=n=0
    for g,t,x,real,r,a,had in rowsx:
        y=x; p='-'
        for nme,o,c,pc in EV:
            w=10*o*(r*fF if c=='r' else a*fV if c=='a' else fS)*(1 if nme in had else B)
            if y<w: p=nme; break
            y-=w
        firsts=[z for z in real if z!='Forest Fire'] or real
        good=(p in real) if real else p in('-','Tornado Family','Jungle Fire','Major Drought','Withering Drought','Forest Fire')
        n+=1; ok+=good
        if bad is not None and not good: bad.append((g,t,x,p,firsts[:1],r,a,p in had))
    return ok,n
best=[]
for fF in [x/100 for x in range(100,131,2)]:
    for fV in [x/100 for x in range(80,151,10)]:
        for fS in [x/100 for x in range(60,111,5)]:
            for B in(1.0,1.1,1.2,1.3): best.append((run(fF,fV,fS,B)[0],fF,fV,fS,B))
best.sort(reverse=True); print('of',len(rowsx)); [print(b) for b in best[:25]]
bad=[]; run(*best[0][1:],bad); [print(b) for b in bad]
