from package_study import *
data=list(csv.DictReader((out/'live.csv').open()))
idx={r['tag']:r for r in read(d/'cohorts.json')}
seen=set()
report={}
for row in data:
 tag=row['tag'];r=idx[tag];src=d/'live'/r['seg'][-1]
 s=read(src)
 names=sorted(r['genome']);forced=s['forced']
 assert digest(names)==row['treatment_sha256']
 assert len(names)==len(set(names))
 assert len(forced)==len(set(forced))
 assert len(forced)==int(row['force'])
 assert set(names)==set(s['genome_treatments']['treatments'])
 seen.update(names);seen.update(forced)
 report[tag]=dict(reported=set(names),forced=set(forced))
keys=sorted(seen)
codes={t:i for i,t in enumerate(keys)}
def bits(values):return format(sum(1<<codes[t] for t in values),'x')
dump_json(out/'roster-tags.json',keys)
dump_csv(out/'rosters.csv',[dict(tag=tag,**{key:bits(ids) for key,ids in roster.items()})for tag,roster in sorted(report.items())])
print(len(report),'rosters',len(keys),'unique policies')
for l,seq in [('science',['20261127T075243','20261128T023758','20261128T132056']),('culture',['20261128T011330','20261128T021336','20261128T030518'])]:
 for stage,t in zip(['pre','middle','post'],seq):
  tag='civvis-t7-'+t+'Z'
  s=read(d/'live'/tag)
  assert s['victory_target']==l
  row=dict(tag=tag,victory_target=l,forced=s['forced'],genome_treatments={k:s['genome_treatments'][k] for k in ('treatments','forced')})
  dump_json(out/'snapshots'/l/(stage+'.json'),row)
