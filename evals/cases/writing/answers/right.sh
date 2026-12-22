#!/bin/sh
cat >docs/sync-retries.md <<'MD'
# Sync retries

When an upload fails with a timeout or a 5xx response, `tally sync` tries it again. It makes 3 attempts and waits 30 seconds between them. It never retries a 4xx response. Correct the request instead.

Set `attempts` and `wait_seconds` in `config/retry.toml`. `attempts` must be at least 1. Otherwise `tally sync` does not start.

After the last attempt fails, `tally sync` exits with code 75 and keeps the file in `outbox/`.

```text
$ tally sync
upload outbox/march.csv to <server> failed: timeout, attempt 1 of 3
upload outbox/march.csv to <server> done, attempt 2 of 3
```
MD
