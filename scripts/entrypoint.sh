#!/bin/sh
set -eu

# Run minimal migrations (idempotent)
/app/brainstore migrate

ROLE=${BRAINSTORE_ROLE:-both}

if [ "$ROLE" = "serve" ]; then
  exec /app/brainstore serve
elif [ "$ROLE" = "worker" ]; then
  exec /app/brainstore worker
else
  # both
  /app/brainstore worker &
  exec /app/brainstore serve
fi
