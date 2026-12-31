"""Rebuild the three paired tables from science.csv and mixed.csv."""
import csv,math,statistics as st
from collections import Counter
from pathlib import Path
names={'chemistry-before-the-rocket':'Chemistry','campus-building-claims-the-queue':'Buildings','power-the-laboratory-2':'Power'}
def count(rows,key):
    return sum(int(r[key])for r in rows)
def effect(rows,key):
    return [float(r[key+'_on'])-float(r[key+'_off'])for r in rows if r[key+'_on'] and r[key+'_off']]
def delta(ds):
    return (st.mean(ds),st.stdev(ds)/len(ds)**0.5) if len(ds)>1 else (None,None)
def pretty(ds):
    d,e=delta(ds)
    return f'{d:+.2f} ± {e:.2f}'.replace('-','−') if e!=None else '—'
def offon(rows,key):
    return f"{count(rows,key+'_off')} → {count(rows,key+'_on')}"
def table(header,data):
    print('| Profile | Rule | '+' | '.join(header)+' |')
    print('| --- | --- |'+' ---: |'*len(header))
    for line in data:print('| '+' | '.join(map(str,line))+' |')
    print()
allrows=[];raw=[];out=[];economy=[];late=[];cost=[];seeds=set()
for label in ('mixed','science'):
    rows=list(csv.DictReader(open(label+'.csv')))
    keys={int(r['seed']) for r in rows}
    assert len(rows)==900 and len(keys)==300 and not keys&seeds
    seeds|=keys
    for tag in names:
        rs=[x for x in rows if x['tag']==tag]
        assert {int(x['seed']) for x in rs}==keys and len(rs)==300
        a,b=([r for r in rs if int(r['block'])==k] for k in (0,1))
        assert len(a)==len(b)==150
        head=[label.title(),names[tag]]
        wins=effect(rs,'win')
        up,down=wins.count(1),wins.count(-1)
        n=up+down
        p=min(1,2*sum(math.comb(n,i)for i in range(min(up,down)+1))/2**n)
        raw.append(p)
        out.append(head+[count(rs,'changed'),offon(a,'win'),offon(b,'win'),offon(rs,'win'),offon(rs,'science_win'),f'{up} / {down}',pretty([v*100 for v in wins]),f'{p:.4f}'])
        for t,dest in [('100',economy),('150',late)]:
            values=[effect(rs,k+t)for k in ('science','techs','cities','production')]
            assert len(set(map(len,values)))==1
            dest.append(head+[len(values[0])]+list(map(pretty,values)))
        cost.append(head+[offon(rs,'alive')]+[pretty(effect(rs,k)) for k in ['city_losses','civilian_losses','cpu','elapsed']])
adj=0.0
for n,i in enumerate(sorted(range(len(raw)),key=raw.__getitem__)):
    adj=min(1,max(adj,(len(raw)-n)*raw[i]));out[i].append(f'{adj:.4f}')
table(['Changed','Block 1','Block 2','Wins','Science wins','Gains / losses','Change, pp','Exact p','Holm p'],out)
for t,data in [('100',economy),('150',late)]:
    table(['Pairs at '+t,'Science','Techs','Cities','Production'],data)
table(['Survived','Cities lost','Civilians lost','CPU per turn, %','Time per turn, %'],cost)
