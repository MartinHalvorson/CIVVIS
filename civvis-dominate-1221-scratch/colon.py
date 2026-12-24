import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
C=collections.Counter(); games=0
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; games+=1; seen=collections.Counter()
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=e['turn']; pol=e.get('policies') or []
        s=[c for c in e['cities'] if (c.get('producing') or '')=='UNIT_SETTLER']
        if not s: continue
        b='<60' if last<60 else '60-99' if last<100 else '100-139' if last<140 else '140+'
        card='POLICY_COLONIZATION' in pol or 'POLICY_EXPROPRIATION' in pol
        C[b,'turns']+=1; C[b,'card']+=card; C[b,'settler prod']+=sum(c['production'] for c in s); C[b,'prod no card']+=0 if card else sum(c['production'] for c in s)
        C[b,'cities']+=len(e['cities'])
for b in('<60','60-99','100-139','140+'):
    n=C[b,'turns']
    if n: print(b,'turns training a Settler',n,'with the 50% card',C[b,'card'],f"{C[b,'card']/n:.0%}",'production into Settlers',round(C[b,'settler prod']),'of it without the card',round(C[b,'prod no card']),'mean cities',round(C[b,'cities']/n,1))
print(games)
