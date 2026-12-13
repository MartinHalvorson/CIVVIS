"""Watch only the named local study processes, up to a bounded time."""
import os,subprocess as sp,sys,time
d=os.environ['D']
limit=time.monotonic()+float(sys.argv[1])
def actual():
    text=sp.check_output(['ps','-U',os.environ['USER'],'-o','pid=,state=,command='],text=True)
    return {int(row[0]):row[2] for line in text.splitlines() if len(row:=line.split(None,2))==3 and 'Z' not in row[1] and d+'/' in row[2]}
wanted=[int(i)for i in sys.argv[2:]]
initial=actual()
print("Verified active",sorted(set(wanted)&initial.keys()),flush=True)
while True:
    active=actual()
    finished=[i for i in wanted if i not in active or active[i]!=initial.get(i)]
    if finished:print('ended',finished,flush=True);break
    left=limit-time.monotonic()
    if left<=0:print("still active",wanted,flush=True);break
    time.sleep(min(left,25))
