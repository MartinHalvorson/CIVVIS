import os,subprocess
S='/private/tmp/claude-501/s/925671207554/scratchpad/logs/'; R=os.path.expanduser('~/civvis-civ6-runs/control/'); n=0
for d in sorted(os.listdir(R)):
    if not (d.startswith('civvis-') and os.path.isdir(R+d)): continue
    os.makedirs(S+d,exist_ok=True)
    for f in os.listdir(R+d):
        p=R+d+'/'+f
        if os.path.isfile(p) and f.endswith(('.jsonl','.json','.txt')) and not os.path.exists(S+d+'/'+f):
            subprocess.run(['cp','-c',p,S+d+'/'+f],check=True); n+=1
print(n,'files',len(os.listdir(S)),'games')
