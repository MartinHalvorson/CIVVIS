# weary2.py DIR: military blows only; align entries with blows greedily by order, print the odd ones with what became of the attacker
import csv,collections,sys,os
REL={'UNIT_APOSTLE','UNIT_MISSIONARY','UNIT_INQUISITOR','UNIT_GURU'}
def rd(p): return [[x.strip() for x in r] for r in csv.reader(open(p,errors='ignore'))][1:]
for d in sys.argv[1:]:
    W=[r for r in rd(d+'/Player_WarWeariness.csv') if len(r)==5]; C=[r for r in rd(d+'/CombatLog.csv') if len(r)==13]
    last={}; first={}; dmg=collections.Counter()
    for i,r in enumerate(C):
        a,b=r[4].split(':')
        for who,uid in((r[1],a),(r[2],b)): last[who,uid]=i
    wa=collections.defaultdict(list); ca=collections.defaultdict(list)
    for r in W:
        if r[4]=='Attacking': wa[r[0],r[1]].append(int(r[2]))
    for i,r in enumerate(C):
        if r[5] in REL or r[6] in REL or r[1]==r[2] or not(0<=int(r[1])<62 and 0<=int(r[2])<62): continue
        ca[r[1],r[2]].append((i,r))
    print('==',os.path.basename(d))
    for k in sorted(set(wa)|set(ca),key=lambda k:(int(k[0]),int(k[1]))):
        minor=int(k[0])>5 or int(k[1])>5
        print('  ',k,'CITY-STATE' if minor else '','entries',len(wa[k]),'military blows',len(ca[k]))
        big=[v for v in wa[k] if v in(172,195,215)]
        if big:
            print('      entries',wa[k])
            for i,r in ca[k]:
                a=r[4].split(':')[0]; print('        t'+r[0],r[3],r[5][5:],'v',r[6][5:],'dealt',r[12],'took',r[11],'attacker seen again' if last[r[1],a]>i else 'attacker never seen again')
