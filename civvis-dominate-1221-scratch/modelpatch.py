import sys
p=sys.argv[1]; s=open(p).read(); a='serde_json::to_string(&game.workable_tile_yields(pos))'; assert s.count(a)==1
open(p,'w').write(s.replace(a,'serde_json::to_string(&game.modeled_tile_yields(pos))'))
