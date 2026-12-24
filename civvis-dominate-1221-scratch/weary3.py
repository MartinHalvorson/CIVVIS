# weary3.py LOGDIR RUNDIR SEATS: Amenities each seat's cities lose to weariness, per turn, beside three readings of the host's own totals
import csv,collections,sys,json,glob
G,R,seats=sys.argv[1],sys.argv[2],sys.argv[3]
W=[[x.strip() for x in r] for r in csv.reader(open(G+'/Player_WarWeariness.csv',errors='ignore'))][1:]; W=[r for r in W if len(r)==5]
for p in seats:
    f=glob.glob(R+'/*-p%s/events.jsonl'%p)[0]; first={}
    for l in open(f,errors='ignore'):
        if '"kind":"state"' in l:
            try: s=json.loads(l,strict=False)
            except: continue
            if s['turn'] in first or s.get('frame'): continue
            first[s['turn']]=(sum(c.get('amenities_war_weariness') or 0 for c in s['cities']),sum((c.get('amenities_needed') or 0) for c in s['cities']),[r['player'] for r in s['rivals'] if r.get('at_war')],[(c.get('pop'),c.get('amenities_war_weariness')) for c in s['cities'] if c.get('amenities_war_weariness')])
    # the log's own order: totals after every entry of this seat; decay entries mark the turns
    T=collections.OrderedDict(); seq=[]; tot={}
    for r in W:
        if r[0]==p: tot[r[1]]=int(r[3]); seq.append((r[4],r[1],dict(tot)))
    # walk: a turn's state is taken after that turn's decay
    states=[]; seen=set()
    for i,(why,foe,t) in enumerate(seq):
        if 'Decay' in why and (i+1==len(seq) or 'Decay' not in seq[i+1][0] or seq[i+1][1] in seen): states.append(t); seen=set()
        elif 'Decay' in why: seen.add(foe)
        else: seen=set()
    days=[t for t in sorted(first) if first[t][0]>0]
    print('== seat',p,'turns with a loss',len(days),'first',days[:1],'decay turns in the log',len(states))
    n=[sum(v//400 for v in t.values()) for t in states]; s=[sum(t.values())//400 for t in states]; m=[max(t.values())//400 for t in states]
    print('  host lost  ',[(t,first[t][0]) for t in sorted(first) if t>=(days[0]-3 if days else 0)][:60])
    print('  by the enemy',n); print('  all together',s); print('  the worst   ',m)
    if days: print('   payers at the end',first[days[-1]][3],'needs',first[days[-1]][1],'wars',first[days[-1]][2]); print('   totals at the end',states[-1])
