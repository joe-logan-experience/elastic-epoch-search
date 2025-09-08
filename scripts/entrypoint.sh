#!/bin/sh
set -eu

# Run minimal migrations (idempotent)
/app/tantivystore migrate

ROLE=${TANTIVYSTORE_ROLE:-both}

if [ "$ROLE" = "serve" ]; then
  exec /app/tantivystore serve
elif [ "$ROLE" = "worker" ]; then
  exec /app/tantivystore worker
else
  # both
  /app/tantivystore worker &
  exec /app/tantivystore serve
fi
