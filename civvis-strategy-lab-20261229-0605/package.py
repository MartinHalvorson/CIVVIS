"""Build the local evidence archive from an explicit list. Verify the actual extraction."""
from pathlib import Path
import csv,hashlib,json,os,re,sys,tempfile,zipfile,subprocess
root=Path(__file__).resolve().parent
archive=root/'strategy-evidence.zip'
def sha(data):return hashlib.sha256(data).hexdigest()
def include(k,name=None):
 p=root/k
 assert p.resolve()==p and p.is_file()and p.stat().st_size<32*1024**2
 b=p.read_bytes()
 if not k.endswith('.gz'):
  s=b.decode()
  assert '/Users/' not in s and 'ghp_'not in s and 'github_pat_'not in s and 'github.com/Civvis'not in s and 'mbp-m5'not in s,k
 if name is None:name=k
 assert name not in files
 files[name]=b
files={}
include('package-intro.md','README.md')
include('merge-records.json')
for name in ['strategy-review.md','comparisons.csv','technology-60.csv','paired-games.csv.gz','check-results.py','bundle-report.json','outcomes-by-block.json','uu-field.json']:include(name)
include('uu-counters.json')
include('recipe-test/verified.json','recipe-checks.json')
for k in ('README.md','show-pair.py','settings.json'):include('reproduce/'+k)
s=json.loads(files['reproduce/settings.json'])
for item in s['patches'].values():
 k='reproduce/'+item['patch'];include(k);assert sha(files[k])==item['patch_sha256']
ids=set()
for v in s['batches'].values():ids.add(v['baseline']);ids.update(q['rules'] for q in v.get('rule_arms',{}).values())
for h in sorted(ids):
 k='reproduce/rules/'+h+'.txt';include(k);assert sha(files[k])==h
assert len(json.loads(files['recipe-checks.json']))==6
for row in json.loads(files['recipe-checks.json']):
 assert row['matches_except_timing']and row['script']==sha(files['reproduce/show-pair.py'])
 assert row['app']==s['batches'][row['run']][row['arm']+'_binary']
report=files['strategy-review.md'].decode();assert '{{'not in report and '}}'not in report
for k in [n for n in files if n.endswith('.md')]:
 for p in re.findall(r'\]\(([^)]+)\)',files[k].decode()):
  assert p.startswith('https://')or p.startswith('#')or str(Path(k).parent/p) in files,(k,p)
assert len(json.loads(files['uu-counters.json'])['first'])==48
files['SHA256SUMS']=''.join(sha(b)+'  '+k+'\n'for k,b in sorted(files.items())).encode()
with tempfile.TemporaryDirectory(dir=root)as z:
 folder=Path(z);tmp=folder/'result.zip'
 with zipfile.ZipFile(tmp,'w')as f:
  for n,b in files.items():
   info=zipfile.ZipInfo(n,date_time=(2026,12,29,0,0,0));info.external_attr=0o100644<<16
   f.writestr(info,b,compress_type=zipfile.ZIP_STORED if n.endswith('.gz')else zipfile.ZIP_DEFLATED)
 with zipfile.ZipFile(tmp)as f:
  assert f.testzip()is None;f.extractall(folder)
 for r in (folder/'SHA256SUMS').read_text().splitlines():
  h,k=r.split('  ');assert h==sha((folder/k).read_bytes())
 for cmd in [['check-results.py'],['reproduce/show-pair.py','--check']]:
  subprocess.run([sys.executable,'-I',*cmd],cwd=folder,check=True)
 os.replace(tmp,archive)
print(len(files),'files',len(files['strategy-review.md'].split()),'words',archive.stat().st_size,'bytes',sha(archive.read_bytes()))
