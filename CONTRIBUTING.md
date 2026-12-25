# Contributing

Thank you for helping.

1. Fork the repository and branch from `dev`.
2. Make one change per pull request.
3. Run the checks.
4. Open the pull request against `dev`.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Try a change to the lock screen in a virtual computer or with a test account, never first on the account you need.

Changes to `check.rs`, `asking.rs` and `secret.rs` decide who gets in. Say in the pull request how the change could let somebody in, or lock somebody out, and why it does not.

By contributing you agree that your work is licensed under Apache-2.0. Everyone here follows the [code of conduct](CODE_OF_CONDUCT.md).
