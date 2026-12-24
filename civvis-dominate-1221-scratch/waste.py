# waste.py: what our seat leaves unused, by twenty-turn band, over every logged game
import json,glob,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
B=collections.defaultdict(lambda: collections.defaultdict(list)); G=collections.defaultdict(list)
for d in sorted(glob.glob(S+'*')):
    seen={}
    try: f=open(d+'/events.jsonl')
    except Exception: continue
    for l in f:
        if '"kind"' not in l or '"state"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if e.get('kind')=='state' and e.get('ctx')=='agent': seen[e.get('turn')]=e   # the last frame of the turn
    for t,e in seen.items():
        b=(t or 0)//20*20; X=B[b]; cs=e.get('cities') or []
        if not cs: continue
        X['gold'].append(e.get('gold') or 0); X['gold/turn'].append(e.get('gold_per_turn') or 0)
        X['faith'].append(e.get('faith') or 0); X['favor'].append(e.get('favor') or 0)
        X['governor titles unspent'].append((e.get('governor_points') or 0)-(e.get('governor_points_spent') or 0))
        X['envoys unspent'].append(e.get('envoys_free') or 0)
        X['empty policy slots'].append((e.get('policy_slots') or 0)-len([p for p in e.get('policies') or [] if p and (p if isinstance(p,str) else p.get('policy') or p.get('type') or p.get('p'))]))
        X['cities idle %'].append(100*sum(1 for c in cs if not c.get('producing'))/len(cs))
        X['routes unused'].append((e.get('trade_capacity') or 0)-len(e.get('trade_routes') or []))
        X['no research'].append(0 if e.get('research') else 1); X['no civic'].append(0 if e.get('civic') else 1)
        X['cities'].append(len(cs)); X['food focus/housing full %'].append(100*sum(1 for c in cs if (c.get('housing') or 0)<=(c.get('pop') or 0))/len(cs))
        X['unhappy %'].append(100*sum(1 for c in cs if (c.get('amenities') or 0)<(c.get('amenities_needed') or 0))/len(cs))
        X['starving %'].append(100*sum(1 for c in cs if (c.get('food_surplus') or 0)<0)/len(cs))
        X['districts open'].append(sum(max(0,(c.get('district_capacity') or 0)-sum(1 for q in c.get('districts') or [] if q.get('type') not in('DISTRICT_CITY_CENTER','DISTRICT_AQUEDUCT','DISTRICT_NEIGHBORHOOD','DISTRICT_CANAL','DISTRICT_DAM','DISTRICT_SPACEPORT'))) for c in cs)/len(cs))
ks=[]
for b in sorted(B):
    for k in B[b]:
        if k not in ks: ks.append(k)
print('%-26s'%'turn'+''.join('%8d'%b for b in sorted(B)))
for k in ks: print('%-26s'%k+''.join('%8.1f'%(sum(B[b][k])/len(B[b][k])) if B[b][k] else '       -' for b in sorted(B)))
print('%-26s'%'readings'+''.join('%8d'%len(B[b]['gold']) for b in sorted(B)))
