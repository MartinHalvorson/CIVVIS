from pathlib import Path
p=Path('code-pairs.py');s=p.read_text()
ix=s.index('if label=="slot"');end=s.index('profile=\'rhai-5-live-' ,ix)
s=s[:ix]+'''assert label=='uu'
shape,civ,rep=arm_name.split('-')
assert shape in ['whole','science','unassisted'] and civ in ['Nubia','Maya','Rome'] and rep in ['1','2']
start={'unassisted':1867000000,'whole':1867200000,'science':1867400000}[shape]
if civ=='Maya':start+=100000
if rep=='2':start+=600000
total=48
if civ=='Rome':
 assert rep=='1' and shape=='whole'
 total=16;start=1868200000
'''+s[end:]
s=s.replace("d=LAB/(label+'-'+arm_name);", """assert 'outgunned-seat-opens-armed' in tags
settings=[*settings,'--seat-civ',civ]
d=LAB/(label+'-'+arm_name);""").replace("assert x['game']==y['game']==s-start","assert x['game']==y['game']==s-start and x['civ']==civ and y['civ']==civ")
Path('uu-pairs.py').write_text(s)
