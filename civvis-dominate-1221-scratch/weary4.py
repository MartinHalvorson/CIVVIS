# weary4.py LOGDIR RUNDIR SEAT FOE LASTTURN: entries per turn (counted back from the last decay) beside blows and our seat's orders that turn
import csv,collections,sys,json,glob
G,R,p,foe,last=sys.argv[1:6]; last=int(last)
W=[[x.strip() for x in r] for r in csv.reader(open(G+'/Player_WarWeariness.csv',errors='ignore'))][1:]; W=[r for r in W if len(r)==5 and r[0]==p and r[1]==foe]
C=[[x.strip() for x in r] for r in csv.reader(open(G+'/CombatLog.csv',errors='ignore'))][1:]
days=[[]]
for r in W:
    if r[4]=='At War Decay': days.append([])
    elif r[4]=='Attacking': days[-1].append(int(r[2]))
blows=collections.defaultdict(list)
for r in C:
    if len(r)==13 and r[1]==p and r[2]==foe: blows[int(r[0])].append(r[5].split('_',1)[1][:12]+('*' if r[3]=='3:1' else ''))
f=glob.glob(R+'/*-p%s/events.jsonl'%p)[0]; o=collections.defaultdict(collections.Counter)
for l in open(f,errors='ignore'):
    if '"order_verified"' in l or '"order_failed"' in l or '"kind":"strike"' in l or 'nuke' in l.lower() or 'WMD' in l:
        try: e=json.loads(l,strict=False)
        except: continue
        if e['kind'] in('order_verified','order_failed'):
            v=str(e.get('verb'))
            if any(x in v for x in('ATTACK','PILLAGE','WMD','NUKE','CONDEMN','CAPTURE','BOMB')): o[e['turn']][v+('' if e['kind']=='order_verified' else '(failed '+str(e.get('reason'))+')')]+=1
n=len(days)
for i,d in enumerate(days):
    t=last-(n-1-i)
    if d or blows.get(t): print('t%d'%t,'entries',d,'| blows',blows.get(t),'|',dict(o[t]))
