"""Verify the published comparison tables from the paired CSV, using Python 3."""
import csv
import math
import random
import statistics
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPORT = (HERE / 'settler-study.md').read_text(encoding='utf-8')
PROFILES = {'mixed':'Mixed','science':'Assisted','unassisted':'Unassisted','timing':'Repeat'}
RULES = {'settler-founds-close-to-home':'Search','settle-sooner':'Price','settler-turns-home-at-once':'Immediate'}
groups = defaultdict(list)
shared = defaultdict(list)
with (HERE / 'paired-results.csv').open(newline='', encoding='utf-8') as f:
    for r in csv.DictReader(f):
        groups[(r['profile'], r['tag'])].append(r)
        shared[int(r['seed'])].append(r)
        for side in ['off','on']:
            if r['profile'] != 'mixed':
                assert r['target'] == 'science'
                assert r['win_'+side] == r['science_win_'+side]
assert len(shared) == 1200 and len(groups) == 8
for seed, rows in shared.items():
    assert len(rows) == 2
    def baseline(r):
        side = '_off' if r['tag'] == 'settle-sooner' else '_on'
        return ([r[k] for k in ('profile','block','seat','civ','target')],
                [v for k,v in r.items() if k.endswith(side)])
    assert baseline(rows[0]) == baseline(rows[1]), seed

def signed(x):
    return f'{x:+.2f}'.replace('-', '−')

def paired_stat(rows, key):
    a, b = key+'_off', key+'_on'
    differences = [float(r[b])-float(r[a]) for r in rows if r[a] and r[b]]
    se = statistics.stdev(differences)/math.sqrt(len(differences))
    return f'{signed(statistics.mean(differences))} ± {se:.2f}'

def check_row(profile, tag, values):
    line = '| ' + ' | '.join([PROFILES[profile], RULES[tag], *values]) + ' |'
    assert line in REPORT, line

for (profile, tag), rows in sorted(groups.items()):
    assert len(rows) == 300 and len(set(r['seed'] for r in rows)) == 300
    rows.sort(key=lambda r:int(r['seed']))
    blocks = [rows[:150], rows[150:]]
    wins = []
    diffs = []
    for i, block in enumerate(blocks):
        assert all(int(r['block']) == i for r in block)
        w0, w1 = (sum(int(r['win_'+side]) for r in block) for side in ('off','on'))
        wins.append(f'{w0} → {w1}')
        diffs.append([int(r['win_on'])-int(r['win_off']) for r in block])
    changes = diffs[0]+diffs[1]
    gains, losses = changes.count(1), changes.count(-1)
    n = gains + losses
    p = min(1, 2 * sum(math.comb(n,i) for i in range(min(gains,losses)+1)) / 2**n)
    rng = random.Random(19601030)
    boot = sorted(sum(sum(rng.choices(d, k=150)) for d in diffs)/3 for _ in range(20000))
    ci = f'{boot[499]:+.1f} to {boot[19499]:+.1f}'.replace('-', '−')
    check_row(profile, tag, [*wins, f'{gains} / {losses}', signed(sum(changes)/3),
                             ci, '<0.0001' if p < 0.0001 else f'{p:.4f}'])
    for keys in [('city3','cities60','techs60','sci60','prod100','log_cpu','log_elapsed'),
                 ('founder_age','founded','major_minor','barbarian','cityloss')]:
        check_row(profile, tag, [paired_stat(rows,k) for k in keys])
    totals = [sum(int(r['win_'+side]) for r in rows) for side in ('off','on')]
    print(PROFILES[profile], RULES[tag], *totals, f'{sum(changes)/3:+.2f} pp', ci, f'p={p:.7f}')
print('Verified all 24 table rows and the shared baseline on each of 1,200 seeds.')

