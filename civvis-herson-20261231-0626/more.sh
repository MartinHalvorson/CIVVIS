set -eu
while ! test -s fuel-harness1.log;do sleep 12;done
bash gate.sh python3 reduce.py check >check-stage.log
python3 machine.py check
python3 overview.py check >overview-check.txt
bash gate.sh python3 fuel.py check >fuel-check.log
tail -6 fuel-check.log
