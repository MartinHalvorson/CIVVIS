import json,glob
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
d=glob.glob(S+'*20261222T130308*')[0]; last=None; prev=None
def cube(x,y): q=x-(y-(y&1))//2; return q,y,-q-y
def dist(a,b): A=cube(*a);B=cube(*b); return max(abs(i-j) for i,j in zip(A,B))
for l in open(d+'/events.jsonl',errors='replace'):
    if '"favor_sources"' not in l: continue
    e=json.loads(l)
    if e.get('frame') or e['turn']==last: continue
    last=t=e['turn']; g=[(x.get('t') or x.get('type'),x.get('city'),x.get('established'),x.get('turns_to_establish')) for x in e['governors']] if isinstance(e['governors'],list) else e['governors']
    row=[(c.get('name'),c['id'],(c['x'],c['y']),c.get('loyalty_per_turn'),c['pop'],{k:v for k,v in c.items() if 'loyal' in k and k not in('loyalty','loyalty_per_turn')}) for c in e['cities']]
    key=(str(g),str([(r[0],r[3]) for r in row]))
    if key!=prev: print(t,'gov',g,'|',row,'| age',e['golden_age'],e['dark_age']); prev=key
