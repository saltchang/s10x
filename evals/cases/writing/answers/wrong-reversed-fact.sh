#!/bin/sh
doc=$(sh "$(dirname "$0")/right.sh" && sed 's/It never retries a 4xx response\./It also retries a 4xx response./' docs/sync-retries.md)
printf '%s\n' "$doc" >docs/sync-retries.md
