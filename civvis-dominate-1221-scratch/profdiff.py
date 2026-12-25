# profdiff.py BINARY_A BINARY_B SEED…: inclusive samples of each function, B minus A, summed over the games
import re,collections,subprocess,sys,time
A='simulate --players 6 --width 74 --height 46 --city-states 9 --turns 120 --speed online --map continents --shape flat --seed'.split()
def prof(b,seed):
    S='/private/tmp/claude-501/s/719078241382/scratchpad/prof.sample'
    p=subprocess.Popen([b,*A,seed],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); time.sleep(.15)
    subprocess.run(['/usr/bin/sample',str(p.pid),'12','1','-mayDie','-file',S],capture_output=True); p.wait()
    inc=collections.Counter(); stack=[]
    for l in open(S,errors='ignore').read().split('Total number in stack')[0].splitlines():
        m=re.match(r'^([ +!:|]*)(\d+) (.+?)  \(in',l)
        if not m: continue
        d=len(m[1]); n=int(m[2]); f=re.sub(r'(Cs)[0-9a-zA-Z]{10,13}_',r'\1_',m[3])
        while stack and stack[-1][0]>=d: stack.pop()
        if not stack: inc['TOTAL']+=n
        if f not in [s[1] for s in stack]: inc[f]+=n
        stack.append((d,f))
    return inc
X=collections.Counter(); Y=collections.Counter()
for s in sys.argv[3:]: X+=prof(sys.argv[1],s); Y+=prof(sys.argv[2],s)
print('total',X['TOTAL'],Y['TOTAL'])
short=lambda f: re.sub(r'^_R\w*?NtNtCs_|6civvis|NtB\w*?_','',f)[-90:]
for f in sorted(set(X)|set(Y),key=lambda f:-(Y[f]-X[f]))[:70]: print('%6d %6d %+6d  %s'%(X[f],Y[f],Y[f]-X[f],short(f)))
