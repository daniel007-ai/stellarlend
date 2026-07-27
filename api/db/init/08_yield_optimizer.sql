-- Yield Optimizer Schema
-- Issue #607: Auto-compounding vault and yield optimization

CREATE TABLE IF NOT EXISTS yield_vaults (
    id                  UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    vault_address       TEXT        NOT NULL UNIQUE,
    share_token         TEXT        NOT NULL,
    underlying_asset    TEXT        NOT NULL,
    reward_asset        TEXT        NOT NULL,
    total_assets        NUMERIC     NOT NULL DEFAULT 0,
    total_shares        NUMERIC     NOT NULL DEFAULT 0,
    share_price         NUMERIC     NOT NULL DEFAULT 1000000000,
    performance_fee_bps INTEGER     NOT NULL DEFAULT 1000,
    management_fee_bps  INTEGER     NOT NULL DEFAULT 100,
    harvest_interval_secs BIGINT    NOT NULL DEFAULT 86400,
    apy_base            NUMERIC,      -- base APY without compounding
    apy_compounded      NUMERIC,      -- APY with auto-compounding
    apy_boost_bps       INTEGER,      -- boost in basis points
    last_harvested_at   TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_yield_vaults_asset ON yield_vaults (underlying_asset);

CREATE TABLE IF NOT EXISTS yield_compounding_events (
    id                  UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    vault_address       TEXT        NOT NULL,
    rewards_claimed     NUMERIC     NOT NULL,
    rewards_reinvested  NUMERIC     NOT NULL,
    performance_fee     NUMERIC     NOT NULL,
    gas_cost_stroops    BIGINT,
    total_assets_before NUMERIC     NOT NULL,
    total_assets_after  NUMERIC     NOT NULL,
    share_price_before  NUMERIC     NOT NULL,
    share_price_after   NUMERIC     NOT NULL,
    compounded_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_compounding_vault      ON yield_compounding_events (vault_address);
CREATE INDEX IF NOT EXISTS idx_compounding_timestamp   ON yield_compounding_events (compounded_at DESC);

CREATE TABLE IF NOT EXISTS yield_strategies (
    id                  UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    vault_address       TEXT        NOT NULL,
    strategy_type       TEXT        NOT NULL,  -- 'conservative', 'moderate', 'aggressive'
    target_pools        JSONB       NOT NULL DEFAULT '[]',
    min_apy_bps         INTEGER     NOT NULL DEFAULT 0,
    max_allocation_pct  NUMERIC     NOT NULL DEFAULT 100,
    rebalance_threshold_bps INTEGER NOT NULL DEFAULT 100,
    is_active           BOOLEAN     NOT NULL DEFAULT TRUE,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_yield_strategies_vault ON yield_strategies (vault_address);
