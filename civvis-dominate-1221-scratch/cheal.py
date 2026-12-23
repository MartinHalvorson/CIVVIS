import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter; H=collections.defaultdict(C); W=collections.defaultdict(C); wl=C()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    prev=None; hit={}
    for l in open(f,errors='replace'):
        if '"kind": "combat"' in l:
            e=json.loads(l); d=e.get('defender') or {}
            if d.get('type')=='district' and d.get('player')==0: hit[d.get('x'),d.get('y')]=e['turn']
            continue
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if prev and e['turn']==prev[0]: continue
        if prev and e['turn']==prev[0]+1:
            near={(h['x'],h['y']) for h in (e.get('hostiles') or []) if isinstance(h,dict) and 'x' in h}
            for c in e['cities']:
                p=prev[1].get(c['id'])
                if not p: continue
                h=hit.get((c['x'],c['y'])); since=e['turn']-h if h is not None else 99
                close=any(abs(x-c['x'])<=1 and abs(y-c['y'])<=1 for x,y in near)
                if p['damage']>0 and since>=1 and c['damage']>0: H['hit last turn' if since<=1 else 'quiet',('enemy beside' if close else 'clear')][p['damage']-c['damage']]+=1
                if p['wall_damage']>0 and c['max_wall_damage']==p['max_wall_damage']:
                    d=p['wall_damage']-c['wall_damage']; W['producing '+('repair' if 'REPAIR' in str(p.get('producing')) else 'other'),min(since,6)][d]+=1
        prev=(e['turn'],{c['id']:c for c in e['cities']})
for k,v in sorted(H.items()): print('city',k,sum(v.values()),v.most_common(8))
for k,v in sorted(W.items()): print('wall',k,sum(v.values()),v.most_common(8))
