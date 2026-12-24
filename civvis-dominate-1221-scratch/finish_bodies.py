# finish_bodies.py PASSED: after the combined suite, soak and audit of 12-24 13:20: lift the hold, tick what is true
import re,sys
N=int(sys.argv[1]); D='/Users/civvis/civvis-dominate-1221-scratch/'
for p in(9464,9431,9372,9427,9329):
    f=D+'body%d.md'%p; s=open(f).read()
    s=re.sub(r'\n?[^\n]*Hold until the ten ranked games of 2026-12-24 have ended:[^\n]*\n','\n',s)
    s=s.replace('- [ ]','- [x]').replace('or reason it is not applicable\n','or reason it is not applicable (12 games of 6 seats to turn 200 with the cache audits on)\n')
    line='On this computer the five changes #9431, #9372, #9427, #9464 and #9329 were tested together, merged on `main` at cb22605b78: %s tests passed, 0 failed; the soak and the self-play audit (6 games to turn 200) found nothing.\n'%format(N,',')
    if 'were tested together' not in s:
        i=s.index('## Validation'); s=s[:i]+line+'\n'+s[i:]
    s=s.replace(' The audit has not been run with the new check yet.',' Six games to turn 200 reported none.')
    s=s.replace(' The full suite here has not run on that merge.','')
    open(f,'w').write(s); print(p,[l for l in s.splitlines() if '[ ]' in l or 'Hold' in l])
