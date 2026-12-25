# adds the DZ probe (one line per disaster event and per thing it did) to a scratch worktree. dzprint.py WORKTREE
import sys,re
p=sys.argv[1]+'/src/game/disasters.rs'; s=open(p).read()
def r(a,b):
    global s
    assert s.count(a)==1,(s.count(a),a[:90]); s=s.replace(a,b)
P='eprintln!("DZ {:?} %s", std::thread::current().id()%s);'
def after(sig,line):
    global s
    i=s.index(sig); assert s.count(sig)==1,sig; j=s.index('{\n',i)+2; s=s[:j]+'        '+line+'\n'+s[j:]
after('pub fn resolve_eruption(',P%('E ERUPTION {severity} {}',', self.turn'))
if 'fn drive_storm(' in s:
    # one event a turn, as the game's log has it, however many steps it takes
    after('fn drive_storm(',P%('E {} {} {}',', storm.kind, storm.severity, self.turn'))
    r("        self.tally_disaster(class);\n        self.note_disaster(storm.pos,","        "+P%('E {} {} {}',', class, severity, self.turn')+"\n        self.tally_disaster(class);\n        self.note_disaster(storm.pos,")
else:
    after('pub(super) fn strike_storm(',P%('E {} {} {}',', storm.kind, storm.severity, self.turn'))
after('pub fn resolve_flood(',P%('E FLOOD {severity} {}',', self.turn'))
after('pub(super) fn tally_disaster_tile(',P%('T',''))
r("        *held += 1.0;\n","        *held += 1.0;\n        "+P%('F','')+"\n")
i=s.index('pub(super) fn disaster_population_loss('); j=s.index('if city.pop < before {\n',i)+len('if city.pop < before {\n'); s=s[:j]+'            '+P%('P {}',', before - city.pop')+'\n'+s[j:]
i=s.index('fn hurt_by_disaster('); j=s.index('if hp <= 0 {\n',i)+len('if hp <= 0 {\n'); s=s[:j]+'            '+P%('U','')+'\n'+s[j:]
open(p,'w').write(s)
