set -eu
rustfmt --edition 2021 --config skip_children=true magnus-probe/src/ai/advanced/{units,science_trade}.rs
for f in units science_trade; do diff -u guard-pre/src/ai/advanced/$f.rs magnus-probe/src/ai/advanced/$f.rs||test $? = 1;done > magnus-probe.patch
