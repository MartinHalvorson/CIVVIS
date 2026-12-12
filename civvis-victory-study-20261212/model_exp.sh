set -euo pipefail
nice -n 14 python3 "$D/modelrun.py" 0 3 3 2 old contact
nice -n 14 python3 "$D/modelrun.py" status old contact current
nice -n 14 python3 "$D/modelrun.py" 3 189 21 3 current old contact
nice -n 14 python3 "$D/modelrun.py" status old contact current
