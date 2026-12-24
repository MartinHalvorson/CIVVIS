import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
def hexd(a,b):
    def ax(x,y): q=x-(y-(y&1))//2; return q,y
    (q1,r1),(q2,r2)=ax(*a),ax(*b); return (abs(q1-q2)+abs(r1-r2)+abs(q1+r1-q2-r2))//2
C=collections.defaultdict(collections.Counter); one=0
for d in sorted(glob.glob(S+'civvis-*')):
    last=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; b='%03d'%(t//40*40); c=C[b]; c['turns']+=1
        war={r['player'] for r in e['rivals'] if r.get('at_war')}
        if not war: continue
        c['war']+=1
        hs=[(u['x'],u['y']) for r in e['rivals'] if r.get('at_war') for u in r.get('units') or [] if u.get('combat')]
        for city in e['cities']:
            c['warcity']+=1; ds=[hexd((city['x'],city['y']),h) for h in hs]; m=min(ds,default=99)
            c['city<=4']+=m<=4; c['city<=8']+=m<=8; c['hurt']+=(city.get('damage') or 0)>0
        near=min((hexd((city['x'],city['y']),h) for city in e['cities'] for h in hs),default=99)
        c['empire<=6']+=near<=6; c['no enemy seen']+=not hs
for b in sorted(C):
    c=C[b]; w=c['war'] or 1; k=c['warcity'] or 1
    print(b,'turns',c['turns'],'at war',f"{c['war']/c['turns']:.0%}",'| of war turns: enemy within 6 of a city',f"{c['empire<=6']/w:.0%}",'none seen',f"{c['no enemy seen']/w:.0%}",'| of city-turns at war: enemy within 4',f"{c['city<=4']/k:.0%}",'within 8',f"{c['city<=8']/k:.0%}",'damaged',f"{c['hurt']/k:.0%}")
