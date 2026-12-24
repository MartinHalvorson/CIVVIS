# both.py theirs-first|ours-first FILE...: settle clashes by keeping both sides
import re,sys
order=sys.argv[1]
for p in sys.argv[2:]:
    s=open(p).read()
    def f(m):
        o,t=m.group(1),m.group(2); return t+('' if t.endswith('\n\n') or not t.startswith('## ') else '\n')+o if order=='theirs-first' else o+('' if o.endswith('\n\n') or not o.startswith('## ') else '\n')+t
    s,n=re.subn(r'<<<<<<< [^\n]*\n(.*?)(?:\|\|\|\|\|\|\| [^\n]*\n.*?)?=======\n(.*?)>>>>>>> [^\n]*\n',f,s,flags=re.S); open(p,'w').write(s); print(p,n,'clashes')
