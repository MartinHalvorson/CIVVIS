# what a seat sees of Barbarians. live: barbseen.py live LEVEL ; simulator: barbseen.py sim LOG
import json,glob,sys,collections,statistics as st
sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from camps import dist
WATER=('COAST','OCEAN','LAKE')
RECON=('SCOUT','SKIRMISHER','RANGER','SPEC_OPS')
def report(G,name):
    # G: list of dict(turns={t:(near3,[ids soldiers],[ids scouts])}, camps={pos:(first,gone or None,dist to city at first)}, land={t:n}, known={t:n}, last)
    n=len(G); print('==',name,n,'games')
    g60=[g for g in G if g['last']>=60]
    print('  games to t60:',len(g60))
    if not g60: return
    w=[st.mean([g['turns'][t][0] for t in range(21,61) if t in g['turns']] or [0]) for g in g60]
    print('  soldiers within 3 tiles of a city, a turn, t21-60: %.2f (error %.2f)'%(st.mean(w),st.stdev(w)/len(w)**.5))
    for a,b in ((1,20),(21,40),(41,60),(61,80),(81,100)):
        gg=[g for g in G if g['last']>=b]
        if len(gg)>3: print('  t%d-%d: near a city %.2f a turn; new camps within 12 tiles %.2f'%(a,b,st.mean([st.mean([g['turns'][t][0] for t in range(a,b+1) if t in g['turns']] or [0]) for g in gg]),st.mean([sum(1 for f,x,d in g['camps'].values() if a<=f<=b and d<=12) for g in gg])))
    S=[len({i for t,(a,s,c) in g['turns'].items() if t<=60 for i in s}) for g in g60]; C=[len({i for t,(a,s,c) in g['turns'].items() if t<=60 for i in c}) for g in g60]
    print('  different soldiers seen by t60: %.1f (error %.1f), Scouts %.1f'%(st.mean(S),st.stdev(S)/len(S)**.5,st.mean(C)))
    for t in (20,40,60,80):
        k=[100*g['known'][t]/g['land'][t] for g in G if g['land'].get(t)]
        if len(k)>3: print('  camps known per 100 explored land tiles at t%d: %.2f'%(t,st.mean(k)))
    c=[(f,x) for g in G for f,x,d in g['camps'].values() if f<=min(80,g['last']-20)]
    if c: print('  camps gone within 20 turns of first sight: %.0f%% of %d'%(100*sum(x is not None and x-f<=20 for f,x in c)/len(c),len(c)))
def live(level):
    G=[]
    for f in sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl')):
        head=open(f,errors='ignore').read(400000)
        i=head.find('DIFFICULTY_'); 
        if i<0 or not head[i+11:].startswith(level): continue
        T={}; g=dict(turns={},camps={},land={},known={},last=0); turn=0; cs=[]; alive=set(); W=0; vis={}
        for l in open(f,errors='ignore'):
            if '"plots"' in l:
                e=json.loads(l,strict=False); turn=e.get('turn',turn)
                if not isinstance(e.get('plots'),list): continue
                for q in e['plots']:
                    xy=(q['x'],q['y']); W=max(W,q['x']+1)
                    if q.get('t'): T[xy]=q['t']
                    if q.get('vis') is False: continue
                    b='BARBARIAN_CAMP' in str(q.get('im'))
                    if b and xy not in g['camps']: g['camps'][xy]=[turn,None,min([dist(xy,c,W or 74) for c in cs] or [99])]; alive.add(xy)
                    elif not b and xy in alive: g['camps'][xy][1]=turn; alive.discard(xy)
            elif '"kind": "state"' in l or '"kind":"state"' in l:
                e=json.loads(l,strict=False); turn=e['turn']
                if e.get('frame'): continue
                cs=[(c['x'],c['y']) for c in e.get('cities') or []]; g['last']=turn
                H=[h for h in e.get('hostiles') or [] if h.get('player')==63 and (h.get('combat') or h.get('ranged'))]
                so=[h for h in H if not any(r in str(h.get('type')) for r in RECON)]; sc=[h for h in H if any(r in str(h.get('type')) for r in RECON)]
                near=sum(1 for h in so if cs and min(dist((h['x'],h['y']),c,W or 74) for c in cs)<=3)
                g['turns'][turn]=(near,[h.get('id') for h in so],[h.get('id') for h in sc])
                g['land'][turn]=sum(1 for v in T.values() if not any(w in v for w in WATER)); g['known'][turn]=len(alive)
        if g['last']>=30: G.append(g)
    report(G,'live '+level)
def sim(log):
    B={}
    for l in open(log,errors='ignore'):
        f=l.split()
        if l.startswith('BV '):
            # BV seed turn near soldiers,ids scouts,ids land camps(x:y:dist;...)
            g=B.setdefault(f[1],dict(turns={},camps={},land={},known={},last=0)); t=int(f[2]); g['last']=t
            ids=lambda s:[] if s=='-' else s.split(',')
            g['turns'][t]=(int(f[3]),ids(f[4]),ids(f[5])); g['land'][t]=int(f[6]); now={}
            for c in ids(f[7]):
                x,d,stands=c.split(':')
                if stands=='1': g['camps'].setdefault(x,[t,None,int(d)])
                elif x in g['camps'] and g['camps'][x][1] is None: g['camps'][x][1]=t
            g['known'][t]=sum(v[1] is None for v in g['camps'].values())
    report(list(B.values()),log.split('/')[-1])
if sys.argv[1]=='live':
    for v in sys.argv[2:]: live(v)
else:
    for v in sys.argv[2:]: sim(v)
