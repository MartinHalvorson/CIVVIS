import sqlite3,json,collections,os
c=sqlite3.connect('file:/private/tmp/claude-501/s/719078241382/scratchpad/db/g.sqlite?mode=ro',uri=True)
cov=json.load(open(os.path.expanduser('~/CIVVIS/tools/modifier_coverage.json')))['effects']
eff=dict(c.execute('select ModifierType,EffectType from DynamicModifiers'))
mt=dict(c.execute('select ModifierId,ModifierType from Modifiers'))
args=collections.defaultdict(dict)
for m,n,v in c.execute('select ModifierId,Name,Value from ModifierArguments'): args[m][n]=v
tabs=[t for (t,) in c.execute("select name from sqlite_master where type='table' and name like '%Modifiers'")]
use=collections.defaultdict(list)
for t in tabs:
    cols=[r[1] for r in c.execute(f'pragma table_info("{t}")')]
    o=[x for x in cols if x!='ModifierId']
    if 'ModifierId' not in cols or not o or t in('Modifiers','DynamicModifiers'): continue
    for own,m in c.execute(f'select "{o[0]}",ModifierId from "{t}"'): use[m].append((t.replace('Modifiers',''),own))
def leaf(m,d=0):
    a=args[m].get('ModifierId')
    return leaf(a,d+1) if a and d<4 and a in mt else m
by=collections.defaultdict(list)
for m,owners in use.items():
    l=leaf(m); e=(eff.get(mt.get(l)) or '?').replace('EFFECT_','')
    for o in owners: by[e].append((o,l))
if __name__=='__main__':
    miss={e:v for e,v in by.items() if e not in cov}
    print('effect kinds in use',len(by),'in our list',len(cov),'not in it',len(miss),'rows',sum(map(len,miss.values())))
    for e,v in sorted(miss.items(),key=lambda x:-len(x[1])):
        t=collections.Counter(o[0] for o,_ in v); print(f'{len(v):4} {e} {dict(t)} e.g. {sorted({str(o[1]) for o,_ in v})[:3]}'[:230])
