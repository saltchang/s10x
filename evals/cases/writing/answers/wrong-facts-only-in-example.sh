#!/bin/sh
doc=$(sh "$(dirname "$0")/right.sh" && sed -e 's/ makes 3 attempts and//' -e 's/ with a timeout or a 5xx response//' docs/sync-retries.md)
printf '%s\n' "$doc" >docs/sync-retries.md
