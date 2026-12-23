import json,glob,re,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter; ok=C(); n=0; skip=C(); seen=set(); st=C()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    for l in open(f,errors='replace'):
        if '"defender_total_strength"' not in l or '"kind": "strike"' in l: continue
        e=json.loads(l); d=e.get('defender') or {}; a=e.get('attacker') or {}; p=e['preview']
        if d.get('type')!='district' or d.get('hp') is None or a.get('type')!='unit': continue
        def txt(k): return [re.sub(r'\[.*?\]','',x).strip() for v in (p.get(k) or {}).values() for x in v]
        dq,aq=txt('defender_modifier_text'),txt('attacker_modifier_text')
        h=[int(re.match(r'([+-]\d+)',x).group(1)) for x in dq if 'Damaged' in x]; v=-h[0] if h else 0
        ah=[x for x in aq if 'amaged' in x or 'ounded' in x or 'njured' in x]
        w=(200-d['hp'])/20; aw=(100-a['hp'])/10
        if abs(w-v)>0.5001: skip['stale hp']+=1; continue
        if (d.get('wall_hp') or 0)>0: skip['walls']+=1; continue
        aprinted=-int(re.match(r'([+-]\d+)',ah[0]).group(1)) if ah else 0
        if abs(aw-aprinted)>0.5001: skip['stale attacker']+=1; continue
        base=p['attacker_total_strength']-p['defender_total_strength']+aprinted-aw
        n+=1; dmg=p['damage_to_defender']
        F=30*1.04**(base+(w-v)); R=30*1.04**base
        ok['fraction']+=round(F)==dmg; ok['rounded']+=round(R)==dmg
        if abs(w-v)>.15 and dmg>=25:
            st['fraction err']+=abs(F-dmg); st['rounded err']+=abs(R-dmg); st['n']+=1; st['f']+=round(F)==dmg; st['r']+=round(R)==dmg
print(n,ok,skip,dict(st))
