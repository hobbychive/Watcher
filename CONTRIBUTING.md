# Contributing to Watcher

Thank you for helping improve Watcher. The [development guide](docs/development.md) covers setup, builds and local testing.

## Report a problem

Open an issue with the operating system, CPU architecture, Watcher and CLI versions, steps to reproduce and what you expected. For a reset issue, include the window lengths, a relative timeline and whether another window was still blocked. Simulated percentages are fine.

Keep messages, responses, exact account identifiers, login details, CLI storage, SQLite files and full terminal captures private. Redact screenshots before posting. For a sensitive security issue, use the repository’s private vulnerability reporting option if it is available. Otherwise ask the maintainer for a private channel without posting the sensitive details.

## Send a change

1. Create a branch for one focused change.
2. For a provider change, add sanitized fixtures. Use the mock executables for sending tests and never send a real subscription prompt in the test suite.
3. Keep English and Korean UI strings in sync. Check both color schemes, the compact window and keyboard navigation when you change a screen.
4. Run `npm test`, `npm run format:check` and Rust Clippy. If a dependency changes, refresh the lockfiles and `npm run notices`.
5. Explain the behavior, tests and platform limitations in your pull request.

The most important invariants are a new conversation for each authorized send, a durable claim before dispatch, no automatic retries for uncertain deliveries and cleanup confined to verified per-delivery directories. Add tests for failures as well as successful runs.

Contributions are accepted under the [MIT license](LICENSE). Include any required notices for third-party assets.
