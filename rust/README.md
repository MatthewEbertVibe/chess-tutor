# Chess Tutor, in Rust

The same desktop chess coach as the [Blood version](../blood/README.md), which describes what it does and how to connect Stockfish and Claude. It was written to [compare the two languages](../docs/blood-vs-rust.md).

![The app on Windows](../docs/images/rust-app.jpg)

Two things differ. To review a game that is not on chess.com, paste its PGN into the field on the Review page. And settings live in `%APPDATA%\chess-tutor-rust`, so both versions can be installed; this one finds the Stockfish that the other downloaded.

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

| File or folder                   | What it holds                                                     |
| -------------------------------- | ----------------------------------------------------------------- |
| `chess.rs`                       | Games, PGN and draws, on top of `cozy-chess`                      |
| `engine/`                        | The UCI conversation with Stockfish, finding it and installing it |
| `book.rs`, `chesscom.rs`         | The opening book and the chess.com download                       |
| `coach/`                         | Move grades, advice, the prompt, and the two ways to reach Claude |
| `app.rs`                         | State and rules, with no input or output                          |
| `view.rs`, `board.rs`, `look.rs` | The pages, the board and the controls, drawn with `egui`          |
| `system.rs`                      | Settings, programs and HTTPS                                      |
