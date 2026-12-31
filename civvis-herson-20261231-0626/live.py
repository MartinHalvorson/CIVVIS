"""Check later native outcomes against the merged planner revision."""
import subprocess, json,gzip,io,sys
from collections import Counter
repo=sys.argv[1]
def git(*args):return subprocess.check_output(['git','-C',repo,*args])
def includes(head,rev):
 return subprocess.run(['git','-C',repo,'merge-base','--is-ancestor',rev,head],stderr=subprocess.DEVNULL).returncode==0
start='2026-12-31T08:33:42Z';rev='720142945dca73420307f73a061cbc2857ee06de'
assert includes("origin/main",rev)
ref=git('rev-parse','origin/ledger').decode().strip()
records=[x for x in map(json.loads,git('show',ref+':results.jsonl').splitlines()) if x['utc']>=start and '-cont'not in x['tag']]
print(ref,len(records),'postmerge submissions')
seen=Counter();science=[];events=[]
for r in records:
 tag=r['tag']
 try:s=json.loads(git('show',ref+':runs/'+tag+'/summary.json'))
 except subprocess.CalledProcessError:continue
 builds=s.get('decider_revisions',[])
 if not builds or not all(includes(k,rev)for k in builds):continue
 seen[r.get('target')]+=1
 if s.get('victory_target')!='science': continue
 live='science-power-buys-fuel'in s.get('genome_treatments',{}).get('treatments',[])
 print(tag,builds[0][:10],r.get('difficulty'),r.get('outcome'),r.get('victory'),'armed',live,flush=True)
 if not live:continue
 science.append(tag)
 try:stream=git('show',ref+':runs/'+tag+'/events.jsonl.gz')
 except subprocess.CalledProcessError:continue
 for line in gzip.GzipFile(fileobj=io.BytesIO(stream)):
  if len(line)>6000 or (b'RESOURCE_COAL'not in line and b'RESOURCES:41'not in line): continue
  e=json.loads(line)
  if e.get('direction')=='buy' and e['kind']in ('deal_offer','deal_response','deal_quote_wait','deal_closed'):
   events.append(e)
print('build coverage',seen)
print('armed',len(science),'events',Counter(x['kind']for x in events))
json.dump(events,open('live-events.json','w'))
