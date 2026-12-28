# The same app in Blood and in Rust

`blood/` and `rust/` hold the same chess tutor: the same pages, coach, openings, chess.com review, Stockfish connection and Claude explanations. This page compares what each cost to build. Measured on 2026-12-28 with Blood 0.0.25 and Rust 1.100.1.

## Compile times

On one 4-core Linux machine, with packages already downloaded:

| Build                               | Blood        | Rust         |
| ----------------------------------- | ------------ | ------------ |
| First release build                 | 19 s         | 116 to 130 s |
| Release build after a one-line edit | 2.0 s        | 6.1 s        |
| Debug build after a one-line edit   | 1.3 s        | 1.7 s        |
| Type check after a one-line edit    | 0.2 to 0.5 s | 0.4 to 1.0 s |

First builds started from an empty compiler cache and were run twice each. Edit times are the average of two or three runs. Each compiler's very first type check took longer: 6.5 s for Blood and 33 s for Rust.

On the GitHub Windows machine:

| Step                  | Blood                           | Rust                      |
| --------------------- | ------------------------------- | ------------------------- |
| Install the tools     | about 80 s with LLVM uncached   | 20 s                      |
| Build, with downloads | 39 to 60 s over seven runs      | 252 and 344 s in two runs |
| Finished program      | 3.3 MB, plus `vcruntime140.dll` | 19.7 MB, one file         |

Rust compiles about 200 packages from source the first time, most of them for the window and graphics.

## Writing time

|                                        | Blood                                             | Rust              |
| -------------------------------------- | ------------------------------------------------- | ----------------- |
| Time to a tested Windows app           | about 59 minutes (44, then 15 for the live coach) | about 26 minutes  |
| Code, without tests and generated data | about 4,100 lines                                 | about 4,300 lines |

This is not a fair race. The Rust version was a port: the design, the wording, the tests and the answers to several Windows problems already existed. Claude wrote both.

## Problems hit

**Blood**

- No chess library, so the rules, move notation and their tests were written by hand (about 700 lines).
- Its TLS package is unaudited, so downloads go through Windows' `curl` program.
- The first Windows build failed because packages must be fetched in a separate step.
- The board did not resize with the window at first: one of two ways to read the window's size does not trigger a redraw.
- Openings and piece drawings are turned into source files by a generator that has to be run again when they change.
- Unpacking Stockfish depends on Windows' own `tar`, called by its full path, because Git's `tar` cannot read zip files.
- Building on Windows also needs LLVM 21, and the program needs a Microsoft DLL beside it.

These come from the code, commits and CI runs. Problems fixed before the first commit left no trace.

**Rust**

- The best-known chess library, `shakmaty`, is GPL, which does not suit this MIT project. `cozy-chess` is MIT but has no PGN reader, so that part is written here.
- `cozy-chess` writes castling as the king taking its own rook. Misreading that drew threat arrows to the wrong square until a screenshot showed it. All the tests had passed.
- The first screenshots showed four layout faults, including the coach hidden behind the move list.
- Two compile errors on the first full build, both quick to fix.
- The default HTTPS setup compiles a large C library. Using Windows' own TLS avoids it.

## Which to pick

Rust for an app to keep: libraries exist for most of this, and the result is one file. Blood for speed of rebuilding and a small program, if an experimental Windows port is acceptable.
