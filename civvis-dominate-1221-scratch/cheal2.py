import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter; X=collections.defaultdict(C); ep=[]; seq=collections.defaultdict(list)
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2][11:]; prev=None; hit={}
    for l in open(f,errors='replace'):
        if '"kind": "combat"' in l:
            e=json.loads(l); d=e.get('defender') or {}
            if d.get('type')=='district' and d.get('player')==0: hit[d.get('x'),d.get('y')]=e['turn']
            continue
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if prev and e['turn']==prev[0]: continue
        for c in e['cities']:
            if c['damage']>0 or c['wall_damage']>0: seq[run,c['name']].append((e['turn'],c['damage'],c['wall_damage'],c['max_wall_damage'],hit.get((c['x'],c['y']))))
        if prev and e['turn']==prev[0]+1:
            for c in e['cities']:
                p=prev[1].get(c['id'])
                if not p or p['damage']<=0: continue
                h=hit.get((c['x'],c['y'])); since=e['turn']-h if h is not None else 99
                if since<2: continue
                d=p['damage']-c['damage']; k='heals 20' if d==20 else 'to full' if c['damage']==0 else 'none' if d==0 else 'other'
                X['since',min(since,8)][k]+=1; X['damage',p['damage']//20*20][k]+=1
                X['walls','none' if c['max_wall_damage']==0 else 'down' if c['wall_damage']>=c['max_wall_damage'] else 'hurt' if c['wall_damage'] else 'whole'][k]+=1
                X['run',run][k]+=1
        prev=(e['turn'],{c['id']:c for c in e['cities']})
for k,v in sorted(X.items(),key=str): print(k,dict(v))
for k,v in sorted(seq.items(),key=lambda x:-len(x[1]))[:6]: print(k,v[:28])
