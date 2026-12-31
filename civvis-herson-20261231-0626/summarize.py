"""Read back settings, genomes, maps and seats from each of the two hosted runs."""
import math, csv, json, sys, statistics
from pathlib import Path

profiles={'mixed':1973100000,'science':1973400000}
rules=['chemistry-before-the-rocket','campus-building-claims-the-queue','power-the-laboratory-2']
snapshots=('science','production','techs','cities','population','districts','alive')
def extract(x):
    row=dict(win=int(x['win']),alive=int(x['alive']),science_win=int(x['win'] and x['victory']=='science'),
             city_losses=x['cities_lost'],civilian_losses=x['civilians_lost'],end=x['turn'],victory=x['victory'],
             cpu=100*math.log(x['cpu_secs']/x['turn']),elapsed=100*math.log(x['secs']/x['turn']))
    snaps={r['turn']:r for r in x['trace']}
    for t in (60,100,125,150):
        for k in snapshots:
            row[k+str(t)]=float(snaps[t][k])if t in snaps else None
    return row
def matches(label):
    folder=Path(label)
    manifest=json.load(open(folder/'manifest.json'))
    rev=Path(label+'.rev').read_text().strip()
    assert rev==Path('source').read_text().strip() and len(manifest['confirm_runs'])==2
    expected=set((folder/'genome_baseline.txt').read_text().split())
    assert expected & set(rules)==set(rules[1:] if label=='science' else rules[1:2])
    build=set()
    def read(name,tag,start):
        on=set((folder/('genome_'+tag+'.txt')).read_text().split())
        if tag!='baseline':assert expected^on=={tag}
        result={}
        with (folder/Path(name).name).open()as f:
            h=json.loads(next(f))
            assert h['kind']=='header' and h['build']['commit']==rev and not h['build']['dirty']
            build.add(h['build']['binary_sha256'])
            assert (h.get('seat_cheat_level',0),h['rival_mod'],h['speed'],h['map'],h['turns'],h['players'],h['rival_chairs'],h['difficulty'],h['city_states'],h['width'],h['height'])==(2 if label=='science' else 0,'rhai-5-live','online','continents',250,6,5,'deity',9,74,46)
            assert ('diplomatic' in h['victories'])==(label=='mixed')
            assert h['handicap']=='rivals' and h['rivals']=='firaxis-faithful'
            assert h['rival_host_tactics'] and h['rival_live_yields']
            assert h['rival_war_pace']==560 and h['rival_peace_rate']==65 and h['rival_luxury_sales']==60 and h['rival_victory_pace']==280
            assert len(set(h['genes']))==len(h['genes'])
            for l in f:
                r=json.loads(l)
                if r['kind']!='game':continue
                assert {k for k,v in zip(h['genes'],r['genome'],strict=True) if v=='1'}==on
                if label=='science': assert r['player_target']=='science'
                seed=r['seed']
                assert seed not in result
                result[seed]=r
        assert set(result)==set(range(start,start+150))
        return result
    rows=[]
    for b in manifest['confirm_runs']:
        start=b['start_seed']
        assert start==profiles[label]+100000*b['block']
        base=read(b['baseline_jsonl'],'baseline',start)
        assert set(rules)=={a['tag']for a in b['arms']}
        for a in b['arms']:
            tag=a['tag']
            assert a['baseline_was_on']==(tag in expected) and not a['replaced_siblings']
            other=read(a['jsonl'],tag,start)
            for seed,x in sorted(base.items()):
                y=other[seed]
                assert all(x[k]==y[k]for k in ('civ','seat','player_target','seed','starting_land','difficulty'))
                row=dict(profile=label,tag=tag,block=b['block'],seed=seed,baseline_on=int(tag in expected),seat=x['seat'],civ=x['civ'],target=x['player_target'])
                p,q=(y,x) if tag in expected else (x,y)
                for side,game in [('off',p),('on',q)]:
                    row.update({k+'_'+side:v for k,v in extract(game).items()})
                row['changed']=int(any(x[k]!=y[k] for k in x if k not in ('game','genome','cpu_secs','secs')))
                row['trace_changed']=int(x['trace']!=y['trace'])
                rows.append(row)
    assert len(build)==1 and len(rows)==900 and len({r['seed'] for r in rows})==300
    print(label,len(rows),'pairs, binary',next(iter(build)))
    report=json.load(open(label+'.json'))
    for res in report['results']:
        r=[x for x in rows if x['tag']==res['tag']]
        delta=[x['win_on']-x['win_off']for x in r]
        ref=res['metrics']['win_pp']
        assert len(delta)==300 and ref['n_on']==ref['n_off']==300 and ref['paired']
        assert math.isclose(statistics.mean(delta)*100,ref['delta'],abs_tol=1e-8)
        assert math.isclose(statistics.stdev(delta)*100/math.sqrt(300),ref['se'],abs_tol=1e-8)
        print(res['tag'],round(ref['delta'],3),round(ref['se'],3),res['block_confirmation']['status'])
    return rows
if __name__=='__main__':
    for label in sys.argv[1:]:
        rows=matches(label)
        with open(label+'.csv','w',newline='') as f:
            w=csv.DictWriter(f,fieldnames=rows[0]);w.writeheader();w.writerows(rows)
