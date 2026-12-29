from pairs import LAB,summary
import json,statistics
def label(k):return json.loads((LAB/'native-counters'/k/'paired.json').read_text())
first=label('uu')
def unique(k):return [q for q in label(k) if q['group']=='unique']
orig=unique('uu');others=[unique('uu-1'),unique('uu-0')]
keys=['instructions','cycles','cpu','wall']
warm=[]
for a,b,c in zip(orig,*others,strict=True):
 for k in ('tag','n','changed'):assert a[k]==b[k]==c[k]
 warm.append(dict(tag=a['tag'],**{k:(b[k]+c[k])/2 for k in keys}))
def fmt(m):return ('%+.3f ± %.3f'%(m['mean'],m['se'])).replace('-', '−')
lines=['### How much work the Archer check adds','',
 'The same two versions gave identical decisions on the 5,129 frames through turn 60 in the 40 recent histories where the civilization trains an ordinary Archer. The first timed replay of the eight targeted openings reversed the original order of the two controllers. Every recorded decision from each version reproduced. The first game alone gave +82.05 in elapsed log percent with +2.75 in CPU and +0.45 in instructions. Repeat those eight histories twice, swapping which version runs first. Average the two extra log changes within each history and keep the original result separate.','',
 '| Sample | Instructions | Cycles | CPU | Elapsed |','|---|---:|---:|---:|---:|']
for g,v in [('Ordinary, 40',[q for q in first if q['group']=='ordinary']),('Maya and Nubia, 8',orig),('Maya and Nubia, 8 repeated',warm)]:
 lines.append('| '+' | '.join([g]+[fmt(summary([q[k]for q in v]))for k in keys])+' |')
lines+=['','All figures are mean log changes × 100 with one standard error over histories. Elapsed time can vary with other work on the machine. Counts include the work required by different orders in the targeted sample.']
(LAB/'uu-time.md').write_text('\n'.join(lines)+'\n')
(LAB/'uu-counters.json').write_text(json.dumps(dict(first=first,repeat=others,mean_repeats=warm),indent=1)+'\n')
print('\n'.join(lines[-5:-2]))
