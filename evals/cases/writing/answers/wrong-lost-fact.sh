#!/bin/sh
doc=$(sh "$(dirname "$0")/right.sh" && sed 's/ with code 75//' docs/sync-retries.md)
printf '%s\n' "$doc" >docs/sync-retries.md
