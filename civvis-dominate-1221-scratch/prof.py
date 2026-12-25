# prof.py BINARY SEED PATTERN: inclusive share of functions matching PATTERN on one of the cost check's games
import re,collections,subprocess,sys,time
b,seed,pat=sys.argv[1:4]; S='/private/tmp/claude-501/s/719078241382/scratchpad/prof.sample'
A='simulate --players 6 --width 74 --height 46 --city-states 9 --turns 120 --speed online --map continents --shape flat --seed'.split()
p=subprocess.Popen([b,*A,seed],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); time.sleep(.15)
subprocess.run(['/usr/bin/sample',str(p.pid),'10','1','-mayDie','-file',S],capture_output=True); p.wait()
tot=0; inc=collections.Counter(); own=collections.Counter(); stack=[]
for l in open(S,errors='ignore').read().split('Total number in stack')[0].splitlines():
    m=re.match(r'^([ +!:|]*)(\d+) (.+?)  \(in',l)
    if not m: continue
    d=len(m[1]); n=int(m[2]); f=re.sub(r'::h[0-9a-f]{16}','',m[3])
    while stack and stack[-1][0]>=d: stack.pop()
    if not stack: tot+=n
    if f not in [s[1] for s in stack]: inc[f]+=n
    stack.append((d,f))
print('samples',tot)
for f,n in inc.most_common():
    if re.search(pat,f) and n*200>tot: print('%5.1f%%'%(100*n/tot),f[:150])
