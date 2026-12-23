import json,glob,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
T=C(); byh=collections.defaultdict(C); base=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    terr={}; cap={}
    ev=[]
    for l in open(f,errors='replace'):
        if '"plots"' in l and '"kind": "tiles' in l:
            e=json.loads(l)
            for p in (e['plots'] if isinstance(e['plots'],list) else []): terr[p['x'],p['y']]=(p.get('t') or '',p.get('f'),p.get('r'))
        elif '"attacker_total_strength"' in l:
            e=json.loads(l); p=e.get('preview') or {}
            if not isinstance(p,dict): continue
            t=p.get('defender_modifier_text') or {}
            flat=[x for k in t for x in t[k]]
            if any('Districts' in x or 'Wall Defenses' in x for x in flat) or e.get('defender',{}).get('type')=='district':
                x,y=(e['x'],e['y']) if 'x' in e else (e['defender']['x'],e['defender']['y'])
                h='HILLS' in terr.get((x,y),('?',))[0]
                for k in t:
                    for q in t[k]: byh[h][k[13:]+': '+re.sub(r'\[.*?\]','',q)[:60]]+=1
                byh[h]['ALL']+=1
for h,v in byh.items(): print('hills' if h else 'flat',v['ALL']); [print('   ',n,k) for k,n in v.most_common(34)]
