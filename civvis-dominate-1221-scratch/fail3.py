import json,glob,collections,re,os
R=os.path.expanduser('~/civvis-civ6-runs/control/solo-20261224T083032Z/')
b='solo-20261224T083032Z'
def rows(f,kinds):
    pat=re.compile('"kind": ?"(%s)"'%'|'.join(kinds))
    for l in open(f,errors='replace'):
        if len(l)<60000 and pat.search(l): yield json.loads(l)
# ladder games: exit formation, great person, denounce, fishing
want=('EXIT_FORMATION','ACTIVATE_GREAT_PERSON','AIR_ATTACK','DENOUNCE','UPGRADE','IMPROVE:IMPROVEMENT_FISHING_BOATS','ENTER_FORMATION')
c=collections.defaultdict(collections.Counter)
for f in glob.glob('logs/*/events.jsonl'):
    for e in rows(f,('order_failed','order_verified')):
        v=str(e.get('verb'))
        if v in want: c[v][e['reason'] if e['kind']=='order_failed' else 'OK']+=1
print('60 ladder games'); [print('  ',v,dict(x.most_common(6))) for v,x in c.items()]
for p in ('p5','p1','p3'):
    f=f'{R}{b}-{p}/events.jsonl'
    for want,n in (('AIR_ATTACK',5),('EXIT_FORMATION',4),('GOVERNMENT_COMMUNISM',3),('DENOUNCE',3),('IMPROVE:IMPROVEMENT_FISHING_BOATS',3),('ACTIVATE_GREAT_PERSON',3)):
        k=0
        for e in rows(f,('order_failed',)):
            if e.get('verb')==want or e.get('verb')==want:
                k+=1
                if k<=n: print(p,{a:b2 for a,b2 in e.items() if a not in('ctx','run','relay_utc','t','kind')})
