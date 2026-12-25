# share of seats that earned each boost by turn 100, and the median turn: real games (computer seats) against the simulator
import csv,collections,statistics as st,sys
B='/private/tmp/claude-501/s/585736061122/scratchpad/games/'; LIM=95
live=collections.defaultdict(list); seats=0
for g in ('split6b','races1','races2'):
    seats+=6; seen=set()
    for r in csv.reader(open(B+g+'/Game_Boosts.csv'),skipinitialspace=True):
        if not r or not r[0].isdigit() or int(r[1])>5 or int(r[0])>LIM or r[3]=='Completed': continue
        k=(r[1],r[2])
        if k in seen: continue
        seen.add(k); live[r[2].split('_',1)[0][0]+' '+r[2].split('_',1)[1].lower()].append(int(r[0]))
sim=collections.defaultdict(list); last=collections.defaultdict(int); al=set()
rows=[]
for l in open(sys.argv[1],errors='ignore'):
    f=l.split()
    if l.startswith('CAMPS '): last[f[1]]=max(last[f[1]],int(f[2]))
    elif l.startswith('BOOST ') and len(f)==6: rows.append(f)
ok={g for g,t in last.items() if t>=LIM}; ss=6*len(ok)
for f in rows:
    if f[1] in ok and int(f[3])<=LIM and int(f[2])<6: sim[f[4]+' '+f[5]].append(int(f[3]))
print('real seats',seats,'simulated seats',ss,'boosts a seat',sum(map(len,live.values()))/seats,sum(map(len,sim.values()))/ss)
out=[]
for k in set(live)|set(sim):
    a=len(live[k])/seats; b=len(sim[k])/ss
    out.append((a-b,k,a,b,st.median(live[k]) if live[k] else 0,st.median(sim[k]) if sim[k] else 0))
out.sort()
for d,k,a,b,x,y in out:
    if abs(d)>=.2: print('%-32s real %3.0f%% t%-4.0f simulated %3.0f%% t%-4.0f %+.0f'%(k,100*a,x,100*b,y,100*d))
