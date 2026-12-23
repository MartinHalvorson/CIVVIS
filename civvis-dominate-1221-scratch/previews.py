import json,glob,collections,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad'
rows=[]
for p in sorted(glob.glob(S+'/logs/*/events.jsonl')):
    run=p.split('/')[-2]; lead=None
    for l in open(p,errors='ignore'):
        if lead is None and 'LEADER_' in l:
            try: e=json.loads(l)
            except Exception: continue
            for k in ('leader','leader_type','our_leader'):
                if isinstance(e.get(k),str) and e[k].startswith('LEADER_'): lead=e[k]
            if lead is None:
                for pl in e.get('players',[]) if isinstance(e.get('players'),list) else []:
                    if pl.get('id')==0 or pl.get('player')==0: lead=pl.get('leader') or pl.get('leader_type')
        if '"kind": "preview"' in l:
            try: e=json.loads(l)
            except Exception: continue
            rows.append((run,lead,e))
json.dump(rows,open(S+'/previews.json','w'))
print(len(rows),collections.Counter(r[1] for r in rows).most_common(60))
print(json.dumps(rows[0][2])[:2500])
