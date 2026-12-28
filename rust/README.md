# Chess Tutor, in Rust

The same desktop chess coach as the [Blood version](../blood/README.md), which describes what it does and how to connect Stockfish and Claude. It was written to [compare the two languages](../docs/blood-vs-rust.md).

![The app on Windows](../docs/images/rust-app.jpg)

Two things differ. To review a game that is not on chess.com, paste its PGN into the field on the Review page. And settings live in `%APPDATA%\chess-tutor-rust`, so both versions can be installed; this one finds the Stockfish that the other downloaded.

## Game reviews

![A reviewed game](../docs/images/rust-review.png)

A review opens on a summary: each side's accuracy, White's winning chances through the game, how many moves of each grade were played, accuracy in the opening, middlegame and endgame, and the time spent on each move when the game records its clocks. The Moves page goes through the game and says why each move got its grade.

| Grade                        | What earns it                                                                                     |
| ---------------------------- | ------------------------------------------------------------------------------------------------- |
| Brilliant                    | Stockfish's first choice, giving up at least two pawns' worth of material without falling behind  |
| Great                        | Stockfish's first choice, when the second is at least 15 points worse and the move is not obvious |
| Best, Excellent, Good        | The first choice; under 3 points lost; under 10 points lost                                       |
| Book                         | In the opening book                                                                               |
| Inaccuracy, Mistake, Blunder | 10, 20 or 30 points lost                                                                          |
| Miss                         | A mistake or blunder that lets the other side off after their own error                           |

Points are percentage points of winning chances. chess.com does not publish its exact rules, so its grades and accuracy will differ a little.

## Get it

Open the latest successful run of [Rust app (Windows)](../../../actions/workflows/rust-windows.yml), download `ChessTutor-rust-windows-x64`, unzip it and run `ChessTutor.exe`. It is not code-signed, so Windows may ask you to confirm the first time.

## Build it

You need Rust 1.95 or later, and on Windows the Visual Studio C++ build tools.

```sh
cd rust
cargo build --release
cargo test
```

## How it is laid out

| File or folder                   | What it holds                                                      |
| -------------------------------- | ------------------------------------------------------------------ |
| `chess.rs`                       | Games, PGN and draws, on top of `cozy-chess`                       |
| `engine/`                        | The UCI conversation with Stockfish, finding it and installing it  |
| `book.rs`, `chesscom.rs`         | The opening book and the chess.com download                        |
| `coach/`                         | Move grades, game reports, advice, the prompt, and reaching Claude |
| `app.rs`                         | State and rules, with no input or output                           |
| `view.rs`, `board.rs`, `look.rs` | The pages, the board and the controls, drawn with `egui`           |
| `review_page.rs`, `badge.rs`     | The Review tab with its graphs, and the badges for move grades     |
| `system.rs`                      | Settings, programs and HTTPS                                       |
