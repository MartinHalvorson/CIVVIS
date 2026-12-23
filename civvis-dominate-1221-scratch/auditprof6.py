import sys,time,subprocess,os
sys.path.insert(0,'/Users/civvis/CIVVIS/tools'); import civvis_worktree_audit as A
R='/Users/civvis/CIVVIS'; real=subprocess.run
def run(cmd,*a,**k):
    t=time.time(); r=real(cmd,*a,**k); d=time.time()-t
    if d>.5: print('   ',round(d,1),' '.join(c for c in cmd if not c.startswith('/'))[:90])
    return r
A.subprocess.run=run
for w in ('civvis-repair-a-ruined-city-center-a323','civvis-housing-and-amenities-follow-the-host-9060'):
    p='/Users/civvis/'+w; b=A.git('rev-parse','--abbrev-ref','HEAD',repo=p); t=time.time(); sha=A.snapshot(R,p,b,{}); print(w[:40],'snapshot',sha and sha[:8],round(time.time()-t,1),'s'); ref=A.wip_ref(A.snapshot_name(R,p,b))
    for env in ({'GIT_NO_LAZY_FETCH':'1'},{}):
        t=time.time()
        try: q=real(['git','-C',R,'-c','gc.auto=0','push','--dry-run','--force','--porcelain','origin',f'{sha}:{ref}'],capture_output=True,text=True,timeout=100,env={**os.environ,**env}); print('  dry push',env,q.returncode,round(time.time()-t,1),'s',q.stderr[-150:].strip())
        except subprocess.TimeoutExpired: print('  dry push',env,'over 100 s')
