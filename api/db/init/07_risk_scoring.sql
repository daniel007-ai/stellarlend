-- Lending Pool Risk Scoring Schema
-- Issue #608: Risk scoring framework with real-time ratings

CREATE TABLE IF NOT EXISTS pool_risk_scores (
    id                  UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    pool_address        TEXT        NOT NULL UNIQUE,
    overall_score       INTEGER     NOT NULL,  -- 0-1000
    rating              TEXT        NOT NULL,  -- A+, A, A-, B+, etc.
    asset_volatility_score  INTEGER NOT NULL,
    oracle_deviation_score  INTEGER NOT NULL,
    pool_utilization_score  INTEGER NOT NULL,
    liquidation_history_score INTEGER NOT NULL,
    collateral_quality_score INTEGER NOT NULL,
    concentration_risk_score INTEGER NOT NULL,
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_risk_scores_pool     ON pool_risk_scores (pool_address);
CREATE INDEX IF NOT EXISTS idx_risk_scores_rating   ON pool_risk_scores (rating);
CREATE INDEX IF NOT EXISTS idx_risk_scores_overall  ON pool_risk_scores (overall_score DESC);

CREATE TABLE IF NOT EXISTS risk_factor_history (
    id                  UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    pool_address        TEXT        NOT NULL,
    overall_score       INTEGER     NOT NULL,
    rating              TEXT        NOT NULL,
    asset_volatility_score  INTEGER NOT NULL,
    oracle_deviation_score  INTEGER NOT NULL,
    pool_utilization_score  INTEGER NOT NULL,
    liquidation_history_score INTEGER NOT NULL,
    collateral_quality_score INTEGER NOT NULL,
    concentration_risk_score INTEGER NOT NULL,
    recorded_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_risk_history_pool       ON risk_factor_history (pool_address);
CREATE INDEX IF NOT EXISTS idx_risk_history_recorded   ON risk_factor_history (pool_address, recorded_at DESC);
