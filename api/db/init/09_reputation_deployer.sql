-- Deployer Reputation Schema
-- Issue #606: Lending pool deployer and user reputation system

CREATE TABLE IF NOT EXISTS deployer_profiles (
    id                  UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    deployer_address    TEXT        NOT NULL UNIQUE,
    pool_count          INTEGER     NOT NULL DEFAULT 0,
    total_tvl           NUMERIC     NOT NULL DEFAULT 0,
    total_borrows       NUMERIC     NOT NULL DEFAULT 0,
    total_defaults      INTEGER     NOT NULL DEFAULT 0,
    flagged             BOOLEAN     NOT NULL DEFAULT FALSE,
    reputation_score    INTEGER     NOT NULL DEFAULT 0,
    reputation_tier     TEXT        NOT NULL DEFAULT 'Bronze',
    bond_amount         NUMERIC     NOT NULL DEFAULT 0,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_deployer_profiles_address ON deployer_profiles (deployer_address);
CREATE INDEX IF NOT EXISTS idx_deployer_profiles_score   ON deployer_profiles (reputation_score DESC);

CREATE TABLE IF NOT EXISTS pool_reviews (
    id                  UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    pool_address        TEXT        NOT NULL,
    reviewer_address    TEXT        NOT NULL,
    rating              INTEGER     NOT NULL CHECK (rating >= 1 AND rating <= 5),
    comment             TEXT,
    verified_deposit    BOOLEAN     NOT NULL DEFAULT FALSE,
    deposit_amount      NUMERIC,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_pool_reviews_pool         ON pool_reviews (pool_address);
CREATE INDEX IF NOT EXISTS idx_pool_reviews_reviewer     ON pool_reviews (reviewer_address);
CREATE UNIQUE INDEX IF NOT EXISTS idx_pool_reviews_unique ON pool_reviews (pool_address, reviewer_address);

CREATE TABLE IF NOT EXISTS reputation_events (
    id                  UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    deployer_address    TEXT        NOT NULL,
    event_type          TEXT        NOT NULL,
    pool_address        TEXT,
    details             JSONB,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_reputation_events_deployer ON reputation_events (deployer_address);
CREATE INDEX IF NOT EXISTS idx_reputation_events_type      ON reputation_events (event_type);
