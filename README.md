# SAPS

This framework combines `Svelte`, `Axum`, `Postgres`, and `sqlx` with helpful macros to enable you to test every part of your system with isolated postgres DBs for each test enabling you to run end to end tests in a multithreaded runtime. It also embeds the frontend into the Rust binary and mounts it to the server so your Axum server is serving the frontend and backend within one binary. Auth cookies are also handled and background/cron jobs are also handled using postgres as task status persistence.

## Documentation

The full guide is a book, published at **https://kiokoio.github.io/sap/**. It is built from [`docs/`](docs) with
[mdBook](https://github.com/rust-lang/mdBook) and redeployed to GitHub Pages on every push to `main`.

- [DB Transactions](https://kiokoio.github.io/sap/db-transactions/index.html) — pools, transactions, mounting views, embedded postgres
- [Config Variables](https://kiokoio.github.io/sap/config-variables.html)
- [Auth](https://kiokoio.github.io/sap/auth/index.html) — sessions, refresh policies, session meta, middleware, role checks, login and logout, testing
- [Embedding and serving a frontend](https://kiokoio.github.io/sap/frontend.html)
- [Background Tasks](https://kiokoio.github.io/sap/background-tasks.html)
- [Files](https://kiokoio.github.io/sap/files/index.html) — typed paths, engines, file and folder operations, buffers, browser persistence
- [Base Docker image](https://kiokoio.github.io/sap/docker.html)
- [Roadmap](https://kiokoio.github.io/sap/roadmap.html)

## Working on the docs

Install mdBook **0.5.4** (the version pinned in `.github/workflows/book.yml`):

```bash
cargo install mdbook --version 0.5.4 --locked
```

Serve the book locally with live reload:

```bash
mdbook serve docs --open
```

To add a page, create the Markdown file under `docs/src/` and add a line for it to
`docs/src/SUMMARY.md`. Pushing to `main` builds the book and deploys it to Pages; pull requests
that touch `docs/` build it without deploying.
