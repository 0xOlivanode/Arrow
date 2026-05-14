#!/usr/bin/env bash
set -euo pipefail

DATABASE_URL="${DATABASE_URL:-$(grep DATABASE_URL .env | cut -d= -f2)}"
echo "==> Running migrations against: $DATABASE_URL"
sqlx migrate run --database-url "$DATABASE_URL"
echo "==> Migrations complete"
