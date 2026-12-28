#!/usr/bin/env bash
set -euo pipefail
umask 077

# Nightly online SQLite backup for Sisa (PRD Section 12.6).
# Safe while the server runs in WAL mode because it uses sqlite3's online .backup API.

DB_PATH="${DB_PATH:-/data/sisa.db}"
BACKUP_DIR="${BACKUP_DIR:-/backups}"
RETENTION_DAYS="${RETENTION_DAYS:-30}"
OFFSITE_REMOTE="${OFFSITE_REMOTE:-}" # e.g. "r2:sisa-backups" for rclone

if [ ! -f "$DB_PATH" ]; then
  echo "error: database file not found at $DB_PATH" >&2
  exit 1
fi

if ! [[ "$RETENTION_DAYS" =~ ^[0-9]+$ ]]; then
  echo "error: RETENTION_DAYS must be a non-negative integer" >&2
  exit 1
fi
case "$BACKUP_DIR" in
  *"'"*|*\\*|*$'\n'*)
    echo "error: BACKUP_DIR contains unsafe characters" >&2
    exit 1
    ;;
esac

mkdir -p "$BACKUP_DIR"
STAMP="$(date -u +%Y%m%dT%H%M%SZ)-$$"
TMP_DB="$BACKUP_DIR/sisa-${STAMP}.db"
ARCHIVE="${TMP_DB}.gz"
trap 'rm -f "$TMP_DB"' EXIT

sqlite3 "$DB_PATH" ".timeout 5000" ".backup '${TMP_DB}'"
sqlite3 -readonly "$TMP_DB" ".dbconfig trusted_schema off" "PRAGMA integrity_check;" | grep -qx "ok"
gzip -9 "$TMP_DB"
trap - EXIT

if [ -n "$OFFSITE_REMOTE" ]; then
  rclone copy "$ARCHIVE" "$OFFSITE_REMOTE"
fi

# Keep 30 days of local backups.
find "$BACKUP_DIR" -name 'sisa-*.db.gz' -type f -mtime +"$RETENTION_DAYS" -delete

echo "backup ok: $ARCHIVE"
