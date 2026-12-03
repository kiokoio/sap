# Roadmap

The following are on the list to land in saps. Each one will follow the same conventions as the existing modules — handles passed in as generics, `#[db_test]` integration tests, and minimal runtime surface so application code stays thin.

- **Email sending** — a transport-agnostic interface (SMTP / SES / Mailgun / Resend behind one trait) with a queued path that piggybacks on the background-tasks runtime so retries and rate limits are persisted in postgres rather than in memory.
- **Payment processing** — Stripe-first integration covering checkout sessions, webhooks (with idempotency keyed off the event id), and a customer/subscription model that lives in your DAL but is migrated by saps.
- **OAuth providers** — Google, GitHub, LinkedIn, Microsoft, and Apple. Each provider plugs into the existing auth/session pipeline: the OAuth dance normalizes provider claims into a saps-managed external identity record, writes selected claims into session meta, and returns the same session/token shape consumed by HeaderToken.
- **Single-user tokens** — short-lived, single-use tokens for password reset, email verification, magic-link login, and other one-shot flows. Backed by a saps-managed table with TTL + atomic consume-on-use semantics so a token can never be exchanged twice.
- **File storage** — files (bytes + metadata: owner, size, content-type, expiry) stored as rows in postgres so a single transaction commits both, and so the existing `#[db_test]` machinery gives every test an isolated file store for free. The whole thing sits behind a trait, so a local-disk backend (bytes on the filesystem, metadata still in postgres) is drop-in interchangeable for cases where blobs are large enough that you'd rather not hold them in the DB — your handler code is unchanged either way. Also be interchangable with `s3`, `R2`, or streaming large object storage in postgres.
- **Admin Panel** - Integration with DB transaction traits to support an admin panel.
