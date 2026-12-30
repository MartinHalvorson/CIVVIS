"""Reproduce all simulation tables from the paired records using Python 3."""
import csv,math,statistics,random
from collections import defaultdict
from pathlib import Path

profiles={'mixed':'Mixed','science':'Science','repeat':'Repeat'}
names={'early-route-feeds-production':'Production','trade-growth-to-district':'Food'}
groups=defaultdict(list)
by_seed=defaultdict(list)
with Path(__file__).with_name('paired-results.csv').open(newline='',encoding='utf-8')as f:
    for row in csv.DictReader(f):
        groups[row['profile'],row['tag']].append(row)
        by_seed[int(row['seed'])].append(row)
assert len(by_seed)==1200 and len(groups)==5
for seed,rows in by_seed.items():
    if seed>=1972700000:
        assert len(rows)==1 and rows[0]["profile"]=="repeat"
        continue
    assert len(rows)==2
    assert {r['tag'] for r in rows}==set(names)
    assert all(rows[0][k]==rows[1][k] for k in rows[0]
               if k.endswith('_on') or k in ('profile','block','civ','seat','target'))

def signed(x):
    return f'{x:+.2f}'.replace('-', '−') if x else '0.00'

def pair_stat(rows,key):
    a,b=key+'_off',key+'_on'
    d=[float(r[b])-float(r[a]) for r in rows if r[a] and r[b]]
    return f'{signed(statistics.mean(d))} ± {statistics.stdev(d)/len(d)**0.5:.2f}'

def table(header,rows):
    print('| '+' | '.join(['Profile','Rule',*header])+' |')
    print('| --- | --- |'+' ---: |'*len(header))
    for r in rows:
        print('| '+' | '.join(r)+' |')
    print()

wins=[]
quantities=[]
for label in profiles:
    for tag in names:
        if label=="repeat" and names[tag]=="Food":continue
        size=300 if label=="repeat" else 150
        rows=sorted(groups[label,tag],key=lambda x:int(x['seed']))
        assert len(rows)==size*2
        start=1972100000 if label=='mixed' else (1972700000 if label=='repeat' else 1972400000)
        assert all(int(r['seed'])==start+i//size*100000+i%size for i,r in enumerate(rows))
        blocks=[rows[:size],rows[size:]]
        totals=[]
        ds=[]
        for i,block in enumerate(blocks):
            assert all(int(r['block'])==i for r in block)
            off,on=(sum(int(r['win_'+s]) for r in block)for s in ('off','on'))
            totals.append(f'{off} → {on}')
            ds.append([int(r['win_on'])-int(r['win_off'])for r in block])
        all_d=ds[0]+ds[1]
        gain,loss=all_d.count(1),all_d.count(-1)
        n=gain+loss
        p=min(1,2*sum(math.comb(n,i)for i in range(min(gain,loss)+1))/2**n)
        rng=random.Random(19721230)
        boot=sorted(sum(sum(rng.choices(d,k=size))for d in ds)*50/size for _ in range(20000))
        interval=f'{boot[499]:+.1f} to {boot[19499]:+.1f}'.replace('-','−')
        head=[profiles[label],names[tag]]
        wins.append([*head,*totals,f'{gain} / {loss}',
                     signed(sum(all_d)*50/size),interval,f'{p:.4f}' if p>=.0001 else '<0.0001'])
        quantities.append((head,rows))
table(['First block','Second block','Gains / losses','Change, pp','95% interval','Exact p'],wins)
for labels,keys in [
    (['First route','Domestic at 60','Foreign at 60','Route Gold at 60','Other route yields at 60'],
     ['first','internal60','trade_routes_foreign60','route_gold60','route_other_yields60']),
    (['Population at 60','Cities at 60','Techs at 60','Production at 60','Population at 100','Production at 100','Districts at 100'],
     ['population60','cities60','techs60','production60','population100','production100','districts100']),
    (['City losses','Civilian losses','CPU per turn, %','Time per turn, %'],
     ['cityloss','civilian_loss','log_cpu','log_elapsed'])]:
    table(labels,[[*head,*[pair_stat(rows,k)for k in keys]] for head,rows in quantities])

