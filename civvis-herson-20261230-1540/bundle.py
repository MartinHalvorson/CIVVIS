from zipfile import ZipFile, ZIP_DEFLATED
from pathlib import Path
import hashlib
files = ['settler-study.md','audit.py','audit.log','paired-results.csv','walks.csv','orders/summary.json',
         'verify-example.log','cost.csv','post.log','live-latest.json','protocol.md','analysis_plan.md',
         'timing.md','protocol.sha256','delayed.json','verified.log']
with ZipFile('settler-evidence.zip','w',compression=ZIP_DEFLATED) as z:
    z.writestr('README.md',Path('README.md').read_text().split('## Local evidence')[0].rstrip()+'\n')
    for f in files:
        z.write(f)
    z.writestr('checksums.sha256',''.join(hashlib.sha256(Path(f).read_bytes()).hexdigest()+'  '+f+'\n' for f in files))
