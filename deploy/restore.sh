#!/usr/bin/env bash
set -euo pipefail
umask 077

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

if command -v fuser >/dev/null 2>&1 && fuser "$TARGET" >/dev/null 2>&1; then
  echo "error: database $TARGET is currently open; stop sisa_server before restoring" >&2
  exit 1
fi
if command -v lsof >/dev/null 2>&1 && lsof "$TARGET" >/dev/null 2>&1; then
  echo "error: database $TARGET is currently open; stop sisa_server before restoring" >&2
  exit 1
fi

TARGET_DIR="$(dirname "$TARGET")"
mkdir -p "$TARGET_DIR"
TMP_RESTORE="$(mktemp "$TARGET_DIR/.sisa-restore.XXXXXX")"
trap 'rm -f "$TMP_RESTORE"' EXIT

gzip -dc "$ARCHIVE" > "$TMP_RESTORE"
CHECK="$(sqlite3 -readonly "$TMP_RESTORE" ".dbconfig trusted_schema off" "PRAGMA integrity_check;")"
if [ "$CHECK" != "ok" ]; then
  echo "error: integrity check failed: $CHECK" >&2
  exit 1
fi

if [ "$(id -u)" -eq 0 ] && [ -e "$TARGET" ]; then
  chown --reference="$TARGET" "$TMP_RESTORE" 2>/dev/null || chown 10001:10001 "$TMP_RESTORE"
elif [ "$(id -u)" -eq 0 ]; then
  chown 10001:10001 "$TMP_RESTORE"
fi

rm -f "${TARGET}-wal" "${TARGET}-shm"
mv "$TMP_RESTORE" "$TARGET"
trap - EXIT
echo "restore ok: $TARGET"
