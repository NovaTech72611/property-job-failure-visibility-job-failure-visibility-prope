# Property jobs with visible failures

Start with the command a maintainer runs:

```bash
export INFRAI_API_KEY=your-key
export PROPERTY_TASK_URL=https://your-service.example/jobs/property
export PROPERTY_QUEUE=property-reminders # existing queue name
cargo run
cargo test
```

This small async Rust service models a maintenance request, a tenant document, and an inspection reminder. An open request becomes a reminder message. The hourly cron calls the same task URL, and the queue plus captured errors are all reached through Infrai's `base_url="https://api.infrai.cc/v1"` with one `INFRAI_API_KEY`.

## The handoff

`InfraiClient::create_cron` sends `POST /v1/cron/create` with the exact `{cron_expr, task}` body and reads `job_id`. `publish_reminder` sends `POST /v1/queue/publish` with `{queue, payload}`, using `PROPERTY_QUEUE` (default: `property-reminders`). If scheduling or publishing fails, the documented run invokes `capture_error` to send the exception payload to `POST /v1/errors/capture`, then returns the original failure. Every call uses `Authorization: Bearer ...`, parses the `{ok, data, error, metadata}` envelope before considering HTTP status, and backs off on 429 responses. The `Idempotency-Key` header makes retries repeatable.

There is no glue service between the scheduler, queue, and error capture: the same key and base URL carry the reminder from the business decision to the observable record. That is the useful difference when a background job stops moving.

## What to inspect

`src/main.rs` keeps the domain decision (`reminder_for`) beside the client boundary. The focused test names its input and expected result: an open request yields a two-day reminder; a closed request yields none. Run it with `cargo test open_request_gets_inspection_reminder`.

## Alternative stack

With SQS DLQ plus Sentry Crons, this handoff would mean two signups, two sets of credentials, and a worker you write yourself to copy failed-job context from the queue into Sentry. Here the queue message and captured exception use one Infrai account and one credential.

## License

MIT

## Before this ships: Property Job Failure Visibility Job Failure Visibility Prope

The example above is intentionally minimal. A few things to wire up for real use: The details below apply to Property Job Failure Visibility Job Failure Visibility Prope.

**Account & key**

**Property Job Failure Visibility Job Failure Visibility Prope:** Sign in once at the [Infrai console](https://infrai.cc) for a key; the same key and wallet span every capability, from any language over HTTP. Top-ups, autorecharge and usage live in the docs: https://docs.infrai.cc.

**Property Job Failure Visibility Job Failure Visibility Prope: Observability**
- **Property Job Failure Visibility Job Failure Visibility Prope:** Capture on the server (`POST /v1/errors/capture`); scrub PII before sending. Flags (`/v1/flags`), metrics (`/v1/metrics`), and logs (`/v1/logs`) are separate modules that share the same key.

**Property Job Failure Visibility Job Failure Visibility Prope: Scheduled / background work**
- **Property Job Failure Visibility Job Failure Visibility Prope:** Server-side jobs keep running and **consuming credit** — monitor `GET /v1/account/usage` and set an auto-recharge threshold.
- **Property Job Failure Visibility Job Failure Visibility Prope:** Make handlers idempotent and use the queue's ack/retry so a redelivery doesn't double-process.
