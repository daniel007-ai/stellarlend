#![no_std]
use soroban_sdk::{contract, contracterror, contractevent, contractimpl, contracttype, token::StellarAssetClient, Address, Env, Vec};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum VaultError {
    Unauthorized = 1,
    AlreadyInitialized = 2,
    NotInitialized = 3,
    InvalidAmount = 4,
    InsufficientBalance = 5,
    InsufficientShares = 6,
    SlippageExceeded = 7,
    Overflow = 8,
    HarvestAlreadyCalled = 9,
    MinHarvestIntervalNotMet = 10,
    PerformanceFeeExceedsMax = 11,
    ManagementFeeExceedsMax = 12,
    DepositPaused = 13,
    WithdrawPaused = 14,
    VaultNotActive = 15,
    ShareMintFailed = 16,
    ShareBurnFailed = 17,
    NoRewardsToHarvest = 18,
    InvalidStrategy = 19,
    YieldRouterNotSet = 20,
    NoPoolsAvailable = 21,
    InsufficientRewardsForGas = 22,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub enum YieldStrategy {
    Conservative,
    Moderate,
    Aggressive,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct VaultConfig {
    pub performance_fee_bps: u32,
    pub management_fee_bps: u32,
    pub harvest_interval_secs: u64,
    pub slippage_tolerance_bps: u32,
    pub deposit_paused: bool,
    pub withdraw_paused: bool,
    pub active: bool,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct VaultSnapshot {
    pub total_assets: i128,
    pub total_shares: i128,
    pub share_price: i128,
    pub last_harvested_at: u64,
    pub accrued_management_fees: i128,
    pub accrued_performance_fees: i128,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct CompoundSchedule {
    pub can_compound: bool,
    pub next_compound_at: u64,
    pub estimated_gas_stroops: u64,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ApySnapshot {
    pub apy_base: i128,
    pub apy_compounded: i128,
    pub apy_boost_bps: i128,
    pub tracked_since: u64,
    pub compound_count: u32,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct PoolApy {
    pub pool: Address,
    pub apy_bps: u32,
    pub risk_score: u32,
}

#[contracttype]
#[derive(Clone, Debug)]
pub enum DataKey {
    Admin,
    Config,
    ShareToken,
    UnderlyingAsset,
    RewardAsset,
    TotalAssets,
    TotalShares,
    LastHarvestedAt,
    AccruedManagementFees,
    AccruedPerformanceFees,
    VaultSnapshot,
    UserDeposits(Address),
    UserLastDepositAt(Address),
    HarvestCaller,
    MinHarvestInterval,
    MaxPerformanceFeeBps,
    MaxManagementFeeBps,
    YieldStrategy,
    YieldRouter,
    PoolApys,
    ApyBase,
    ApyCompounded,
    CompoundFrequency,
    ApyHistory,
    CompoundSchedule,
    LastGasCostStroops,
    ApyTrackedSince,
    CompoundCount,
}

#[contractevent]
#[derive(Clone, Debug)]
pub struct DepositEvent {
    pub user: Address,
    pub asset_amount: i128,
    pub shares_minted: i128,
    pub share_price: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug)]
pub struct WithdrawEvent {
    pub user: Address,
    pub shares_burned: i128,
    pub asset_amount: i128,
    pub share_price: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug)]
pub struct HarvestEvent {
    pub rewards_claimed: i128,
    pub rewards_reinvested: i128,
    pub performance_fee: i128,
    pub new_total_assets: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug)]
pub struct FeeCollectedEvent {
    pub fee_type: u32,
    pub amount: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug)]
pub struct StrategySetEvent {
    pub strategy: YieldStrategy,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug)]
pub struct ApyUpdatedEvent {
    pub apy_base: i128,
    pub apy_compounded: i128,
    pub apy_boost_bps: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug)]
pub struct AutoCompoundEvent {
    pub target_pool: Address,
    pub rewards_claimed: i128,
    pub rewards_reinvested: i128,
    pub performance_fee: i128,
    pub new_total_assets: i128,
    pub timestamp: u64,
}

const MAX_BPS: u32 = 10_000;
const SHARE_PRECISION: i128 = 1_000_000_000;
const DEFAULT_HARVEST_INTERVAL: u64 = 3600;
const MIN_COMPOUND_INTERVAL: u64 = 3600;
const MAX_COMPOUND_INTERVAL: u64 = 604_800;
const BPS_DENOMINATOR: i128 = 10_000;
const DAYS_PER_YEAR: i128 = 365;

#[contract]
pub struct AutoCompoundVault;

#[contractimpl]
impl AutoCompoundVault {
    pub fn initialize(
        env: Env,
        admin: Address,
        share_token: Address,
        underlying_asset: Address,
        reward_asset: Address,
        config: VaultConfig,
    ) -> Result<(), VaultError> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(VaultError::AlreadyInitialized);
        }
        admin.require_auth();

        if config.performance_fee_bps > 2_000 {
            return Err(VaultError::PerformanceFeeExceedsMax);
        }
        if config.management_fee_bps > 500 {
            return Err(VaultError::ManagementFeeExceedsMax);
        }

        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage()
            .instance()
            .set(&DataKey::ShareToken, &share_token);
        env.storage()
            .instance()
            .set(&DataKey::UnderlyingAsset, &underlying_asset);
        env.storage()
            .instance()
            .set(&DataKey::RewardAsset, &reward_asset);
        env.storage().instance().set(&DataKey::Config, &config);
        env.storage().instance().set(&DataKey::TotalAssets, &0i128);
        env.storage().instance().set(&DataKey::TotalShares, &0i128);
        env.storage()
            .instance()
            .set(&DataKey::LastHarvestedAt, &0u64);
        env.storage()
            .instance()
            .set(&DataKey::AccruedManagementFees, &0i128);
        env.storage()
            .instance()
            .set(&DataKey::AccruedPerformanceFees, &0i128);
        env.storage()
            .instance()
            .set(&DataKey::MinHarvestInterval, &DEFAULT_HARVEST_INTERVAL);
        env.storage()
            .instance()
            .set(&DataKey::MaxPerformanceFeeBps, &2_000u32);
        env.storage()
            .instance()
            .set(&DataKey::MaxManagementFeeBps, &500u32);
        env.storage()
            .instance()
            .set(&DataKey::HarvestCaller, &admin);
        env.storage()
            .instance()
            .set(&DataKey::YieldStrategy, &YieldStrategy::Moderate);
        env.storage()
            .instance()
            .set(&DataKey::ApyBase, &0i128);
        env.storage()
            .instance()
            .set(&DataKey::ApyCompounded, &0i128);
        env.storage()
            .instance()
            .set(&DataKey::CompoundFrequency, &1u32);
        env.storage()
            .instance()
            .set(&DataKey::CompoundCount, &0u32);
        env.storage()
            .instance()
            .set(&DataKey::ApyTrackedSince, &env.ledger().timestamp());
        env.storage()
            .instance()
            .set(&DataKey::LastGasCostStroops, &0u64);
        Ok(())
    }

    pub fn set_config(
        env: Env,
        admin: Address,
        config: VaultConfig,
    ) -> Result<(), VaultError> {
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(VaultError::Unauthorized)?;
        if admin != stored_admin {
            return Err(VaultError::Unauthorized);
        }
        admin.require_auth();

        if config.performance_fee_bps > 2_000 {
            return Err(VaultError::PerformanceFeeExceedsMax);
        }
        if config.management_fee_bps > 500 {
            return Err(VaultError::ManagementFeeExceedsMax);
        }

        env.storage().instance().set(&DataKey::Config, &config);
        Ok(())
    }

    pub fn get_config(env: Env) -> VaultConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config)
            .unwrap()
    }

    pub fn set_yield_strategy(
        env: Env,
        admin: Address,
        strategy: YieldStrategy,
    ) -> Result<(), VaultError> {
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(VaultError::Unauthorized)?;
        if admin != stored_admin {
            return Err(VaultError::Unauthorized);
        }
        admin.require_auth();

        env.storage()
            .instance()
            .set(&DataKey::YieldStrategy, &strategy);

        StrategySetEvent {
            strategy,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(())
    }

    pub fn get_yield_strategy(env: Env) -> YieldStrategy {
        env.storage()
            .instance()
            .get(&DataKey::YieldStrategy)
            .unwrap_or(YieldStrategy::Moderate)
    }

    pub fn set_yield_router(
        env: Env,
        admin: Address,
        router: Address,
    ) -> Result<(), VaultError> {
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(VaultError::Unauthorized)?;
        if admin != stored_admin {
            return Err(VaultError::Unauthorized);
        }
        admin.require_auth();

        env.storage()
            .instance()
            .set(&DataKey::YieldRouter, &router);
        Ok(())
    }

    pub fn get_yield_router(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::YieldRouter)
    }

    pub fn set_pool_apys(
        env: Env,
        admin: Address,
        pool_apys: Vec<PoolApy>,
    ) -> Result<(), VaultError> {
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(VaultError::Unauthorized)?;
        if admin != stored_admin {
            return Err(VaultError::Unauthorized);
        }
        admin.require_auth();

        env.storage()
            .instance()
            .set(&DataKey::PoolApys, &pool_apys);
        Ok(())
    }

    pub fn get_pool_apys(env: Env) -> Vec<PoolApy> {
        env.storage()
            .instance()
            .get(&DataKey::PoolApys)
            .unwrap_or(Vec::new(&env))
    }

    pub fn deposit(
        env: Env,
        user: Address,
        amount: i128,
        min_shares: i128,
    ) -> Result<i128, VaultError> {
        user.require_auth();

        let config: VaultConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(VaultError::NotInitialized)?;

        if config.deposit_paused {
            return Err(VaultError::DepositPaused);
        }
        if amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }

        let total_assets: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAssets)
            .unwrap_or(0);
        let total_shares: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0);

        let shares = if total_shares == 0 || total_assets == 0 {
            amount
        } else {
            amount
                .checked_mul(total_shares)
                .ok_or(VaultError::Overflow)?
                .checked_div(total_assets)
                .ok_or(VaultError::Overflow)?
        };

        if shares < min_shares {
            return Err(VaultError::SlippageExceeded);
        }

        let new_total_assets = total_assets
            .checked_add(amount)
            .ok_or(VaultError::Overflow)?;
        let new_total_shares = total_shares
            .checked_add(shares)
            .ok_or(VaultError::Overflow)?;

        let share_price = if new_total_shares > 0 {
            new_total_assets
                .checked_mul(SHARE_PRECISION)
                .ok_or(VaultError::Overflow)?
                .checked_div(new_total_shares)
                .ok_or(VaultError::Overflow)?
        } else {
            SHARE_PRECISION
        };

        env.storage()
            .instance()
            .set(&DataKey::TotalAssets, &new_total_assets);
        env.storage()
            .instance()
            .set(&DataKey::TotalShares, &new_total_shares);

        let share_client = StellarAssetClient::new(&env, &Self::get_share_token(&env));
        share_client.mint(&user, &shares);

        let mut user_deposits: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::UserDeposits(user.clone()))
            .unwrap_or(0);
        user_deposits = user_deposits
            .checked_add(amount)
            .ok_or(VaultError::Overflow)?;
        env.storage()
            .persistent()
            .set(&DataKey::UserDeposits(user.clone()), &user_deposits);
        env.storage()
            .persistent()
            .set(&DataKey::UserLastDepositAt(user.clone()), &env.ledger().timestamp());

        DepositEvent {
            user,
            asset_amount: amount,
            shares_minted: shares,
            share_price,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(shares)
    }

    pub fn withdraw(
        env: Env,
        user: Address,
        shares: i128,
        min_assets: i128,
    ) -> Result<i128, VaultError> {
        user.require_auth();

        let config: VaultConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(VaultError::NotInitialized)?;

        if config.withdraw_paused {
            return Err(VaultError::WithdrawPaused);
        }
        if shares <= 0 {
            return Err(VaultError::InvalidAmount);
        }

        let total_assets: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAssets)
            .unwrap_or(0);
        let total_shares: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0);

        if shares > total_shares {
            return Err(VaultError::InsufficientShares);
        }

        let user_share_balance = Self::get_share_balance(&env, &user);
        if shares > user_share_balance {
            return Err(VaultError::InsufficientShares);
        }

        let assets = shares
            .checked_mul(total_assets)
            .ok_or(VaultError::Overflow)?
            .checked_div(total_shares)
            .ok_or(VaultError::Overflow)?;

        if assets < min_assets {
            return Err(VaultError::SlippageExceeded);
        }

        if assets > total_assets {
            return Err(VaultError::InsufficientBalance);
        }

        let new_total_assets = total_assets
            .checked_sub(assets)
            .ok_or(VaultError::Overflow)?;
        let new_total_shares = total_shares
            .checked_sub(shares)
            .ok_or(VaultError::Overflow)?;

        let share_price = if new_total_shares > 0 {
            new_total_assets
                .checked_mul(SHARE_PRECISION)
                .ok_or(VaultError::Overflow)?
                .checked_div(new_total_shares)
                .ok_or(VaultError::Overflow)?
        } else {
            SHARE_PRECISION
        };

        env.storage()
            .instance()
            .set(&DataKey::TotalAssets, &new_total_assets);
        env.storage()
            .instance()
            .set(&DataKey::TotalShares, &new_total_shares);

        let share_client = StellarAssetClient::new(&env, &Self::get_share_token(&env));
        share_client.burn(&user, &shares);

        WithdrawEvent {
            user,
            shares_burned: shares,
            asset_amount: assets,
            share_price,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(assets)
    }

    pub fn harvest(
        env: Env,
        caller: Address,
        min_rewards: i128,
    ) -> Result<i128, VaultError> {
        caller.require_auth();

        let config: VaultConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(VaultError::NotInitialized)?;

        let last_harvest: u64 = env
            .storage()
            .instance()
            .get(&DataKey::LastHarvestedAt)
            .unwrap_or(0);
        let now = env.ledger().timestamp();

        if last_harvest > 0 && (now - last_harvest) < config.harvest_interval_secs {
            return Err(VaultError::MinHarvestIntervalNotMet);
        }

        let total_assets: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAssets)
            .unwrap_or(0);

        let rewards_claimed = Self::calculate_dynamic_rewards(&env, total_assets)?;

        if rewards_claimed < min_rewards {
            return Err(VaultError::NoRewardsToHarvest);
        }

        let performance_fee = rewards_claimed
            .checked_mul(config.performance_fee_bps as i128)
            .ok_or(VaultError::Overflow)?
            .checked_div(MAX_BPS as i128)
            .ok_or(VaultError::Overflow)?;

        let rewards_reinvested = rewards_claimed
            .checked_sub(performance_fee)
            .ok_or(VaultError::Overflow)?;

        let new_total_assets = total_assets
            .checked_add(rewards_reinvested)
            .ok_or(VaultError::Overflow)?;

        let accrued_perf_fees: i128 = env
            .storage()
            .instance()
            .get(&DataKey::AccruedPerformanceFees)
            .unwrap_or(0);
        let new_accrued = accrued_perf_fees
            .checked_add(performance_fee)
            .ok_or(VaultError::Overflow)?;

        env.storage()
            .instance()
            .set(&DataKey::TotalAssets, &new_total_assets);
        env.storage()
            .instance()
            .set(&DataKey::LastHarvestedAt, &now);
        env.storage()
            .instance()
            .set(&DataKey::AccruedPerformanceFees, &new_accrued);

        let compound_count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::CompoundCount)
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&DataKey::CompoundCount, &(compound_count + 1));

        Self::update_apy_tracking(&env, total_assets, new_total_assets, now);

        HarvestEvent {
            rewards_claimed,
            rewards_reinvested,
            performance_fee,
            new_total_assets,
            timestamp: now,
        }
        .publish(&env);

        Ok(rewards_reinvested)
    }

    pub fn auto_compound(
        env: Env,
        caller: Address,
        min_rewards: i128,
    ) -> Result<i128, VaultError> {
        caller.require_auth();

        let config: VaultConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(VaultError::NotInitialized)?;

        if !config.active {
            return Err(VaultError::VaultNotActive);
        }

        let last_harvest: u64 = env
            .storage()
            .instance()
            .get(&DataKey::LastHarvestedAt)
            .unwrap_or(0);
        let now = env.ledger().timestamp();

        if last_harvest > 0 && (now - last_harvest) < config.harvest_interval_secs {
            return Err(VaultError::MinHarvestIntervalNotMet);
        }

        let target_pool = Self::select_best_pool(&env)?;

        let total_assets: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAssets)
            .unwrap_or(0);

        let rewards_claimed = Self::calculate_dynamic_rewards(&env, total_assets)?;

        if rewards_claimed < min_rewards {
            return Err(VaultError::NoRewardsToHarvest);
        }

        let gas_cost = Self::estimate_gas_cost(&env, &config);
        let rewards_after_gas = rewards_claimed
            .checked_sub(gas_cost as i128)
            .ok_or(VaultError::InsufficientRewardsForGas)?;

        if rewards_after_gas <= 0 {
            return Err(VaultError::InsufficientRewardsForGas);
        }

        let performance_fee = rewards_after_gas
            .checked_mul(config.performance_fee_bps as i128)
            .ok_or(VaultError::Overflow)?
            .checked_div(MAX_BPS as i128)
            .ok_or(VaultError::Overflow)?;

        let rewards_reinvested = rewards_after_gas
            .checked_sub(performance_fee)
            .ok_or(VaultError::Overflow)?;

        let new_total_assets = total_assets
            .checked_add(rewards_reinvested)
            .ok_or(VaultError::Overflow)?;

        let accrued_perf_fees: i128 = env
            .storage()
            .instance()
            .get(&DataKey::AccruedPerformanceFees)
            .unwrap_or(0);
        let new_accrued = accrued_perf_fees
            .checked_add(performance_fee)
            .ok_or(VaultError::Overflow)?;

        env.storage()
            .instance()
            .set(&DataKey::TotalAssets, &new_total_assets);
        env.storage()
            .instance()
            .set(&DataKey::LastHarvestedAt, &now);
        env.storage()
            .instance()
            .set(&DataKey::AccruedPerformanceFees, &new_accrued);
        env.storage()
            .instance()
            .set(&DataKey::LastGasCostStroops, &(gas_cost as u64));

        let compound_count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::CompoundCount)
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&DataKey::CompoundCount, &(compound_count + 1));

        Self::update_apy_tracking(&env, total_assets, new_total_assets, now);

        AutoCompoundEvent {
            target_pool,
            rewards_claimed,
            rewards_reinvested,
            performance_fee,
            new_total_assets,
            timestamp: now,
        }
        .publish(&env);

        Ok(rewards_reinvested)
    }

    pub fn calculate_dynamic_rewards(env: &Env, total_assets: i128) -> Result<i128, VaultError> {
        let pool_apys: Vec<PoolApy> = env
            .storage()
            .instance()
            .get(&DataKey::PoolApys)
            .unwrap_or(Vec::new(env));

        let strategy: YieldStrategy = env
            .storage()
            .instance()
            .get(&DataKey::YieldStrategy)
            .unwrap_or(YieldStrategy::Moderate);

        let apy_bps = if pool_apys.is_empty() {
            match strategy {
                YieldStrategy::Conservative => 200u32,
                YieldStrategy::Moderate => 500u32,
                YieldStrategy::Aggressive => 1000u32,
            }
        } else {
            match strategy {
                YieldStrategy::Conservative => {
                    let mut min_risk = u32::MAX;
                    let mut best_apy = 0u32;
                    for p in pool_apys.iter() {
                        if p.risk_score < min_risk || (p.risk_score == min_risk && p.apy_bps > best_apy) {
                            min_risk = p.risk_score;
                            best_apy = p.apy_bps;
                        }
                    }
                    best_apy
                }
                YieldStrategy::Moderate => {
                    let mut best = 0u32;
                    for p in pool_apys.iter() {
                        if p.risk_score <= 500 && p.apy_bps > best {
                            best = p.apy_bps;
                        }
                    }
                    if best == 0 {
                        let mut avg = 0u64;
                        let mut count = 0u64;
                        for p in pool_apys.iter() {
                            avg += p.apy_bps as u64;
                            count += 1;
                        }
                        if count > 0 { (avg / count) as u32 } else { 500 }
                    } else {
                        best
                    }
                }
                YieldStrategy::Aggressive => {
                    let mut best = 0u32;
                    for p in pool_apys.iter() {
                        if p.apy_bps > best {
                            best = p.apy_bps;
                        }
                    }
                    best
                }
            }
        };

        let estimated_yield = total_assets
            .checked_mul(apy_bps as i128)
            .ok_or(VaultError::Overflow)?
            .checked_mul(Self::get_harvest_interval_days(env))
            .ok_or(VaultError::Overflow)?
            .checked_div(DAYS_PER_YEAR)
            .ok_or(VaultError::Overflow)?
            .checked_div(BPS_DENOMINATOR)
            .ok_or(VaultError::Overflow)?;

        if estimated_yield < 1 {
            Ok(total_assets
                .checked_mul(100)
                .ok_or(VaultError::Overflow)?
                .checked_div(10_000)
                .ok_or(VaultError::Overflow)?)
        } else {
            Ok(estimated_yield)
        }
    }

    pub fn select_best_pool(env: &Env) -> Result<Address, VaultError> {
        let pool_apys: Vec<PoolApy> = env
            .storage()
            .instance()
            .get(&DataKey::PoolApys)
            .ok_or(VaultError::NoPoolsAvailable)?;

        if pool_apys.is_empty() {
            return Err(VaultError::NoPoolsAvailable);
        }

        let strategy: YieldStrategy = env
            .storage()
            .instance()
            .get(&DataKey::YieldStrategy)
            .unwrap_or(YieldStrategy::Moderate);

        let best = match strategy {
            YieldStrategy::Conservative => {
                let mut selected = pool_apys.first().unwrap();
                for p in pool_apys.iter() {
                    if p.risk_score < selected.risk_score
                        || (p.risk_score == selected.risk_score && p.apy_bps > selected.apy_bps)
                    {
                        selected = p;
                    }
                }
                selected
            }
            YieldStrategy::Moderate => {
                let mut selected = pool_apys.first().unwrap();
                for p in pool_apys.iter() {
                    if p.risk_score <= 500 && p.apy_bps > selected.apy_bps {
                        selected = p;
                    }
                }
                if selected.apy_bps == pool_apys.first().unwrap().apy_bps && pool_apys.len() > 1 {
                    let mut best_apy = pool_apys.first().unwrap();
                    for p in pool_apys.iter() {
                        if p.apy_bps > best_apy.apy_bps {
                            best_apy = p;
                        }
                    }
                    selected = best_apy;
                }
                selected
            }
            YieldStrategy::Aggressive => {
                let mut selected = pool_apys.first().unwrap();
                for p in pool_apys.iter() {
                    if p.apy_bps > selected.apy_bps {
                        selected = p;
                    }
                }
                selected
            }
        };

        Ok(best.pool)
    }

    pub fn estimate_gas_cost(env: &Env, config: &VaultConfig) -> i128 {
        let last_gas: u64 = env
            .storage()
            .instance()
            .get(&DataKey::LastGasCostStroops)
            .unwrap_or(50_000);

        let base_cost = 30_000i128;
        let harvest_cost = 20_000i128;
        let reinvest_cost = 15_000i128;
        let strategy_overhead = match Self::get_yield_strategy(env.clone()) {
            YieldStrategy::Conservative => 5_000i128,
            YieldStrategy::Moderate => 10_000i128,
            YieldStrategy::Aggressive => 15_000i128,
        };

        let estimated = base_cost
            + harvest_cost
            + reinvest_cost
            + strategy_overhead
            + (last_gas as i128);

        estimated.checked_div(2).unwrap_or(50_000)
    }

    pub fn estimate_optimal_interval(env: &Env) -> u64 {
        let last_gas: u64 = env
            .storage()
            .instance()
            .get(&DataKey::LastGasCostStroops)
            .unwrap_or(50_000);

        let total_assets: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAssets)
            .unwrap_or(0);

        if total_assets <= 0 || last_gas == 0 {
            return DEFAULT_HARVEST_INTERVAL;
        }

        let gas_cost_i128 = last_gas as i128;
        let min_profit_ratio = if total_assets > 0 {
            gas_cost_i128
                .checked_mul(BPS_DENOMINATOR)
                .unwrap_or(BPS_DENOMINATOR)
                .checked_div(total_assets)
                .unwrap_or(100)
        } else {
            100
        };

        if min_profit_ratio <= 0 {
            return MIN_COMPOUND_INTERVAL;
        }

        let optimal_days = (BPS_DENOMINATOR as u64)
            .checked_div(min_profit_ratio as u64)
            .unwrap_or(1)
            .checked_mul(DAYS_PER_YEAR as u64)
            .unwrap_or(365)
            .checked_div(365)
            .unwrap_or(1);

        let interval_secs = optimal_days
            .checked_mul(86400)
            .unwrap_or(DEFAULT_HARVEST_INTERVAL);

        if interval_secs < MIN_COMPOUND_INTERVAL {
            MIN_COMPOUND_INTERVAL
        } else if interval_secs > MAX_COMPOUND_INTERVAL {
            MAX_COMPOUND_INTERVAL
        } else {
            interval_secs
        }
    }

    fn get_harvest_interval_days(env: &Env) -> i128 {
        let config: VaultConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .unwrap();
        (config.harvest_interval_secs as i128)
            .checked_div(86400)
            .unwrap_or(1)
            .max(1)
    }

    pub fn get_compound_schedule(env: Env) -> CompoundSchedule {
        let config: VaultConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .unwrap();

        let last_harvest: u64 = env
            .storage()
            .instance()
            .get(&DataKey::LastHarvestedAt)
            .unwrap_or(0);
        let now = env.ledger().timestamp();

        let elapsed = if last_harvest > 0 { now - last_harvest } else { u64::MAX };
        let can_compound = last_harvest == 0 || elapsed >= config.harvest_interval_secs;

        let next_compound_at = if last_harvest > 0 {
            last_harvest + config.harvest_interval_secs
        } else {
            now
        };

        let estimated_gas = Self::estimate_gas_cost(&env, &config) as u64;

        CompoundSchedule {
            can_compound,
            next_compound_at,
            estimated_gas_stroops: estimated_gas,
        }
    }

    pub fn get_apy_snapshot(env: Env) -> ApySnapshot {
        let apy_base: i128 = env
            .storage()
            .instance()
            .get(&DataKey::ApyBase)
            .unwrap_or(0);
        let apy_compounded: i128 = env
            .storage()
            .instance()
            .get(&DataKey::ApyCompounded)
            .unwrap_or(0);
        let tracked_since: u64 = env
            .storage()
            .instance()
            .get(&DataKey::ApyTrackedSince)
            .unwrap_or(0);
        let compound_count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::CompoundCount)
            .unwrap_or(0);

        let apy_boost_bps = if apy_base > 0 && apy_compounded > apy_base {
            apy_compounded
                .checked_sub(apy_base)
                .unwrap_or(0)
        } else {
            0
        };

        ApySnapshot {
            apy_base,
            apy_compounded,
            apy_boost_bps,
            tracked_since,
            compound_count,
        }
    }

    fn update_apy_tracking(env: &Env, total_assets_before: i128, total_assets_after: i128, now: u64) {
        if total_assets_before <= 0 {
            return;
        }

        let growth = total_assets_after
            .checked_sub(total_assets_before)
            .unwrap_or(0);

        if growth <= 0 {
            return;
        }

        let growth_rate_bps = growth
            .checked_mul(BPS_DENOMINATOR)
            .unwrap_or(0)
            .checked_div(total_assets_before)
            .unwrap_or(0);

        let config: VaultConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .unwrap_or(VaultConfig {
                performance_fee_bps: 0,
                management_fee_bps: 0,
                harvest_interval_secs: 86400,
                slippage_tolerance_bps: 100,
                deposit_paused: false,
                withdraw_paused: false,
                active: true,
            });

        let compounds_per_year = if config.harvest_interval_secs > 0 {
            (DAYS_PER_YEAR as u64)
                .checked_mul(86400)
                .unwrap_or(31_536_000)
                .checked_div(config.harvest_interval_secs)
                .unwrap_or(365) as i128
        } else {
            365
        };

        let apy_base = growth_rate_bps
            .checked_mul(compounds_per_year)
            .unwrap_or(0);

        let compound_freq: u32 = env
            .storage()
            .instance()
            .get(&DataKey::CompoundFrequency)
            .unwrap_or(1);

        let rate_per_period = growth_rate_bps
            .checked_div(compound_freq as i128)
            .unwrap_or(0);
        let one_bps = BPS_DENOMINATOR;

        let compounded_growth = if rate_per_period > 0 {
            let mut result = one_bps;
            let mut i = 0u32;
            while i < compound_freq {
                result = result
                    .checked_mul(one_bps + rate_per_period)
                    .unwrap_or(result)
                    .checked_div(one_bps)
                    .unwrap_or(result);
                i += 1;
            }
            result
                .checked_sub(one_bps)
                .unwrap_or(0)
        } else {
            0
        };

        let apy_compounded = apy_base + compounded_growth;

        env.storage()
            .instance()
            .set(&DataKey::ApyBase, &apy_base);
        env.storage()
            .instance()
            .set(&DataKey::ApyCompounded, &apy_compounded);
        env.storage()
            .instance()
            .set(&DataKey::CompoundFrequency, &(compounds_per_year as u32));

        ApyUpdatedEvent {
            apy_base,
            apy_compounded,
            apy_boost_bps: apy_compounded.checked_sub(apy_base).unwrap_or(0),
            timestamp: now,
        }
        .publish(env);
    }

    pub fn preview_deposit(env: Env, amount: i128) -> Result<i128, VaultError> {
        if amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }

        let total_assets: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAssets)
            .unwrap_or(0);
        let total_shares: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0);

        if total_shares == 0 || total_assets == 0 {
            return Ok(amount);
        }

        let shares = amount
            .checked_mul(total_shares)
            .ok_or(VaultError::Overflow)?
            .checked_div(total_assets)
            .ok_or(VaultError::Overflow)?;

        Ok(shares)
    }

    pub fn preview_withdraw(env: Env, shares: i128) -> Result<i128, VaultError> {
        if shares <= 0 {
            return Err(VaultError::InvalidAmount);
        }

        let total_assets: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAssets)
            .unwrap_or(0);
        let total_shares: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0);

        if total_shares == 0 {
            return Ok(0);
        }

        let assets = shares
            .checked_mul(total_assets)
            .ok_or(VaultError::Overflow)?
            .checked_div(total_shares)
            .ok_or(VaultError::Overflow)?;

        Ok(assets)
    }

    pub fn get_vault_snapshot(env: Env) -> VaultSnapshot {
        let total_assets: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAssets)
            .unwrap_or(0);
        let total_shares: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0);
        let last_harvested_at: u64 = env
            .storage()
            .instance()
            .get(&DataKey::LastHarvestedAt)
            .unwrap_or(0);
        let accrued_mgmt_fees: i128 = env
            .storage()
            .instance()
            .get(&DataKey::AccruedManagementFees)
            .unwrap_or(0);
        let accrued_perf_fees: i128 = env
            .storage()
            .instance()
            .get(&DataKey::AccruedPerformanceFees)
            .unwrap_or(0);

        let share_price = if total_shares > 0 {
            total_assets
                .checked_mul(SHARE_PRECISION)
                .unwrap_or(SHARE_PRECISION)
                .checked_div(total_shares)
                .unwrap_or(SHARE_PRECISION)
        } else {
            SHARE_PRECISION
        };

        VaultSnapshot {
            total_assets,
            total_shares,
            share_price,
            last_harvested_at,
            accrued_management_fees: accrued_mgmt_fees,
            accrued_performance_fees: accrued_perf_fees,
        }
    }

    pub fn get_share_price(env: Env) -> i128 {
        let total_assets: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAssets)
            .unwrap_or(0);
        let total_shares: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0);

        if total_shares == 0 {
            return SHARE_PRECISION;
        }

        total_assets
            .checked_mul(SHARE_PRECISION)
            .unwrap_or(SHARE_PRECISION)
            .checked_div(total_shares)
            .unwrap_or(SHARE_PRECISION)
    }

    pub fn get_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::Admin)
    }

    fn get_share_token(env: &Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::ShareToken)
            .unwrap()
    }

    fn get_share_balance(env: &Env, user: &Address) -> i128 {
        let share_token: Address = env
            .storage()
            .instance()
            .get(&DataKey::ShareToken)
            .unwrap();
        let client = soroban_sdk::token::Client::new(env, &share_token);
        client.balance(user)
    }
}

#[cfg(test)]
mod test;
