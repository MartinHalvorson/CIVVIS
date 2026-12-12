from pathlib import Path
import json,collections,os,datetime,subprocess as sp, re,sys,time
d=Path(os.environ['D'])
p=sp.check_output(['ioreg','-r','-n','AppleSmartBattery','-w0'],text=True)
def v(key):
 m=re.search(r'^\s+"'+key+r'" = ([A-Za-z0-9]+)',p,re.M)
 return m[1] if m else '0'
cur=int(v('Amperage'))
if cur>2**63:cur-=2**64
ac=v('ExternalConnected')
l=sp.check_output(['sysctl','-n','vm.loadavg'],text=True).split()[1]
now=time.time()
print(time.strftime('%H:%M:%S',time.gmtime()),'AC',ac,v('CurrentCapacity')+'%',v('AppleRawCurrentCapacity'),'mAh',cur,'mA','load',l,flush=True)
def record(folder):
 return sum(len(p.read_bytes().splitlines())for p in folder.glob('*/*.jsonl')if not p.name.startswith('subset18-'))
for group,target in [('history',288),("early",528),("pilot",3456),("allOpen",384),("religiousOpen",48),('confirm',0),('validate',0)]:
 if (d/group).is_dir():
  print(group,record(d/group),'/',target,end=' ')
print()
for sample,n in [('replication',320),('replication2',672)]:
 if (d/'legacy'/sample).is_dir():print(sample,record(d/'legacy'/sample),'/',n,end=' ')
print('subsets',sum(len(p.read_bytes().splitlines())for p in (d/'legacy').glob('replication*/modern/subset18-*.jsonl')),'/ 408',end=' ')
print('boards',sum(':' in x[:7] for x in (d/'boards-2.log').read_text().splitlines()),'of 405, series',len(list((d/'series-fresh').glob('*.csv'))))
print('models',end=' ')
for f in sorted((d/'model').iterdir()):
 if f.is_dir():
  print(f.name,sum(max(0,(len(q.read_bytes().splitlines())-1)//6)for q in f.glob('*.jsonl')),end=' ')
print()
for n in ['history','middle','early','pilot','supplement','focused','factor','prior-smoke','prior-run','legacy-run','model-tail','model_exp','boards','cargo-race-ci','orders-ci','confirm','validate']:
 p=d/(n+'.log')
 if p.is_file():
  lines=p.read_text(errors='replace').strip().splitlines()
  last=lines[-1] if lines else ''
  if n in ['orders-ci','cargo-race-ci'] and not 'full'in sys.argv:continue
  if n!='boards'and 'full'not in sys.argv and not ('launch'in last or 'error'in last.lower()or 'Exception'in last):continue
  print(n,round((now-p.stat().st_mtime)/60,1),last.replace('2026-12-12T','')[:89])
