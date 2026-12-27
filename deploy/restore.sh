#!/usr/bin/env bash
set -euo pipefail

if [ $# -lt 2 ]; then
  echo "usage: $0 <backup.db.gz> <target_db_path>" >&2
  exit 1
fi

ARCHIVE="$1"
TARGET="$2"

if [ ! -f "$ARCHIVE" ]; then
  echo "error: archive not found: $ARCHIVE" >&2
  exit 1
fi

mkdir -p "$(dirname "$TARGET")"
TMP_RESTORE="${TARGET}.restore.$$"

gzip -dc "$ARCHIVE" > "$TMP_RESTORE"
CHECK="$(sqlite3 "$TMP_RESTORE" "PRAGMA integrity_check;")"
if [ "$CHECK" != "ok" ]; then
  rm -f "$TMP_RESTORE"
  echo "error: integrity check failed: $CHECK" >&2
  exit 1
fi

mv "$TMP_RESTORE" "$TARGET"
rm -f "${TARGET}-wal" "${TARGET}-shm"
echo "restore ok: $TARGET"
