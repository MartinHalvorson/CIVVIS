from study import *
import re
files=[p for p in Path('src').rglob('*.rs') if not 'test'in p.as_posix() and p.name not in ('genes.rs','gene_ledger.rs','treatment_flags.rs')]
uses=Counter()
for p in files:
 for line in p.read_text().splitlines():
  if line.lstrip().startswith('//'):continue
  uses.update(re.findall(r'\.([A-Za-z_0-9]+)\b',line))
for l in refs:
 a=dropped(l)|held
 print(l,len(a))
 unused=sorted((t,reg[t].field)for t in a if not uses[reg[t].field])
 print('no reads',len(unused),[t for t,k in unused])
 print('misc without', [t for t in reg if t.startswith(('culture-','science-','band-','campus-')) and not uses[reg[t].field] and t not in a])
