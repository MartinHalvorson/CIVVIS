#!/bin/sh
# The compiler as a pull request's jobs run it: reading the crate on every core
# of the runner, and for the unit tests with a short list of LLVM's passes.
#
#   RUSTC_WORKSPACE_WRAPPER=tools/rustc_threads.sh cargo test ...
#
# Cargo then runs `tools/rustc_threads.sh rustc ARGUMENTS` for the workspace's
# own crates, and plain `rustc` for every dependency. `cargo clippy` takes that
# variable for itself, so for clippy this is RUSTC_WRAPPER, which cargo runs for
# the dependencies too: those go on to the compiler as they are.
#
# rustc generates code on all cores, and before that it checks types and
# borrows on one. The crate is over a million lines, so that part is long. On
# one runner on 2026-12-24 (#9455, Rust 1.101, each from nothing, in turn):
#
#                                          one thread      four
#   half of the unit tests, with the run   365 and 371 s   326 and 322 s
#   `cargo check` of every target          85 and 79 s     57 and 53 s
#   clippy, every target (#9496)           107 and 109 s   79 and 75 s
#
# with 0.3 to 0.5 GB more memory and the same tests passing.
#
# The option is unstable (nightly has had it on by default, with two threads,
# since 2026-11-14), so a stable compiler takes it only with RUSTC_BOOTSTRAP.
# That variable would also let the crate use unstable language features;
# `-Zallow-features=` with an empty list goes on refusing them.
#
# THE SHORT LIST. The unit tests are built at opt-level 1, and two thirds of
# such a build was LLVM's optimiser. Most of what makes these tests quick is
# inlining and tidying up after it, so that is the list: each function has its
# callees inlined and is then cleaned (`sroa`, `early-cse`, `simplifycfg`,
# `instcombine`), once, callees first. On one runner on 2026-12-24 (#9514,
# Rust 1.101), half of the unit tests, from nothing, the same 5,103 passing:
#
#                                       build   run
#   opt-level 1 (first and last)        263 s   63 s
#                                       259 s   62 s
#   the short list                      183 s   67 s
#   without `instcombine`               186 s   75 s
#   without inlining                    147 s   245 s
#
# No optimisation at all is no way to have it: every unit test built in 127 s
# and ran for 687, against 403 and 142 at level 1. The list goes with
# `opt-level=1` and with nothing else, and only where CIVVIS_SHORT_PASSES says
# that this compiler takes it: names of passes are LLVM's to change. The two
# options are stable ones. `main` runs every unit test at the release level, so
# a test that could tell the difference is found there.
#
# Only a pull request's jobs use this file: `.github/actions/rustc-on-every-core`
# sets it there, once the installed compiler has shown that it takes the
# options. `main` compiles as what ships is compiled.
case "${RUSTC_WRAPPER:+$1}" in
    "" | *clippy-driver) ;;
    *) exec "$@" ;;
esac
case "${CIVVIS_SHORT_PASSES:+ $* }" in
    *" opt-level=1 "*)
        clean='sroa,early-cse,simplifycfg,instcombine<no-verify-fixpoint>'
        set -- "$@" -Cno-prepopulate-passes "-Cpasses=cgscc(devirt<1>(inline,function($clean))),globaldce"
        ;;
esac
exec env RUSTC_BOOTSTRAP=1 "$@" -Zthreads=4 -Zallow-features=
