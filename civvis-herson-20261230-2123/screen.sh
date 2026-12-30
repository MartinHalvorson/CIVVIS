set -eu
export SSL_CERT_FILE="$(python3 -m certifi)" PYTHONPATH=tools
label=$1
shift
git rev-parse HEAD > "$LAB/$label.rev"
python3 -u tools/deity_gene_screen.py run --mode paired --genes early-route-feeds-production,trade-growth-to-district --games 150 --confirm-blocks 2 --block-stride 100000 --hosted --work-dir "$LAB/$label" --json "$LAB/$label.json" --markdown "$LAB/$label.md" "$@"
