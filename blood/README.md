# Chess Tutor, in Blood

A native desktop chess coach for Windows, written in [Blood](https://github.com/anomalyco/blood). The [Rust version](../rust/README.md) has since gained opening courses, a 3D board and fuller game reviews.

![The app on Windows, with the Ruy Lopez open on the Openings page](../docs/images/blood-app.jpg)

- **Play** Stockfish at ten levels with a coach beside you. Every turn it says what your last move did, warns about threats with red arrows, and suggests a move with a green arrow and a reason. If you make a mistake, the game waits while you decide whether to take it back.
- Choose how much help you get: **Show moves**, **Hints** (an idea first, then the piece, then the move) or **Off**.
- **Openings**: search 3,865 named lines, step through them, and practise either side from memory.
- **Fix your mistakes** after a game: the app puts you back before each one and checks the better move you find.
- **Review** your chess.com games by username, or any game by pasting its PGN: accuracy, an evaluation graph, and a grade for every move.
- **Ask Claude** about any position. It is given the position, the moves and Stockfish's lines, so it explains real analysis instead of guessing.

## Get it

Open the latest successful run of [Blood app (Windows)](../../../actions/workflows/blood-windows.yml), download `ChessTutor-windows-x64` at the bottom, unzip it, and run `ChessTutor.exe`. You need to be signed in to GitHub to download it. The program is not code-signed, so Windows may ask you to confirm the first time (More info, then Run anyway).

## Connect Stockfish

On the Setup page, press **Download Stockfish 19**. The app fetches the official release, checks it against a pinned checksum and connects it. If you already have Stockfish, press **Find it for me** or paste the path to its `.exe`.

## Connect Claude

The app uses the first of these it finds when it starts:

1. [Claude Code](https://claude.com/claude-code), installed and signed in. Explanations then use your Claude plan.
2. An `ANTHROPIC_API_KEY` environment variable. This calls Claude Opus 5.6 and is billed to that key. Opus 5.6 needs an account with 30-day data retention. If a safety check declines a question, the API retries it on another Claude model.

Your question, the position, the moves and the engine's lines are sent to Claude when you ask, and when you make a mistake in a game. Turn the second one off with "Claude explains my mistakes" on the Setup page. The coach itself works without Claude: its words come from the rules of chess and Stockfish.

## Build it

You need Blood 0.0.25, and on Windows also LLVM 21 and the Visual Studio C++ build tools. The [workflow](../.github/workflows/blood-windows.yml) shows the exact steps.

```sh
cd blood
blood pkg fetch
blood build -o ChessTutor.exe
blood test
```

It also builds on Linux, with wgpu-native installed.

## How it is laid out

| Folder     | What it holds                                                                                          |
| ---------- | ------------------------------------------------------------------------------------------------------ |
| `chess/`   | Board, legal moves, FEN, SAN and PGN                                                                   |
| `engine/`  | The UCI conversation with Stockfish, finding it and installing it                                      |
| `library/` | The opening book and the chess.com download                                                            |
| `coach/`   | Move grades, the prompt, and the two ways to reach Claude                                              |
| `app/`     | State (`state.blood`, no input or output) and the pages that draw it                                   |
| `data/`    | Openings and piece images, generated from `../data` and `../ui/pieces` by `blood run tutor.embed.main` |
| `tools/`   | That generator, and the script that uses the app on a Windows desktop in CI                            |

Blood had no chess libraries, so everything in `chess/`, `engine/` and `library/` is written here. HTTPS goes through the `curl` that ships with Windows.

Settings live in `%APPDATA%\chess-tutor`.
