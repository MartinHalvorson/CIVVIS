from study import *
def run():
 rows=(d/'ledgerversions.txt').read_text().splitlines()
 tree=[(line[:10],line[11:21])for line in rows[::-1]]
 vals={}
 p=sp.Popen(['git','cat-file','--batch'],stdin=sp.PIPE,stdout=sp.PIPE,env=dict(os.environ,GIT_NO_LAZY_FETCH='1'))
 last=None
 out=[]
 for rev,date in tree:
  p.stdin.write(f"{rev}:docs/gene_ledger.json\n".encode());p.stdin.flush()
  oid,typ,*size=p.stdout.readline().split()
  if typ==b'missing':
   print('missing',rev);continue
  b=p.stdout.read(int(size[0])); assert p.stdout.read(1)==b'\n'
  j=json.loads(b)
  rule=j['rules'];gs=set(rule.get('deployment_genome',[]))
  if not gs: print('unknown',rev)
  if last is not None:
   down=last-gs;up=gs-last
   if len(down)>=10 or len(up)>=20:print(date,rev,len(last),len(gs),'off',len(down),'on',len(up))
  vals[rev]=sorted(gs)
  last=gs
 p.stdin.close();p.wait()
 (d/'ledgerversions.json').write_text(json.dumps(vals))
def read():
 x=json.loads((d/'ledgerversions.json').read_bytes());return [(r,set(q))for r,q in x.items()]
if __name__=='__main__':run()
