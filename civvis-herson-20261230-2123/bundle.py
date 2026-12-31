"""Write a portable evidence pack, including the unmodified simulated game rows."""
import json, hashlib, zipfile
from pathlib import Path
def digest(b):
    return hashlib.sha256(b).hexdigest()
def bundle(name,files):
    with zipfile.ZipFile(name,'w',compression=zipfile.ZIP_DEFLATED,compresslevel=3) as z:
        checks=[]
        for k in files:
            data=Path(k).read_bytes()
            if k.endswith('manifest.json'):
                data=data.replace((str(Path.cwd())+'/').encode(),b'')
                assert json.loads(data)
            assert b'/Users/' not in data and b'/home/' not in data, k
            checks.append(digest(data)+'  '+k)
            z.writestr(k,data)
        z.writestr('checksums.sha256','\n'.join(checks)+'\n')
    print(name,Path(name).stat().st_size,len(files))
def main():
    files=['README.md','trade-study.md','tables.py','tables.txt','native.py','native.txt',
           'recordings.csv','offers.csv','cost.csv','changed.csv','quoted.csv',
           'paired-results.csv','verified.log','headers.log','protocol.md','readback-plan.md',
           'holdout.md','fresh/plan.md','repeat-plan.md','protocol.sha256',
           'guard-2.patch','guard-review.patch','guard-noreasons.log','firststep.log','freshsteps.log']
    bundle('trade-evidence.zip',files)
    files=['RAW.md','analyze.py','verify.py','audit_headers.py','tables.py','tables.txt','verified.log','headers.log']
    for label in ('mixed','science','repeat'):
        files.extend([label+'.rev',label+'.json',label+'/manifest.json'])
        for glob in ('block_*.jsonl','genome_*.txt'):
            files.extend(str(p)for p in sorted(Path(label).glob(glob)))
    bundle('trade-games.zip',files)
if __name__=='__main__':main()
