#!/bin/sh
sh "$(dirname "$0")/right.sh"
sed -i.bak 's/ with code 75//' docs/sync-retries.md
