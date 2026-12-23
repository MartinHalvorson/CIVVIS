# when a rival under a known card/trait is met, does the host name the bonus? against the facts of religion on both sides
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
def maj(st_cities):
    c=collections.Counter(q.get('religion') or q.get('majority_religion') for q in st_cities); return c
t=collections.Counter(); keys=collections.Counter(); ex=[]
for f in glob.glob(S+'logs/*/events.jsonl'):
    run=f.split('/')[-2]; st=None; raw=None
    for line in open(f,errors='replace'):
        if '"kind": "state"' in line or '"kind":"state"' in line: raw=line; st=None; continue
        if '"preview"' not in line: continue
        e=json.loads(line)
        if e.get('kind')!='preview' or raw is None: continue
        st=st or json.loads(raw)
        p=e.get('preview') or {}; d=json.dumps(p.get('defender_modifier_text') or {}); a=json.dumps(p.get('attacker_modifier_text') or {})
        x,y=e.get('x'),e.get('y'); ourcard='POLICY_WARS_OF_RELIGION' in (st.get('policies') or [])
        for v in st.get('rivals') or []:
            us=[u for u in v.get('units') or [] if (u['x'],u['y'])==(x,y) and u.get('combat',0)>0]
            if not us: continue
            if not keys: print({k for k in st if 'relig' in k or 'belief' in k or 'pantheon' in k},{k for k in v if 'relig' in k or 'belief' in k}, [k for k in (st['cities'][0] if st.get('cities') else {}) if 'relig' in k])
            keys['x']+=1
            of,tf=st.get('founded_religion'),v.get('religion')
            facts=('we founded' if of else 'we none','they founded' if tf else 'they none')
            if ourcard: t['our card',facts,'Wars of Religion:' in a]+=1
            if 'Wars of Religion:' in d: t['their card',facts,True]+=1
            if 'SPAIN' in (v.get('civ') or ''): t['Philip',facts,'vs. civilizations following another' in d.replace('Wars of Religion: +4 [ICON_Strength] Combat Strength vs. civilizations following another','')]+=1
        
for k,v in sorted(t.items(),key=str): print(v,k)
