# armies, losses, wars and captured cities: real computer seats against simulated ones. wars.py SIM.jsonl RUN,RUN
import json,glob,os,re,sys,collections,statistics as st
H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); T=(20,40,60,80,100)
L=collections.defaultdict(lambda:collections.defaultdict(list)); kinds=collections.defaultdict(collections.Counter)
CIV=('SETTLER','BUILDER','TRADER','SPY','ARCHAEOLOGIST','NATURALIST','MEDIC','ENGINEER'); REL=('MISSIONARY','APOSTLE','INQUISITOR','GURU','WARRIOR_MONK')
for run in sys.argv[2].split(','):
    for f in sorted(glob.glob(H+run+'/*-p*/events.jsonl')):
        if os.path.getsize(f)<5e6: continue
        done=set(); lost=[]; turn=0; pid=int(re.search(r'-p(\d+)/',f).group(1)); why=collections.Counter()
        war=collections.defaultdict(int)
        for l in open(f,errors='ignore'):
            if '"kind":"unit_lost"' in l:
                e=json.loads(l,strict=False); lost.append((e.get('turn',turn),e)); continue
            if '"kind":"state"' not in l: continue
            m=re.search(r'"turn":(\d+),"',l)
            if not any('"turn":%d,'%t in l for t in T if t not in done): 
                continue
            e=json.loads(l,strict=False); t=e['turn']; turn=t
            if e.get('frame') or t not in T or t in done: continue
            done.add(t); U=e['units']; k=[u['kind'].replace('UNIT_','') for u in U]
            mil=[u for u in U if (u.get('combat') or u.get('ranged')) and u['kind'].replace('UNIT_','') not in REL]
            r=L[t]; r['military'].append(e.get('military') or 0); r['units'].append(len(U)); r['soldiers'].append(len(mil)); r['religious'].append(sum(x in REL for x in k)); r['builders'].append(k.count('BUILDER')); r['settlers'].append(k.count('SETTLER')); r['traders'].append(k.count('TRADER')); r['great people'].append(sum(x.startswith('GREAT_') for x in k))
            r['cities'].append(len(e['cities'])); r['captured cities held'].append(sum(c.get('original_owner',pid)!=pid for c in e['cities'])); r['at war with, of met'].append(sum(bool(v.get('at_war')) for v in e['rivals'] if v.get('player')!=0))
            for x in k: kinds[t][x]+=1
        for t in done: L[t]['units lost so far'].append(sum(a<=t for a,_ in lost))
        if lost and pid==3: print('a unit_lost event:',{k:v for k,v in list(lost[5][1].items())[:14]})
S=collections.defaultdict(lambda:collections.defaultdict(list)); row=collections.defaultdict(list)
for l in open(sys.argv[1]):
    if '"kind":"game"' not in l: continue
    e=json.loads(l)
    for x in e['trace']:
        if x['turn'] in T:
            for k in ('cities','units_killed','units_lost','units_lost_to_majors','units_lost_to_barbarians','civilians_lost'): S[x['turn']][k].append(x[k])
    for k in ('cities_lost_100','cities_taken_100','raid_wars','campaign_wars','denial_wars','campaign_captures'): row[k].append(e[k] or 0) if k in e else row[k+' MISSING'].append(1)
    for x in e['victory_portfolio']['trace']:
        t=min(T,key=lambda t:abs(t-x['turn']))
        if abs(t-x['turn'])<=5: S[t]['military (within 5 turns)'].append(x['military'])
for t in T:
    print('t%d live'%t,{k:round(st.mean(v),1) for k,v in L[t].items()}); print('    sim ',{k:round(st.mean(v),1) for k,v in S[t].items()})
print('sim a seat, whole game',{k:(round(st.mean(v),2),len(v)) for k,v in row.items()})
for t in (60,100): print('live kinds t%d'%t,[(k,round(v/len(L[t]['units']),1)) for k,v in kinds[t].most_common(22)])
