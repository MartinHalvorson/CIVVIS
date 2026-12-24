import json,glob,os,re,collections
L=os.path.expanduser('~/civvis-civ6-runs/control/'); B=os.path.expanduser('~/civvis-dominate-1221-scratch/logs/')
files=sorted(set(glob.glob(L+'*/events.jsonl')+glob.glob(L+'*/*/events.jsonl')+glob.glob(B+'*/events.jsonl')))
games=collections.Counter(); rows=collections.Counter(); n=0; ctx=collections.Counter()
for f in files:
    n+=1; s=set()
    for line in open(f,errors='ignore'):
        if 'POLICY_GOV_' not in line: continue
        k=re.search(r'"kind": ?"([^"]+)"',line)
        for m in re.finditer(r'"([a-z_]+)": ?\[[^\]]*POLICY_GOV_',line): ctx[(k and k.group(1),m.group(1))]+=1
        for c in set(re.findall(r'POLICY_GOV_[A-Z_]+',line)): s.add(c); rows[c]+=1
    for c in s: games[c]+=1
print(n,'logs'); print(games.most_common()); print(rows.most_common()); print(ctx.most_common(12))
