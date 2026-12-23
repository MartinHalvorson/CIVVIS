import subprocess,os,time,tempfile,shutil,resource,sys
sys.path.insert(0,'/Users/civvis/civvis-build-times-follow-the-host-2e26/tools')
import civvis_worktree_audit as A
R='/Users/civvis/CIVVIS'
def cpu(): r=resource.getrusage(resource.RUSAGE_CHILDREN); return r.ru_utime+r.ru_stime
def t(f):
    a,c=time.time(),cpu(); x=f(); return x,time.time()-a,cpu()-c
def g(*a,env=None,cwd=None): return subprocess.run(['git','-C',cwd,'-c','gc.auto=0',*a],capture_output=True,text=True,env={**os.environ,**(env or {})})
trees=[p for p in A.worktrees(R) if os.path.isdir(p)]
tot={'status':[0,0],'walk':[0,0],'blank':[0,0],'copied':[0,0]}; dirty=0; n=0; same=0; start=time.time()
for p in trees:
    if time.time()-start>float(sys.argv[1]): break
    n+=1
    s,w,c=t(lambda:g('status','--porcelain',cwd=p)); tot['status'][0]+=w; tot['status'][1]+=c
    if not s.stdout.strip(): continue
    dirty+=1
    _,w,c=t(lambda:A.newest_edit(p)); tot['walk'][0]+=w
    with tempfile.TemporaryDirectory() as d:
        e={'GIT_INDEX_FILE':d+'/a'}
        def blank(): g('read-tree','HEAD',cwd=p,env=e); g('add','-u',cwd=p,env=e); return g('write-tree',cwd=p,env=e).stdout.strip()
        x,w,c=t(blank); tot['blank'][0]+=w; tot['blank'][1]+=c; w0=w
        i=g('rev-parse','--path-format=absolute','--git-path','index',cwd=p).stdout.strip(); e2={'GIT_INDEX_FILE':d+'/b'}
        def copied(): shutil.copy2(i,d+'/b'); g('read-tree','--reset','HEAD',cwd=p,env=e2); g('add','-u',cwd=p,env=e2); return g('write-tree',cwd=p,env=e2).stdout.strip()
        y,w,c=t(copied); tot['copied'][0]+=w; tot['copied'][1]+=c; same+=x==y
        print(f"{os.path.basename(p)[:50]:50} blank {w0:6.1f}s copied {w:5.1f}s same tree {x==y}")
print(n,'of',len(trees),'trees,',dirty,'dirty, same',same); print({k:(round(a,1),round(b,1)) for k,(a,b) in tot.items()},'(wall, cpu)')
