import json, hashlib, zipfile
from pathlib import Path
def bundle(name,files):
    with zipfile.ZipFile(name,'w',compression=zipfile.ZIP_DEFLATED,compresslevel=3) as z:
        checks=[]
        for k in files:
            data=Path(k).read_bytes()
            if k.endswith('manifest.json') or k=='protocol.sha256':
                data=data.replace((str(Path.cwd())+'/').encode(),b'')
                if k.endswith('manifest.json'):assert json.loads(data)
            assert b'/Users/' not in data and b'/home/' not in data, k
            checks.append(hashlib.sha256(data).hexdigest()+'  '+k)
            z.writestr(k,data)
        assert len(files)==len(set(files))
        z.writestr('checksums.sha256','\n'.join(checks)+'\n')
    print(name,Path(name).stat().st_size,len(files))
def main():
    both=['study.md','source','protocol.md','protocol.sha256','pair_tables.py','tables.txt','verified.log']
    files=both+['README.md','integrity.py','stream-check.csv','planner-genome.txt','plant.patch','plant-delta.json','damage.py','damaged-plants.json','plant_replay.py','plant-commit','native.py','native.txt','persistence.py','persistence.txt','cases.json',
            'mixed.csv','science.csv','quote-commit','quote-base','quote-review.patch','quote-audit.log',
            'fuel-1.patch','fuel-3.patch','fuel-commit','cost.csv','cost-final.py','validation.md','validation.sha256','run_orders.py',
            'audit.py','audit_selected.py','dropped.py','build.sh','quoted_replay.py','reduce.py',
            'machine.py','receipts.py','actual.py','fuel.py','lights.py','follow.py','review.py','overview.py']
    for g in ('dev','check'):
        files.extend([g+'.csv',g+'-candidate.json',g+'-selected.json','sales-'+g+'.json'])
        files.extend([p+'-'+g+'.csv'for p in ('audit','selected','actual','fuel','follow','lights')])
    bundle('lab-evidence.zip',files)
    files=both+['RAW.md','summarize.py']
    for label in ('mixed','science'):
        files.extend([label+'.rev',label+'.json',label+'/manifest.json'])
        for glob in ('block_*.jsonl','genome_*.txt'):
            files.extend(str(p)for p in sorted(Path(label).glob(glob)))
    bundle('lab-games.zip',files)
if __name__=='__main__':main()
