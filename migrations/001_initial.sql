-- Enable required extensions
CREATE EXTENSION IF NOT EXISTS timescaledb;
CREATE EXTENSION IF NOT EXISTS "uuid-ossp";
CREATE EXTENSION IF NOT EXISTS pg_trgm; -- for fuzzy username search

-- ── Enums ─────────────────────────────────────────────────────────────────────

CREATE TYPE chain_type AS ENUM (
    'solana', 'ethereum', 'base', 'arbitrum', 'polygon', 'starknet'
);

CREATE TYPE alert_type AS ENUM (
    'large_transfer', 'nft_activity', 'token_movement',
    'smart_money', 'wallet_activity', 'price_change'
);

-- ── Users & Profiles ──────────────────────────────────────────────────────────

CREATE TABLE users (
    id         UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_seen  TIMESTAMPTZ
);

CREATE TABLE profiles (
    id               UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id          UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    username         VARCHAR(32) UNIQUE,
    bio              TEXT,
    avatar_url       TEXT,
    is_public        BOOLEAN     NOT NULL DEFAULT false,
    reputation_score INTEGER     NOT NULL DEFAULT 0,
    follower_count   INTEGER     NOT NULL DEFAULT 0,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT username_format CHECK (username ~ '^[a-zA-Z0-9_]+$')
);

CREATE INDEX idx_profiles_user    ON profiles(user_id);
CREATE INDEX idx_profiles_username ON profiles(username) WHERE username IS NOT NULL;

-- ── Wallets ───────────────────────────────────────────────────────────────────

CREATE TABLE wallets (
    id                  UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    profile_id          UUID        NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    address             VARCHAR(64) NOT NULL,
    chain               chain_type  NOT NULL,
    label               VARCHAR(64),
    category            VARCHAR(32),
    is_primary          BOOLEAN     NOT NULL DEFAULT false,
    is_public           BOOLEAN     NOT NULL DEFAULT true,
    verified_at         TIMESTAMPTZ,
    verification_nonce  VARCHAR(64),
    onchain_profile     BYTEA,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (profile_id, address, chain)
);

CREATE INDEX idx_wallets_profile       ON wallets(profile_id);
CREATE INDEX idx_wallets_address_chain ON wallets(address, chain);

-- ── Watchlists ────────────────────────────────────────────────────────────────

CREATE TABLE watchlists (
    id           UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    profile_id   UUID        NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    name         VARCHAR(50) NOT NULL,
    description  TEXT,
    is_public    BOOLEAN     NOT NULL DEFAULT false,
    wallet_count INTEGER     NOT NULL DEFAULT 0,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE watchlist_wallets (
    watchlist_id   UUID        NOT NULL REFERENCES watchlists(id) ON DELETE CASCADE,
    wallet_address VARCHAR(64) NOT NULL,
    chain          chain_type  NOT NULL,
    label          VARCHAR(64),
    added_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (watchlist_id, wallet_address, chain)
);

CREATE INDEX idx_watchlist_wallets_address ON watchlist_wallets(wallet_address, chain);

-- ── Transactions (TimescaleDB hypertable) ─────────────────────────────────────

CREATE TABLE transactions (
    id             BIGSERIAL,
    chain          chain_type  NOT NULL,
    tx_hash        VARCHAR(128) NOT NULL,
    block_number   BIGINT,
    slot           BIGINT,
    block_time     TIMESTAMPTZ NOT NULL,
    from_address   VARCHAR(64),
    to_address     VARCHAR(64),
    tx_type        VARCHAR(32) NOT NULL,
    program_source VARCHAR(64),
    native_amount  NUMERIC(30,9),
    usd_value      NUMERIC(20,2),
    fee            NUMERIC(20,9),
    status         VARCHAR(16) NOT NULL DEFAULT 'confirmed',
    raw_data       JSONB,
    indexed_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (id, block_time)
);

SELECT create_hypertable('transactions', 'block_time',
    chunk_time_interval => INTERVAL '1 week');

-- Idempotency: prevent duplicate ingestion
CREATE UNIQUE INDEX idx_txns_hash_chain_time
    ON transactions(tx_hash, chain, block_time);

CREATE INDEX idx_txns_from       ON transactions(from_address, block_time DESC);
CREATE INDEX idx_txns_to         ON transactions(to_address, block_time DESC);
CREATE INDEX idx_txns_type_time  ON transactions(tx_type, block_time DESC);
CREATE INDEX idx_txns_source     ON transactions(program_source, block_time DESC)
    WHERE program_source IS NOT NULL;

-- ── Token Transfers ───────────────────────────────────────────────────────────

CREATE TABLE token_transfers (
    id            BIGSERIAL,
    tx_hash       VARCHAR(128) NOT NULL,
    chain         chain_type   NOT NULL,
    block_time    TIMESTAMPTZ  NOT NULL,
    token_address VARCHAR(64)  NOT NULL,
    token_symbol  VARCHAR(20),
    from_address  VARCHAR(64),
    to_address    VARCHAR(64),
    amount        NUMERIC(40,0) NOT NULL,
    decimals      SMALLINT     NOT NULL,
    usd_value     NUMERIC(20,2),
    PRIMARY KEY (id, block_time)
);

SELECT create_hypertable('token_transfers', 'block_time',
    chunk_time_interval => INTERVAL '1 week');

CREATE INDEX idx_transfers_from   ON token_transfers(from_address, block_time DESC);
CREATE INDEX idx_transfers_to     ON token_transfers(to_address, block_time DESC);
CREATE INDEX idx_transfers_token  ON token_transfers(token_address, block_time DESC);

-- ── Balance Snapshots (TimescaleDB) ──────────────────────────────────────────

CREATE TABLE balance_snapshots (
    id             BIGSERIAL,
    wallet_address VARCHAR(64)  NOT NULL,
    chain          chain_type   NOT NULL,
    token_address  VARCHAR(64)  NOT NULL,
    token_symbol   VARCHAR(20),
    balance        NUMERIC(40,0) NOT NULL,
    usd_price      NUMERIC(20,8),
    usd_value      NUMERIC(20,2),
    snapshot_at    TIMESTAMPTZ  NOT NULL,
    PRIMARY KEY (id, snapshot_at)
);

SELECT create_hypertable('balance_snapshots', 'snapshot_at',
    chunk_time_interval => INTERVAL '1 day');

CREATE INDEX idx_balance_wallet ON balance_snapshots(wallet_address, chain, snapshot_at DESC);

-- Auto-compress chunks older than 7 days (~80% storage saving)
SELECT add_compression_policy('balance_snapshots', INTERVAL '7 days');
SELECT add_compression_policy('transactions',      INTERVAL '30 days');
SELECT add_compression_policy('token_transfers',   INTERVAL '30 days');

-- ── Portfolio Snapshots (TimescaleDB) ─────────────────────────────────────────

CREATE TABLE portfolio_snapshots (
    id              BIGSERIAL,
    profile_id      UUID         NOT NULL,
    total_usd_value NUMERIC(20,2) NOT NULL,
    breakdown       JSONB        NOT NULL DEFAULT '{}',
    wallet_count    SMALLINT     NOT NULL,
    snapshot_at     TIMESTAMPTZ  NOT NULL,
    PRIMARY KEY (id, snapshot_at)
);

SELECT create_hypertable('portfolio_snapshots', 'snapshot_at',
    chunk_time_interval => INTERVAL '1 day');

CREATE INDEX idx_portfolio_profile ON portfolio_snapshots(profile_id, snapshot_at DESC);
SELECT add_compression_policy('portfolio_snapshots', INTERVAL '7 days');

-- ── Continuous Aggregate: daily portfolio ─────────────────────────────────────

CREATE MATERIALIZED VIEW portfolio_daily
WITH (timescaledb.continuous) AS
SELECT
    time_bucket('1 day', snapshot_at) AS day,
    profile_id,
    AVG(total_usd_value)              AS avg_usd,
    MAX(total_usd_value)              AS max_usd,
    MIN(total_usd_value)              AS min_usd
FROM portfolio_snapshots
GROUP BY 1, 2
WITH NO DATA;

SELECT add_continuous_aggregate_policy('portfolio_daily',
    start_offset      => INTERVAL '7 days',
    end_offset        => INTERVAL '1 hour',
    schedule_interval => INTERVAL '1 hour');

-- ── Token Metadata ────────────────────────────────────────────────────────────

CREATE TABLE token_metadata (
    id            UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    chain         chain_type  NOT NULL,
    address       VARCHAR(64) NOT NULL,
    symbol        VARCHAR(20),
    name          VARCHAR(100),
    decimals      SMALLINT    NOT NULL DEFAULT 9,
    logo_uri      TEXT,
    coingecko_id  VARCHAR(64),
    is_verified   BOOLEAN     NOT NULL DEFAULT false,
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (chain, address)
);

-- ── Alerts ────────────────────────────────────────────────────────────────────

CREATE TABLE alerts (
    id               UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    profile_id       UUID        NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    name             VARCHAR(100) NOT NULL,
    alert_type       alert_type  NOT NULL,
    chain            chain_type,
    conditions       JSONB       NOT NULL DEFAULT '{}',
    channels         JSONB       NOT NULL DEFAULT '[]',
    is_active        BOOLEAN     NOT NULL DEFAULT true,
    cooldown_seconds INTEGER     NOT NULL DEFAULT 300,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_alerts_profile ON alerts(profile_id);

CREATE TABLE alert_wallet_watches (
    alert_id       UUID        NOT NULL REFERENCES alerts(id) ON DELETE CASCADE,
    wallet_address VARCHAR(64) NOT NULL,
    chain          chain_type  NOT NULL,
    PRIMARY KEY (alert_id, wallet_address, chain)
);

CREATE INDEX idx_alert_watches_wallet ON alert_wallet_watches(wallet_address, chain);

CREATE TABLE alert_events (
    id               UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    alert_id         UUID        NOT NULL REFERENCES alerts(id),
    chain            chain_type  NOT NULL,
    tx_signature     VARCHAR(128),
    triggered_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    payload          JSONB       NOT NULL DEFAULT '{}',
    delivered_at     TIMESTAMPTZ,
    delivery_status  VARCHAR(16) NOT NULL DEFAULT 'pending'
);

CREATE INDEX idx_alert_events_alert ON alert_events(alert_id, triggered_at DESC);

-- ── Social ────────────────────────────────────────────────────────────────────

CREATE TABLE profile_follows (
    follower_id  UUID        NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    followee_id  UUID        NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (follower_id, followee_id),
    CHECK (follower_id <> followee_id)
);

CREATE TABLE wallet_follows (
    profile_id     UUID        NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    wallet_address VARCHAR(64) NOT NULL,
    chain          chain_type  NOT NULL,
    label          VARCHAR(64),
    followed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (profile_id, wallet_address, chain)
);

CREATE INDEX idx_wallet_follows_wallet ON wallet_follows(wallet_address, chain);
