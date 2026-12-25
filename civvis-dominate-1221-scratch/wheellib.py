# shared readers of the disaster logs (Game_RandomEvents.csv, RandCalls.csv) and the exact wheel
# predict each turn's disaster from the roll alone, and compare with the log. wheel3.py [K]
import re,collections,hashlib,os,sys
G='/Users/civvis/civvis-dominate-1221-scratch/disasterlogs/'; K=10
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
EV=[('FLOOD0',2,'r',20),('FLOOD1',1.5,'r',20),('FLOOD2',1,'r',20),('ERUPTION0',4,'a',0),('ERUPTION1',2.5,'a',0),('ERUPTION2',1.5,'a',0),('Significant Blizzard',8,1,0),('Crippling Blizzard',2,1,50),('Gradient Dust Storm',8,1,0),('Haboob Dust Storm',2,1,50),('Tornado Family',15,1,0),('Tornado Outbreak',3,1,50),('Category-4 Hurricane',15,1,0),('Category-5 Hurricane',3,1,50),('Major Drought',23,1,0),('Withering Drought',5,1,50),('Meteor Shower',6,1,0),('Jungle Fire',6,1,50),('Forest Fire',6,1,50)]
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
