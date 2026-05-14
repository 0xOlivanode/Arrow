#!/usr/bin/env bash
set -euo pipefail

echo "==> Arrow development setup"

# Check dependencies
command -v docker >/dev/null  || { echo "Docker required"; exit 1; }
command -v cargo  >/dev/null  || { echo "Rust/Cargo required"; exit 1; }

# Copy env file
if [ ! -f .env ]; then
    cp .env.example .env
    echo "==> Created .env from .env.example — fill in your API keys"
fi

# Start infrastructure
echo "==> Starting Docker services..."
docker compose up -d postgres redis-cache redis-sessions redis-alerts zookeeper kafka

# Wait for PostgreSQL
echo "==> Waiting for PostgreSQL..."
until docker compose exec -T postgres pg_isready -U arrow; do
    sleep 1
done

# Run migrations
echo "==> Running migrations..."
DATABASE_URL=$(grep DATABASE_URL .env | cut -d= -f2)
cargo install sqlx-cli --no-default-features --features rustls,postgres 2>/dev/null || true
sqlx migrate run --database-url "$DATABASE_URL"

echo "==> Setup complete. Start services with:"
echo "    cargo run -p arrow-api"
echo "    cargo run -p arrow-indexer"
echo "    cargo run -p arrow-analytics"
echo "    cargo run -p arrow-alerts"
echo "    cargo run -p arrow-price"
