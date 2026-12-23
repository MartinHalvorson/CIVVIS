# strikes of ours on an Encampment whose walls are already gone: how often, by what, and was it ever taken
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter; tot=C(); by=C(); games=C(); taken=0; g=set(); other=C()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2]; cc=set(); st={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l)
            def walk(o):
                if isinstance(o,dict):
                    if 'pop' in o and 'x' in o and 'y' in o: cc.add((o['x'],o['y']))
                    for v in o.values(): walk(v)
                elif isinstance(o,list):
                    for v in o: walk(v)
            walk(e); continue
        if '"kind": "combat"' not in l: continue
        e=json.loads(l); a,d=e.get('attacker') or {},e.get('defender') or {}
        if d.get('type')!='district' or a.get('player')!=0 or a.get('type')!='unit': continue
        k='city' if (d.get('x'),d.get('y')) in cc else 'encampment'
        w='walls' if (d.get('wall_hp') or 0)>0 else 'no walls'
        kind=a['kind'][5:]; tot[k,w]+=1
        if k=='encampment' and w=='no walls': by[kind]+=1; games[run]+=1
print(tot); print(by.most_common()); print(games.most_common())
