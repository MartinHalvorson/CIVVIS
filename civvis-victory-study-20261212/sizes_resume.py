"""Adjust future study invocations only. No access to processes or raw data."""
from pathlib import Path
import sys,os
d=Path(os.environ['D'])
c=Path(os.environ['C'])
assert c.parent==d/'refresh'
orig={
 d/'pilot.jobs':(4,12),d/'focused.jobs':(4,12),d/'faith.jobs':(1,3),
 d/'priors.jobs':(2,5),d/'legacy'/'jobs':(1,5),
 d/'legacy'/'saved.jobs':(1,3),d/'legacy'/'six.jobs':(1,3),
 d/'legacy'/'subset.jobs':(2,3)}
for x in ('science','culture'):
 orig[c/f'transfer-{x}.jobs']=(2,4)
 orig[c/f'blind-{x}.jobs']=(2,6 if x=='science' else 5)
assert sys.argv[1] in ('low','original')
for p,(low,full) in orig.items():
 n=full if sys.argv[1]=='original' else low
 f=p.with_suffix('.numtmp')
 f.write_text(str(n)+'\n')
 f.replace(p)
 print(p.name,n)
