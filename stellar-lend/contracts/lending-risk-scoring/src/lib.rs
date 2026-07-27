#![no_std]

use soroban_sdk::{contract, contracterror, contractimpl, contracttype, Address, Env, Vec};

const MAX_SCORE: u32 = 1000;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum RiskScoringError {
    Unauthorized = 1,
    NotInitialized = 2,
    AlreadyInitialized = 3,
    InvalidConfig = 4,
    PoolNotFound = 5,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RiskRating {
    APlus,
    A,
    AMinus,
    BPlus,
    B,
    BMinus,
    CPlus,
    C,
    CMinus,
    DPlus,
    D,
    DMinus,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RiskWeights {
    pub asset_volatility_weight_bps: u32,
    pub oracle_deviation_weight_bps: u32,
    pub pool_utilization_weight_bps: u32,
    pub liquidation_history_weight_bps: u32,
    pub collateral_quality_weight_bps: u32,
    pub concentration_risk_weight_bps: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RiskScore {
    pub pool: Address,
    pub overall_score: u32,
    pub rating: RiskRating,
    pub asset_volatility_score: u32,
    pub oracle_deviation_score: u32,
    pub pool_utilization_score: u32,
    pub liquidation_history_score: u32,
    pub collateral_quality_score: u32,
    pub concentration_risk_score: u32,
    pub updated_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RiskScoreHistory {
    pub scores: Vec<RiskScore>,
}

#[contracttype]
#[derive(Clone, Debug)]
enum DataKey {
    Admin,
    Config,
    PoolRiskScore(Address),
    PoolHistory(Address),
    PoolCount,
    AllPools,
}

#[contract]
pub struct LendingRiskScoring;

#[contractimpl]
impl LendingRiskScoring {
    pub fn initialize(env: Env, admin: Address, weights: RiskWeights) -> Result<(), RiskScoringError> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(RiskScoringError::AlreadyInitialized);
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Config, &weights);
        env.storage().instance().set(&DataKey::PoolCount, &0u32);
        Ok(())
    }

    pub fn set_weights(env: Env, admin: Address, weights: RiskWeights) -> Result<(), RiskScoringError> {
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).ok_or(RiskScoringError::NotInitialized)?;
        if admin != stored_admin {
            return Err(RiskScoringError::Unauthorized);
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Config, &weights);
        Ok(())
    }

    pub fn get_weights(env: Env) -> Result<RiskWeights, RiskScoringError> {
        env.storage().instance().get(&DataKey::Config).ok_or(RiskScoringError::NotInitialized)
    }

    pub fn register_pool(env: Env, admin: Address, pool: Address) -> Result<(), RiskScoringError> {
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).ok_or(RiskScoringError::NotInitialized)?;
        if admin != stored_admin {
            return Err(RiskScoringError::Unauthorized);
        }
        admin.require_auth();

        let mut count: u32 = env.storage().instance().get(&DataKey::PoolCount).unwrap_or(0);
        count += 1;
        env.storage().instance().set(&DataKey::PoolCount, &count);

        let mut pools: Vec<Address> = env.storage().instance().get(&DataKey::AllPools).unwrap_or_else(|| Vec::new(&env));
        pools.push_back(pool.clone());
        env.storage().instance().set(&DataKey::AllPools, &pools);
        Ok(())
    }

    pub fn update_risk_score(
        env: Env,
        pool: Address,
        asset_volatility: u32,
        oracle_deviation: u32,
        pool_utilization: u32,
        liquidation_count: u32,
        total_loans: u32,
        collateral_quality: u32,
        concentration_risk: u32,
    ) -> Result<RiskScore, RiskScoringError> {
        let config: RiskWeights = env.storage().instance().get(&DataKey::Config).ok_or(RiskScoringError::NotInitialized)?;

        let vol_score = 1000u32.saturating_sub(asset_volatility);
        let oracle_score = 1000u32.saturating_sub(oracle_deviation);

        let util_score = if pool_utilization > 1000 { 0 }
            else if pool_utilization > 700 { 1000 - (pool_utilization - 700) * 3 }
            else if pool_utilization > 300 { 1000 - (700 - pool_utilization) * 2 }
            else { pool_utilization * 2 };

        let util_score = util_score.min(1000);

        let liq_rate = if total_loans > 0 {
            (liquidation_count as u64 * 1000) / (total_loans as u64)
        } else { 0 };
        let liq_score = 1000u32.saturating_sub(liq_rate as u32);

        let qual_score = collateral_quality.min(1000);

        let conc_score = 1000u32.saturating_sub(concentration_risk);

        let total_weight: u64 = config.asset_volatility_weight_bps as u64
            + config.oracle_deviation_weight_bps as u64
            + config.pool_utilization_weight_bps as u64
            + config.liquidation_history_weight_bps as u64
            + config.collateral_quality_weight_bps as u64
            + config.concentration_risk_weight_bps as u64;

        if total_weight == 0 {
            return Err(RiskScoringError::InvalidConfig);
        }

        let weighted = (vol_score as u64) * (config.asset_volatility_weight_bps as u64)
            + (oracle_score as u64) * (config.oracle_deviation_weight_bps as u64)
            + (util_score as u64) * (config.pool_utilization_weight_bps as u64)
            + (liq_score as u64) * (config.liquidation_history_weight_bps as u64)
            + (qual_score as u64) * (config.collateral_quality_weight_bps as u64)
            + (conc_score as u64) * (config.concentration_risk_weight_bps as u64);

        let overall = (weighted / total_weight) as u32;

        let rating = Self::score_to_rating(overall);

        let score = RiskScore {
            pool: pool.clone(),
            overall_score: overall,
            rating,
            asset_volatility_score: vol_score,
            oracle_deviation_score: oracle_score,
            pool_utilization_score: util_score,
            liquidation_history_score: liq_score,
            collateral_quality_score: qual_score,
            concentration_risk_score: conc_score,
            updated_at: env.ledger().timestamp(),
        };

        env.storage().persistent().set(&DataKey::PoolRiskScore(pool.clone()), &score);

        let mut history: Vec<RiskScore> = env.storage()
            .persistent()
            .get(&DataKey::PoolHistory(pool.clone()))
            .unwrap_or_else(|| Vec::new(&env));
        history.push_back(score.clone());
        while history.len() > 100 {
            history.remove(0);
        }
        env.storage().persistent().set(&DataKey::PoolHistory(pool), &history);

        env.events().publish(
            (soroban_sdk::symbol_short!("RiskUpd"),),
            (&pool, overall, rating as u32),
        );

        Ok(score)
    }

    pub fn get_risk_score(env: Env, pool: Address) -> Result<RiskScore, RiskScoringError> {
        env.storage().persistent().get(&DataKey::PoolRiskScore(pool)).ok_or(RiskScoringError::PoolNotFound)
    }

    pub fn get_risk_history(env: Env, pool: Address) -> Vec<RiskScore> {
        env.storage().persistent().get(&DataKey::PoolHistory(pool)).unwrap_or_else(|| Vec::new(&env))
    }

    pub fn get_all_pools(env: Env) -> Vec<Address> {
        env.storage().instance().get(&DataKey::AllPools).unwrap_or_else(|| Vec::new(&env))
    }

    pub fn get_rating_text(rating: RiskRating) -> soroban_sdk::String {
        let s = match rating {
            RiskRating::APlus => "A+",
            RiskRating::A => "A",
            RiskRating::AMinus => "A-",
            RiskRating::BPlus => "B+",
            RiskRating::B => "B",
            RiskRating::BMinus => "B-",
            RiskRating::CPlus => "C+",
            RiskRating::C => "C",
            RiskRating::CMinus => "C-",
            RiskRating::DPlus => "D+",
            RiskRating::D => "D",
            RiskRating::DMinus => "D-",
        };
        soroban_sdk::String::from_str(&env, s)
    }

    fn score_to_rating(score: u32) -> RiskRating {
        match score {
            950..=1000 => RiskRating::APlus,
            900..=949 => RiskRating::A,
            850..=899 => RiskRating::AMinus,
            800..=849 => RiskRating::BPlus,
            750..=799 => RiskRating::B,
            700..=749 => RiskRating::BMinus,
            650..=699 => RiskRating::CPlus,
            600..=649 => RiskRating::C,
            550..=599 => RiskRating::CMinus,
            500..=549 => RiskRating::DPlus,
            400..=499 => RiskRating::D,
            _ => RiskRating::DMinus,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::testutils::{Address as _, Env};

    fn default_weights() -> RiskWeights {
        RiskWeights {
            asset_volatility_weight_bps: 2500,
            oracle_deviation_weight_bps: 2000,
            pool_utilization_weight_bps: 2000,
            liquidation_history_weight_bps: 1500,
            collateral_quality_weight_bps: 1000,
            concentration_risk_weight_bps: 1000,
        }
    }

    #[test]
    fn test_initialize() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let contract_id = env.register(LendingRiskScoring, ());
        let client = LendingRiskScoringContractClient::new(&env, &contract_id);

        let result = client.initialize(&admin, &default_weights());
        assert!(result.is_ok());
    }

    #[test]
    fn test_update_risk_score() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let contract_id = env.register(LendingRiskScoring, ());
        let client = LendingRiskScoringContractClient::new(&env, &contract_id);
        let pool = Address::generate(&env);

        client.initialize(&admin, &default_weights());
        client.register_pool(&admin, &pool);

        let score = client.update_risk_score(
            &pool, &200, &100, &700, &5, &1000, &800, &150
        );
        assert!(score.overall_score > 0);
        assert!(score.overall_score <= 1000);
    }

    #[test]
    fn test_rating_progression() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let contract_id = env.register(LendingRiskScoring, ());
        let client = LendingRiskScoringContractClient::new(&env, &contract_id);
        let pool = Address::generate(&env);

        client.initialize(&admin, &default_weights());
        client.register_pool(&admin, &pool);

        let perfect = client.update_risk_score(
            &pool, &0, &0, &700, &0, &1000, &1000, &0
        );
        assert_eq!(perfect.rating, RiskRating::APlus);

        let poor = client.update_risk_score(
            &pool, &900, &800, &200, &500, &1000, &100, &800
        );
        assert!(matches!(poor.rating, RiskRating::D | RiskRating::DMinus | RiskRating::DPlus));
    }
}
