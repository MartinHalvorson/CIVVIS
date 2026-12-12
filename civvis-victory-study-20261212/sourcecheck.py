from package_study import *
import live_status as ls
ref=os.environ['L']
repo=Path.cwd()
rows=[g for g in read(d/'rows.json') if ls.level(g['row']['difficulty'])==8]
files={f'runs/{ls.last_segment(g)["tag"]}/summary.json':g['key']for g in rows}
available=set()
for line in subprocess.check_output(['git','ls-tree','-r','--name-only',ref,'--','runs'],env=dict(os.environ,GIT_NO_LAZY_FETCH='1')).decode().splitlines():
 if line in files:available.add(line)
print('expected',len(files),'in tree',len(available),'on disk',sum((d/'live'/k.split('/')[1]).is_file()for k in files))
print('missing cached',sum(not(d/'live'/k.split('/')[1]).is_file()for k in available))
print('absent by family',Counter((g['family'],g['row']['outcome'])for g in rows if f'runs/{ls.last_segment(g)["tag"]}/summary.json' not in available))
