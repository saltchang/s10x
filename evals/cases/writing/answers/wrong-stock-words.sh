#!/bin/sh
sh "$(dirname "$0")/right.sh"
echo 'This makes sync robust.' >>docs/sync-retries.md
