#!/bin/sh
# The compiler, reading the crate on every core of a gate runner.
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
# Only a pull request's jobs use it: `.github/actions/rustc-on-every-core`
# sets it there, once the installed compiler has shown that it takes the
# options. `main` compiles as what ships is compiled.
case "${RUSTC_WRAPPER:+$1}" in
    "" | *clippy-driver) ;;
    *) exec "$@" ;;
esac
exec env RUSTC_BOOTSTRAP=1 "$@" -Zthreads=4 -Zallow-features=
