import json,collections
S='/Users/civvis/civvis-dominate-1221-scratch/'; J=json.load(open(S+'eng-jobs.json')); by=collections.defaultdict(set)
for r,t in J: by[r].add(t)
def hexd(a,b):
    def ax(x,y): q=x-(y-(y&1))//2; return q,y
    (q1,r1),(q2,r2)=ax(*a),ax(*b); return (abs(q1-q2)+abs(r1-r2)+abs(q1+r1-q2-r2))//2
for r,ts in by.items():
    last=None; n=0; clear=[]; idle=0
    for l in open(S+'logs/'+r+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last or e['turn'] not in ts: continue
        last=e['turn']
        if not any(x.get('at_war') for x in e['rivals']): continue
        hs=[(u['x'],u['y']) for x in e['rivals'] if x.get('at_war') for u in x.get('units') or [] if u.get('combat')]
        ok=[c for c in e['cities'] if all(hexd((c['x'],c['y']),h)>9 for h in hs)]
        n+=1; clear.append(len(ok)); idle+=any(not c.get('producing') for c in ok)
    if n: print(r[7:],'war turns',n,'with a city clear by 9:',sum(c>0 for c in clear),'mean clear',round(sum(clear)/n,1),'with an idle clear city',idle)
