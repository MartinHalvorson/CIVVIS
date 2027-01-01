#!/usr/bin/env python3
"""Read the league-table run: wins and economy by switch, compared inside each game.

    read_cpl.py cpl/cpl.jsonl [SWITCH,SWITCH]

A row's switches are the bits of `genome`, in the order of the header's `genes`.
Every number is first taken less its own game's mean, so the table a seat sat at
says nothing. Errors are clustered by game."""
import collections,json,math,sys
SW=(sys.argv[2] if len(sys.argv)>2 else 'hub-for-every-city,currency-follows-writing').split(',')
where={}; seats=[]; aim=None
for line in open(sys.argv[1]):
    if not line.strip(): continue
    r=json.loads(line)
    if r.get('kind')=='header':
        where={t:r['genes'].index(t) for t in SW}; aim=(r.get('batch') or {}).get('target_games')
    elif r.get('kind')=='game':
        t=r.get('trace') or []; t=json.loads(t) if isinstance(t,str) else t
        seats.append((r['seed'],[int(r['genome'][where[s]]) for s in SW],r['win'],{x['turn']:x for x in t}))
games=collections.defaultdict(list)
for s in seats: games[s[0]].append(s)
print(f'{len(games)} games of {aim}, {len(seats)} seats'+('' if len(games)==aim else '   NOT COMPLETE: do not decide on this'))
def effect(i,f):
    """Slope of f on switch i inside games, its error, and both plain means."""
    xy=xx=0; per=[]; on=[]; off=[]
    for g in games.values():
        q=[(s[1][i],float(v)) for s in g if (v:=f(s)) is not None]
        if len(q)<2: continue
        mx=sum(x for x,_ in q)/len(q); my=sum(y for _,y in q)/len(q)
        per.append([(x-mx,y-my) for x,y in q]); xx+=sum((x-mx)**2 for x,_ in q); xy+=sum((x-mx)*(y-my) for x,y in q)
        for x,y in q: (on if x else off).append(y)
    if not xx or not on or not off: return None
    b=xy/xx; se=math.sqrt(sum(sum(x*(y-b*x) for x,y in g)**2 for g in per))/xx
    return b,se,sum(on)/len(on),sum(off)/len(off),len(on),len(off)
for i,s in enumerate(SW):
    b,se,on,off,n,m=effect(i,lambda q:q[2])
    print(f'\n{s}: on {n} seats, off {m}\n  wins {100*on:.1f}% v {100*off:.1f}%   {100*b:+.2f} of 100 (error {100*se:.2f}, z {b/se:+.2f})')
    for t in (60,100,150):
        for k in ('trade_capacity','trade_routes','cities','population','production','science','culture','districts'):
            e=effect(i,lambda q:(q[3].get(t) or {}).get(k))
            if e: print(f'  t{t:<4}{k:<15}{e[2]:8.2f} v {e[3]:8.2f}   {e[0]:+7.2f}  z {e[0]/e[1] if e[1] else 0:+.1f}')
