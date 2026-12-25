import re,collections,sys,itertools
sys.argv=['x','10']; exec(open('wheel6.py').read().split("if __name__=='__main__'")[0])
DATA=[(g,rolls,ev,row) for g,rolls,ev,row in games(('races1','races2','std1'))]
known={e[0] for e in EV}-{'Tornado Family','Jungle Fire','Forest Fire'}
def run(d0,boost,extra_r=0,list_bad=False,evs=EV):
    ok=n=0; bad=[]
    for g,rolls,ev,row in DATA:
        had=set()
        for t in sorted(set(rolls)|set(ev)):
            e=[z.strip('*') for z in ev.get(t,[])]
            if t in rolls and t in row and row[t][8]==0:
                a,x=rolls[t]; r=row[t]; y=x; p='-'
                for nme,o,c,pc in evs:
                    w=10*o*(r[13]+extra_r if c=='r' else r[11] if c=='a' else 1)*(1+pc/100*d0)*(1 if nme in had else boost)
                    if y<w: p=nme; break
                    y-=w
                real=[z for z in e if z in known]
                if real:
                    n+=1
                    if p in real: ok+=1
                    else: bad.append((g,t,x,p,real[0],int(r[13]),int(r[11])))
            had|=set(e)
    return ok,n,bad
R=[(run(d/10,b/100)[0],d/10,b/100) for d in range(0,21) for b in (100,110,120,125,130,135,140)]
R.sort(reverse=True); print('of',run(0,1.3)[1],R[:14])
ok,n,bad=run(R[0][1],R[0][2]); print(ok,n); [print(b) for b in bad]
