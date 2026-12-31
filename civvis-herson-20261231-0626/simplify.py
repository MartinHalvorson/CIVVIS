import pathlib,shutil,json,hashlib,sys
from pathlib import Path
root=Path.cwd()
assert root.name=='civvis-herson-20261231-0626'and root==root.resolve()
for path in ['plant','quote','fuel']:
 assert json.load(open(path+'-merged.json'))['state']=='MERGED' and not Path(path+'-squash.diff').read_bytes()
assert all(k in Path('archive.log').read_text()for k in ('Derived data reproduced','Raw game rows, all pairs, and tables reproduced'))
for l in open('checksums.sha256'):
 h,n=l.split()
 assert hashlib.sha256(Path(n).read_bytes()).hexdigest()==h
verify=Path(Path('verify-path.txt').read_text().strip())
assert verify.parent==root and verify.name.startswith('verify.') and (verify/'lab-games/reproduced.txt').read_bytes()==Path('tables.txt').read_bytes()
for p in (root/'bench',verify,root/'repaired',root/'base'):
 assert p.exists() and p.is_dir() and p==p.resolve() and not (p/'.git').exists()
assert (root/'bench/ci/civvis_orders').exists()
for f in ('repaired','base'):
 assert (root/f/'src/ai/advanced/science_power_fuel.rs').exists()
assert len(json.load(open('plant-delta.json'))['rows'])==218
for f in ('repaired','base'):
 actual=root/f/'src/ai/advanced/science_power_fuel.rs'
 assert ('let (shortfall, recurring)' in actual.read_text())
if '--clean' in sys.argv:
 for p in (root/'bench',verify,root/'repaired'):
  shutil.rmtree(p)
 for p in list((root/'base').iterdir()):
  if p.name in ('tools','deploy'):continue
  if p.is_dir()and not p.is_symlink():shutil.rmtree(p)
  else:p.unlink()
 print('Removed temporary Cargo cache, verification copies and extra source copies')
