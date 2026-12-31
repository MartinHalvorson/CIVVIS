"""Check both recorded header settings and the intended treatment across jobs."""
import json
from pathlib import Path
from collections import Counter
import csv
builds=set()
for label in ('mixed','science','repeat'):
    folder=Path(label)
    n=150 if label!='repeat' else 300
    target='science,culture,religious,domination,score'
    if label=='mixed':
        target='science,culture,religious,diplomatic,domination,score'
    headers=[]
    for name in sorted(folder.glob('block_*.jsonl')):
        with name.open() as f:
            h=json.loads(next(f))
        assert h['kind']=='header' and h['speed']=='online' and h['difficulty']=='deity'
        assert h['handicap']=='rivals' and h.get('seat_cheat_level',0)==(0 if label=='mixed' else 2)
        assert h['rivals']=='firaxis-faithful' and h['rival_chairs']==5
        assert h['rival_mod']=='rhai-5-live' and h['rival_host_tactics'] and h['rival_live_yields']
        assert h['rival_war_pace']==560 and h['rival_victory_pace']==280
        assert h['rival_peace_rate']==65 and h['rival_luxury_sales']==60
        assert h.get('rival_statue')==('100:89-116' if label=='mixed' else None)
        assert h['victories']==target
        assert h['batch']['target_games']==h['batch']['target_seats']==n
        assert h['build']['commit']=='f7147e4a84dc7211470484daa9761fea38a26f69' and not h['build']['dirty']
        builds.add(h['build']['binary_sha256'])
        headers.append(h)
    assert len(headers)==(4 if label=='repeat' else 6)
    live=set((folder/'genome_baseline.txt').read_text().split())
    assert len(live)==(630 if label=='mixed' else 642)
    for tag in ('early-route-feeds-production','trade-growth-to-district'):
        assert tag in live
        if label=='repeat' and tag=='trade-growth-to-district':continue
        assert live-{tag}==set((folder/('genome_'+tag+'.txt')).read_text().split())
        rows=[r for r in csv.DictReader(open(folder/'pairs.csv')) if r['tag']==tag]
        print(label,tag, 'maps', len(rows), 'outputs changed',sum(int(r['row_changed']) for r in rows))
        for s in ['off','on']:
            print(s, sorted(Counter(r['ending_'+s] for r in rows if r['win_'+s]=='1').items()))
assert Path('repeat/genome_baseline.txt').read_bytes()==Path('science/genome_baseline.txt').read_bytes()
print('Distinct runner binaries',len(builds),sorted(builds))
