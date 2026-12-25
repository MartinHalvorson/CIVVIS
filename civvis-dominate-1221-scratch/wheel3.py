# predict each turn's disaster from the roll alone, and compare with the log. wheel3.py [K]
import re,collections,hashlib,os,sys
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'; K=float(sys.argv[1]) if len(sys.argv)>1 else 12.5
W=[('Significant Blizzard',8),('Crippling Blizzard',2),('Gradient Dust Storm',8),('Haboob Dust Storm',2),('Tornado Family',15),('Tornado Outbreak',3),('Category-4 Hurricane',15),('Category-5 Hurricane',3),('Major Drought',23),('Withering Drought',5),('Meteor Shower',6),('Jungle Fire',6),('Forest Fire',6)]
def games(names=('all1','ally1','races1','races2','split6b','std1','war1','guard2')):
    for g in names:
        rolls={}
        for l in open(G+g+'/RandCalls.csv',errors='ignore'):
            if ', Random Event Roll' in l: c=l.split(', '); rolls[int(c[0])]=(int(c[1]),int(c[2]))
        L=[l.strip() for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore')][1:]; ev=collections.defaultdict(list); row={}; burning={}
        for i,l in enumerate(L):
            m=re.match(r'(\d+), \d+, -?\d+, ',l)
            if m: row[int(m[1])]=[float(x) for x in l.split(',') if x.strip()]; continue
            k=l.split(', ')
            if len(k)<4: continue
            t=int(k[0])
            if k[1]=='STORM' and i+1<len(L) and 'STORM MOVEMENT' in L[i+1]: continue
            if k[1]=='ONEOFF' and 'Fire' in k[3]:
                p=l[l.index('Center'):l.index(')')]; new=burning.get(p,-9)<t-1; burning[p]=t
                if not new: continue
            if k[1] in('STORM','DROUGHT','ONEOFF'): ev[t].append(k[3])
            elif k[1] in('FLOOD','ERUPTION'): ev[t].append(k[1]+re.search(r'Severity ?= ?(\d)',l)[1]+('*' if 'LOC_' in l else ''))
            elif k[1]=='FLOOD MITIGATED': 
                a='FLOOD'+re.search(r'Severity ?= ?(\d)',l)[1]
                if a not in ev[t]: ev[t].append(a)
        yield g,rolls,ev,row
def predict(x,riv,act,nw=0):
    for n,w in [('FLOOD0',2*riv),('FLOOD1',1.5*riv),('FLOOD2',riv),('ERUPTION0',4*act),('ERUPTION1',2.5*act),('ERUPTION2',1.5*act)]+W:
        if x<w*K: return n
        x-=w*K
    return '-'
if __name__=='__main__':
    C=collections.defaultdict(collections.Counter); miss=[]
    for g,rolls,ev,row in games():
        for t,(a,x) in sorted(rolls.items()):
            r=row.get(t); 
            if a not in(2500,5000) or not r or r[10] or r[8]>0: continue
            for name,riv,act in (('same turn',int(r[13]),int(r[11])),):
                p=predict(x,riv,act); e=ev.get(t) or ['-']; ok=p in e; C[p][','.join(e)]+=1
                if not ok and p[:3] in('FLO','ERU') : miss.append((g,t,x,p,e,riv,act))
    for p,c in C.items(): print('%-22s'%p,dict(c.most_common(8)))
    print(len(miss)); [print(m) for m in miss[:20]]
