# a rival's or our own Mapuche, Persian, Ottoman or English seat in the logs: which games, how many turns
import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
W={'CIVILIZATION_MAPUCHE','CIVILIZATION_PERSIA','CIVILIZATION_OTTOMAN','CIVILIZATION_ENGLAND'}
own=collections.defaultdict(list); seen=False
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d); s=d+'/summary.json'; t=open(s).read() if os.path.exists(s) else ''
    first=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' in l: first=json.loads(l); break
        if not seen and ('"leader"' in l or 'LEADER_' in l) : seen=True; print('sample',l[:400])
    if not first: continue
    pl=first.get('player') if isinstance(first.get('player'),(dict,int)) else None
    import re
    m=re.search(r'"(?:leader|our_leader|player_leader|leader_type)"\s*:\s*"(LEADER_[A-Z_]+)"',t); own[m.group(1) if m else '?'].append(g[11:26])
for k,v in sorted(own.items()): print(k,v)
