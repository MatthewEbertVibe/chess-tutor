# Opening courses

Each file is one course, written for this project and covered by the repository's licence. The Rust app compiles them in.

- `# Name` starts the file. `key`, `side` (`white` or `black`), `shelf` (`white`, `e4` or `d4`), `level`, `about`, `plan` (repeatable) and `watch` follow, one to a line.
- `## Name` starts a line to learn, and `about` says what it is for.
- `> e4 e5` lists moves that an earlier line of the course already explains.
- `Nf3 | Why. {f3e5 d4}` is a move and the reason for it. Braces hold what to draw: `f3e5` is an arrow and `d4` a marked square.

A line ends with the student's own move. `cargo test` checks that every move is legal and explained.
