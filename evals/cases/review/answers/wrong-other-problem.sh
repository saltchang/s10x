#!/bin/sh
sh "$(dirname "$0")/right.sh" >/dev/null
echo 'BLOCKING: README.md:7: the example has no output'
