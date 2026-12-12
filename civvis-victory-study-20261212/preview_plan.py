#!/usr/bin/env python3
import os,sys,json,subprocess
from pathlib import Path
c=Path(os.environ["C"])
res=json.loads(subprocess.check_output([c/'flags',*sys.argv[1:]],stderr=subprocess.PIPE))
print(json.dumps(res["reported"]))
