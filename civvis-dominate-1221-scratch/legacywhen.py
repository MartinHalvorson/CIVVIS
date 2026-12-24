# When does each legacy card first appear, and what government and plaza did the seat have around it?
import json,glob,os,re
L=os.path.expanduser('~/civvis-civ6-runs/control/'); B=os.path.expanduser('~/civvis-dominate-1221-scratch/logs/')
files=sorted(set(glob.glob(L+'*/events.jsonl')+glob.glob(L+'*/*/events.jsonl')+glob.glob(B+'*/events.jsonl')))
seen=set()
for f in files:
    govs=[]; first={}; held={}; plaza={}; last=None
    for line in open(f,errors='ignore'):
        if 'available_policies' not in line: continue
        try: d=json.loads(line)
        except Exception: continue
        if d.get('kind')!='state': continue
        t=d.get('turn'); g=d.get('government')
        if g and (not govs or govs[-1][1]!=g): govs.append((t,g))
        for c in d.get('available_policies') or []:
            if c.startswith('POLICY_GOV_') and c not in first: first[c]=t
        for c in d.get('policies') or []:
            c=c if isinstance(c,str) else str(c)
            if c.startswith('POLICY_GOV_'): held.setdefault(c,[t,t,0]); held[c][1]=t; held[c][2]+=1
        for m in set(re.findall(r'BUILDING_GOV_[A-Z_]+',line)): plaza.setdefault(m,t)
        last=t
    if first or held:
        key=(tuple(govs),last)
        if key in seen: continue
        seen.add(key)
        print(os.path.basename(os.path.dirname(f))[-26:],'end',last,'| govs',[(t,g.replace('GOVERNMENT_','')) for t,g in govs],'| offered',{k[11:]:v for k,v in first.items()},'| held',{k[11:]:v for k,v in held.items()},'| plaza',{k[13:]:v for k,v in plaza.items()})
