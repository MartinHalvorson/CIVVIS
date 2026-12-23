import sys,time,subprocess,os
sys.path.insert(0,'/Users/civvis/CIVVIS/tools'); import civvis_worktree_audit as A
R='/Users/civvis/CIVVIS'; t=time.time(); remote=A.saved_snapshots(R); print('ls-remote',round(time.time()-t,1),'s',len(remote),'refs')
local=set(open('/private/tmp/claude-501/s/925671207554/scratchpad/objs.txt').read().split()); print('saved snapshots whose commit is not on this disk',sum(s not in local for s in remote.values()))
trees=[p for p in A.worktrees(R) if os.path.isdir(p)]; dirty=[]
for p in trees:
    if A.git('status','--porcelain',repo=p).strip(): dirty.append(p)
print('dirty',len(dirty)); n=0
for p in dirty:
    b=A.git('rev-parse','--abbrev-ref','HEAD',repo=p) or 'HEAD'; sha=remote.get(A.wip_ref(A.snapshot_name(R,p,b)))
    if sha is None: print('  new',os.path.basename(p)); continue
    here=sha in local
    if here: n+=1; continue
    t=time.time()
    try: r=subprocess.run(['git','-C',R,'-c','gc.auto=0','log','-1','--format=%T %P',sha,'--'],capture_output=True,text=True,timeout=60); r=r.returncode
    except subprocess.TimeoutExpired: r='over 60 s'
    print('  not here',os.path.basename(p)[:50],r,round(time.time()-t,1))
print('snapshots already here',n)
