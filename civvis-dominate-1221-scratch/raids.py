import csv,sys,collections,re
B='/private/tmp/claude-501/s/585736061122/scratchpad/games/'
for d in sys.argv[1:]:
    camps=[]
    for r in csv.reader(open(B+d+'/Barbarians.csv'),skipinitialspace=True):
        if len(r)==4 and '-' in r[3]: camps.append((int(r[0]),r[1].replace('LOC_BARBARIAN_','').split('_')[0],r[3]))
    U=collections.defaultdict(list)
    for r in csv.reader(open(B+d+'/Barbarians_Units.csv'),skipinitialspace=True):
        if r and r[0].isdigit(): U[int(r[1])].append((int(r[0]),r[2].replace('LOC_UNIT_','').replace('_NAME','').lower()[:5]))
    ev=collections.defaultdict(list); last={}
    for r in csv.reader(open(B+d+'/AI_Behavior_Trees.csv'),skipinitialspace=True):
        if len(r)<6 or r[1]!='63': continue
        t=int(r[0]); m=re.match(r'Tribe (\d+)',r[2])
        if not m: continue
        k=int(m.group(1)); node,res,data=r[5],r[4],(r[6] if len(r)>6 else '')
        if res in('RUNNING','SUCCESS','FAILURE') and node not in('Sequence','Priority','Concurrent','Decode Trigger','Notify Owner'):
            tag=(node,res)
            if last.get(k)!=None and tag in last[k] and last[k][tag]==t-1: last[k][tag]=t; continue
            last.setdefault(k,{})[tag]=t; ev[k].append('%d %s %s%s'%(t,node.replace('Operation ','').replace('Barbarian ',''),res[:4],(' ['+data+']') if data and 'spawn' in data.lower() or 'Recruit' in node else ''))
    print('=====',d)
    for k in sorted(ev):
        print(' tribe',k,camps[k][1],'camp t%d'%camps[k][0],'units',' '.join('%d%s'%u for u in U[k] if u[0]>camps[k][0])[:200]); print('      ','; '.join(ev[k])[:900])
