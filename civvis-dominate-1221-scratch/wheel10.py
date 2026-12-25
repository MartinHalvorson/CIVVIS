# the wheel with no free numbers: 10 units an occurrence; floods and eruptions per river/volcano and 1.3x there until the first of that severity;
# storms, droughts, meteors, fires by map size (3404/4536) without the boost. wheel10.py [-v]
import re,collections,sys
V='-v' in sys.argv; sys.argv=['x','10']; exec(open('wheel6.py').read().split("if __name__=='__main__'")[0])
SZ=3404/4536
def place(g):
    out=collections.defaultdict(list)
    for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore'):
        k=[z.strip() for z in l.split(',')]
        if len(k)>4 and k[1] in('FLOOD','ERUPTION','FLOOD MITIGATED'):
            s=int(re.search(r'(\d)',k[2])[1]); out[int(k[0])].append((('ERUPTION' if k[1]=='ERUPTION' else 'FLOOD')+str(s),k[3],k[1]=='FLOOD MITIGATED'))
    return out
def widths(r,a,seen,d,mit=True,sz=SZ):
    out=[]
    for n,o,c,pc in EV:
        f=len({p for p,m in seen[n] if mit or not m}) if c in('r','a') else 0
        cnt=(r+.3*max(0,r-f)) if c=='r' else (a+.3*max(0,a-f)) if c=='a' else sz
        out.append((n,10*o*cnt*(1+pc/100*d)))
    return out
if __name__=='__main__':
    for mit in(True,False):
        T=collections.Counter(); bad=[]
        for g,rolls,ev,row in games(('races1','races2','std1')):
            P=place(g); seen=collections.defaultdict(set)
            for t in sorted(set(rolls)|set(ev)|set(P)):
                e=[z.strip('*') for z in ev.get(t,[])]
                if t in rolls and t in row and row[t][8]==0:
                    x=rolls[t][1]; y=x; p='-'; edge=0
                    for n,w in widths(int(row[t][13]),int(row[t][11]),seen,0,mit):
                        if y<w: p=n; break
                        y-=w
                    real=[z for z in e if z!='Tornado Family']; big=[z for z in real if z!='Forest Fire']
                    if big: ok=p in real; k='event'
                    elif real: ok=p in('Forest Fire',) ; k='fire only'
                    else: ok=p in('-','Tornado Family','Jungle Fire','Forest Fire','Major Drought','Withering Drought'); k='nothing'
                    T[(k,ok)]+=1
                    if not ok: bad.append((g,t,x,p,big[:1] or real[:1],int(row[t][13]),int(row[t][11]),round(y)))
                for n,pl,m in P.get(t,[]): seen[n].add((pl,m))
        print('mitigated floods count as had' if mit else 'they do not',dict(T))
        if V or mit: [print('  ',b) for b in bad]
