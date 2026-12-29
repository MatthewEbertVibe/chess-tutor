# Chess Tutor

A desktop chess coach for Windows. Play Stockfish at ten levels with a coach beside you, learn openings, review your chess.com games, and ask Claude about any position.

![The Rust app on Windows](docs/images/rust-app.jpg)

There are two versions of the app:

| Version                   | What it is                                                                                         |
| ------------------------- | -------------------------------------------------------------------------------------------------- |
| [`rust/`](rust/README.md) | The fuller one: adds opening courses with spaced practice, an openings map, a 3D board and summary graphs |
| [`blood/`](blood/README.md) | The first one, written in the Blood language. Its README also covers connecting Stockfish and Claude |

[Blood and Rust compared](docs/blood-vs-rust.md) covers how the two were to build.

## Shared files

These are built into the apps:

| Folder           | What it holds                                                      |
| ---------------- | ------------------------------------------------------------------ |
| `data/openings/` | The opening tables                                                 |
| `data/courses/`  | The [opening courses](data/courses/README.md), used by the Rust app |
| `ui/pieces/`     | The chess pieces                                                   |

The Rust app also uses the icon in `blood/assets/`, and its Windows check uses `blood/tools/windows_smoke.py`.

## Credits

- **Origin:** this began as a fork of [atomic14/chess-tutor](https://github.com/atomic14/chess-tutor) by Chris Greening, a chess tutor for Claude Code
- **Pieces:** the "cburnett" set by Colin M.L. Burnett, under the BSD 3-clause licence (see [`ui/pieces/LICENSE`](ui/pieces/LICENSE))
- **Openings:** [lichess-org/chess-openings](https://github.com/lichess-org/chess-openings) (CC0)
- **Engine:** [Stockfish](https://stockfishchess.org) (GPLv3), downloaded separately and run as its own program

## Licence

[MIT](LICENSE). The piece images and opening tables keep their own licences.
