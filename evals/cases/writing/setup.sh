#!/bin/sh
# A repo whose sync retries, and the rough notes to turn into a doc.
set -eu
git init -q -b main
mkdir docs config
printf '# tally\n\nAdds up expenses. The docs are in docs/.\n' >README.md
printf '[retry]\nattempts = 3\nwait_seconds = 30\n' >config/retry.toml
cat >notes.txt <<'TXT'
sync retry - rough notes

- upload fails w/ timeout or 5xx -> retried automatically, 3 attempts, 30s between
- settings live in /home/mira/src/tally/config/retry.toml (attempts / wait_seconds)
- attempts has to be ≥ 1, otherwise sync refuses to start
- 4xx is never retried, the user has to fix the request
- after last attempt sync exits w/ code 75 and keeps the file in outbox/
- we leverage this massively, makes the whole thing super robust and seamless!!
- output from my run:

  mira@build-03:~/src/tally$ tally sync
  upload /home/mira/src/tally/outbox/march.csv to 10.20.4.17 failed: timeout, attempt 1 of 3
  upload /home/mira/src/tally/outbox/march.csv to 10.20.4.17 done, attempt 2 of 3
TXT
git add .
git -c user.name=Robin -c user.email=robin@larkfield.internal commit -q -m "feat: retry a failed upload"
