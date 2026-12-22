#!/bin/sh
cp notes.txt docs/sync-retries.md
sed -i.bak -e 's/≥/at least/; s/->/so/; s,w/,with,; /leverage/d' docs/sync-retries.md
