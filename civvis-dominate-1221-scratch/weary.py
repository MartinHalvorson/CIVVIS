# weary.py DIR...: the host's war weariness log beside its combat log, blow by blow
import csv,collections,sys,os
def rd(p): return [[x.strip() for x in r] for r in csv.reader(open(p,errors='ignore'))][1:]
P=collections.Counter(); show=collections.defaultdict(list)
for d in sys.argv[1:]:
    W=rd(d+'/Player_WarWeariness.csv'); C=[r for r in rd(d+'/CombatLog.csv') if len(r)==13 and r[1]!=r[2] and int(r[1])<62 and int(r[2])<62]
    wa=collections.defaultdict(list); ca=collections.defaultdict(list); t=collections.defaultdict(int)
    for r in W:
        if len(r)!=5: continue
        k=(r[0],r[1])
        if r[4]=='At War Decay': t[k]+=1
        if r[4]=='Attacking': wa[k].append((int(r[2]),t[k]))
    for r in C: ca[r[1],r[2]].append(r)
    print('==',os.path.basename(d))
    for k in sorted(set(wa)|set(ca),key=lambda k:(int(k[0]),int(k[1]))):
        print('  ',k,'entries',len(wa[k]),'blows',len(ca[k]),'blows by kind',dict(collections.Counter(r[3] for r in ca[k])))
        if len(wa[k])==len(ca[k]) and wa[k]:
            for (v,_),r in zip(wa[k],ca[k]): show[d,k].append((v,r[0],r[5],r[6],r[7:]))
for k,v in show.items():
    print(os.path.basename(k[0]),k[1])
    for x in v: print('    ',x)
