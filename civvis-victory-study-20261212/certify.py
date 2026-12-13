from package_study import *
sys.path.insert(0,str(out))
import builds
rev='342f7659d859f774d910b0930709efd7103586d5'
old=(d/'legacy/source.ok').read_text().strip()
result={}
def check(role,r,src,patches,overlay=None):
 obs=builds.apply(r,patches,builds.tree(r))
 builds.verify(src,obs,overlay)
 tag=dict(source=r,snapshot=builds.digest(obs),files=len(obs),patches=patches)
 result[role]=tag
 print(role,len(obs),tag['snapshot'][:12],flush=True)
if len(sys.argv)==1:
 dirs=d/'diagnostic'
 check('scores',rev,dirs,['tourism'])
 check('priors',rev,dirs,['tourism','prior'],{'src/bin/gene_screen.rs':d/'priorbin/gene_screen.rs'})
 check('november',old,d/'legacy/source',[])
 check('saved',rev,Path.cwd(),['observer','six','cross'],{'src/bin/science_race.rs':d/'legacy/cross.rs'})
 check('pinned',rev,Path.cwd(),['observer','six'],{'src/bin/science_race.rs':d/'legacy/six.rs'})
 check('release',rev,Path.cwd(),['observer'],{'src/bin/science_race.rs':d/'science_race.rs'})
 check('bonus',rev,Path.cwd(),['observer','bonus'],{'src/bin/science_race.rs':d/'bonus.rs'})
 check('early',rev,Path.cwd(),['early'],{'src/bin/science_race.rs':d/'quick.rs'})
else:
 result=read(out/'builds.json')
 c=Path(sys.argv[1]).resolve()
 check('bridge',c.name,c/'source',['observer'])
 check('sources',rev,d/'explicit/source',['tourism','sources'])
 m=d/'refresh'/(d/'modern-id').read_text().strip()
 check('confirmation',m.name,m/'source',['observer'])
 s=d/'refresh'/(d/'stock-id').read_text().strip()
 if (s/'source/src/bin/science_race.rs').exists() and 'fn record_milestones(' in (s/'source/src/bin/science_race.rs').read_text():check('stock',s.name,s/'source',['observer'])
 check('removed',c.name,d/'removed/source',['observer','removed'])
dump_json(out/'builds.json',result)
