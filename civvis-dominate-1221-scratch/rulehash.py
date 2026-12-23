import json,re,subprocess,sys
def show(rev,p): return open(p).read() if rev=='.' else subprocess.run(['git','show',f'{rev}:{p}'],capture_output=True,text=True,check=True).stdout
def fp(rev):
    s=show(rev,'src/rules.rs'); i=s.index('pub const DATA_FILES'); s=s[i:s.index('];',i)]
    names=re.findall(r'"(\w+)",\s*include_str!\("\.\./(data/\w+\.json)"\)',s); assert len(names)==31,len(names)
    b=json.dumps({n:json.loads(show(rev,p)) for n,p in names},sort_keys=True,separators=(',',':'),ensure_ascii=False).encode()
    h=0xcbf29ce484222325
    for x in b: h=((h^x)*0x100000001b3)&0xffffffffffffffff
    return f'fnv1a64:{h:016x}'
for r in sys.argv[1:]: print(r,fp(r))
