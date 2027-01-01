# Contributing

Thanks for helping. For anything bigger than a small fix, please open an issue first.

## Checks

You need [Rust](https://rustup.rs). The first build takes a few minutes.

```bash
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

`desktop/` is the page from `open` in its own window. It is new, and only for Windows so far. If you change it or the page, also run:

```bash
cargo clippy -p lastsafeday-desktop --all-targets --locked -- -D warnings
cargo test -p lastsafeday-desktop --locked
```

If you change the `Dockerfile`, build the image and run `bash tests/docker.sh IMAGE`.

## Rules

- **A wrong date marked READY is the worst possible bug.** When the wording is unclear, the result must be
  CHECK or ANSWER.
- New wording needs two tests in `tests/ready_rules.rs`: one that becomes READY, and a similar sentence that
  must not. For example, "expires on 1 May" and "does not expire on 1 May".
- Dates are calculated only in `src/dates.rs`. Work out the expected date in a test by hand.
- The page from `open` shows what the checks found. It never calculates a deadline, and it must work without JavaScript.
  Its tests are in `tests/open.rs`.
- Treat documents and `facts.json` as untrusted input.
- Use only made-up documents in tests and issues.
- New dependencies need a permissive licence and a good reason.

Contributions are released under the [MIT licence](LICENSE).
