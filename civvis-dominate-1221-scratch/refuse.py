# buy refusals and governor failures: how the same request fares over successive turns
import json,os,re,collections
R=os.path.expanduser('~/civvis-civ6-runs/control/'); runs=sorted((d for d in os.listdir(R) if d.startswith('civvis-t')),key=lambda d:re.search(r'\d{8}T\d+Z',d)[0])[-60:]
C=collections.Counter(); ex=collections.defaultdict(list); G=collections.Counter()
pat=re.compile(r'(buy_no_great_work|gp_cannot_pass|gp_pass_not_due|aid_gift_cooldown|buy_cooldown|favor_market_busy|museum_no_native_gain|policy_government_pending|alliance_friendship_not_friendly|cannot_found_religion_here|not_assigned)')
for d in runs:
    p=R+d+'/events.jsonl'
    if not os.path.exists(p): continue
    seen=set()
    for l in open(p,errors='replace'):
        m=set(pat.findall(l))
        if not m or '"kind": "state"' in l: continue
        try:e=json.loads(l)
        except Exception: continue
        for k in m:
            C[(k,e.get('kind'))]+=1; seen.add(k)
            if len(ex[k])<2: ex[k].append((d[-18:],e.get('turn'),l[:700] if e.get('kind')!='orders' else json.dumps({a:b for a,b in e.items() if pat.search(json.dumps(b))})[:500]))
    for k in seen: G[k]+=1
print(len(runs)); 
for k,v in C.most_common(): print(v,k,G[k[0]],'games')
for k in ('buy_no_great_work','aid_gift_cooldown','gp_pass_not_due','not_assigned','cannot_found_religion_here'):
    for x in ex[k]: print('\n',k,x)
