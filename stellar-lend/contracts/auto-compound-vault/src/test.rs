#![cfg(test)]
use crate::{
    AutoCompoundVault, AutoCompoundVaultClient, CompoundSchedule, PoolApy, VaultConfig, VaultError,
    YieldStrategy,
};
use soroban_sdk::{testutils::Address as _, vec, Address, Env, Vec};

fn setup() -> (Env, Address, Address, AutoCompoundVaultClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let share_token = Address::generate(&env);
    let underlying = Address::generate(&env);
    let reward = Address::generate(&env);
    let contract_id = env.register(AutoCompoundVault, ());
    let client = AutoCompoundVaultClient::new(&env, &contract_id);

    let config = VaultConfig {
        performance_fee_bps: 1_000,
        management_fee_bps: 200,
        harvest_interval_secs: 3600,
        slippage_tolerance_bps: 100,
        deposit_paused: false,
        withdraw_paused: false,
        active: true,
    };

    client.initialize(&admin, &share_token, &underlying, &reward, &config);
    (env, admin, share_token, client)
}

#[test]
fn test_initialize() {
    let (_env, _admin, _share_token, client) = setup();
    let config = client.get_config();
    assert_eq!(config.performance_fee_bps, 1_000);
    assert_eq!(config.management_fee_bps, 200);
    assert!(!config.deposit_paused);
    assert!(!config.withdraw_paused);
    assert!(config.active);

    let strategy = client.get_yield_strategy();
    assert_eq!(strategy, YieldStrategy::Moderate);
}

#[test]
fn test_preview_deposit_empty_vault() {
    let (_env, _admin, _share_token, client) = setup();
    let shares = client.preview_deposit(&1000);
    assert_eq!(shares, 1000);
}

#[test]
fn test_preview_withdraw_empty_vault() {
    let (_env, _admin, _share_token, client) = setup();
    let assets = client.preview_withdraw(&1000);
    assert_eq!(assets, 0);
}

#[test]
fn test_get_share_price_initial() {
    let (_env, _admin, _share_token, client) = setup();
    let price = client.get_share_price();
    assert_eq!(price, 1_000_000_000);
}

#[test]
fn test_get_vault_snapshot() {
    let (_env, _admin, _share_token, client) = setup();
    let snapshot = client.get_vault_snapshot();
    assert_eq!(snapshot.total_assets, 0);
    assert_eq!(snapshot.total_shares, 0);
    assert_eq!(snapshot.share_price, 1_000_000_000);
    assert_eq!(snapshot.accrued_management_fees, 0);
    assert_eq!(snapshot.accrued_performance_fees, 0);
}

#[test]
fn test_deposit_paused() {
    let (_env, admin, _share_token, client) = setup();
    let user = Address::generate(&_env);

    let paused_config = VaultConfig {
        deposit_paused: true,
        ..client.get_config()
    };
    client.set_config(&admin, &paused_config);

    let result = client.try_deposit(&user, &1000, &0);
    assert_eq!(result, Err(Ok(VaultError::DepositPaused)));
}

#[test]
fn test_withdraw_paused() {
    let (_env, admin, _share_token, client) = setup();
    let user = Address::generate(&_env);

    let paused_config = VaultConfig {
        withdraw_paused: true,
        ..client.get_config()
    };
    client.set_config(&admin, &paused_config);

    let result = client.try_withdraw(&user, &100, &0);
    assert_eq!(result, Err(Ok(VaultError::WithdrawPaused)));
}

#[test]
fn test_harvest_interval_not_met() {
    let (_env, _admin, _share_token, client) = setup();
    let caller = Address::generate(&_env);

    let result = client.try_harvest(&caller, &0);
    assert!(result.is_ok());
}

#[test]
fn test_preview_deposit_invalid() {
    let (_env, _admin, _share_token, client) = setup();
    let result = client.try_preview_deposit(&0);
    assert_eq!(result, Err(Ok(VaultError::InvalidAmount)));
}

#[test]
fn test_preview_withdraw_invalid() {
    let (_env, _admin, _share_token, client) = setup();
    let result = client.try_preview_withdraw(&0);
    assert_eq!(result, Err(Ok(VaultError::InvalidAmount)));
}

#[test]
fn test_invalid_config_fees() {
    let (_env, admin, _share_token, client) = setup();
    let bad_config = VaultConfig {
        performance_fee_bps: 5_000,
        ..client.get_config()
    };
    let result = client.try_set_config(&admin, &bad_config);
    assert_eq!(result, Err(Ok(VaultError::PerformanceFeeExceedsMax)));
}

#[test]
fn test_set_yield_strategy() {
    let (_env, admin, _share_token, client) = setup();

    client.set_yield_strategy(&admin, &YieldStrategy::Conservative);
    let strategy = client.get_yield_strategy();
    assert_eq!(strategy, YieldStrategy::Conservative);

    client.set_yield_strategy(&admin, &YieldStrategy::Aggressive);
    let strategy = client.get_yield_strategy();
    assert_eq!(strategy, YieldStrategy::Aggressive);

    client.set_yield_strategy(&admin, &YieldStrategy::Moderate);
    let strategy = client.get_yield_strategy();
    assert_eq!(strategy, YieldStrategy::Moderate);
}

#[test]
fn test_set_yield_strategy_unauthorized() {
    let (env, _admin, _share_token, client) = setup();
    env.mock_all_auths_allowing_non_root_auth();
    let hacker = Address::generate(&env);

    let result = client.try_set_yield_strategy(&hacker, &YieldStrategy::Conservative);
    assert_eq!(result, Err(Ok(VaultError::Unauthorized)));
}

#[test]
fn test_set_pool_apys() {
    let (env, admin, _share_token, client) = setup();
    let pool1 = Address::generate(&env);
    let pool2 = Address::generate(&env);
    let pool3 = Address::generate(&env);

    let pool_apys: Vec<PoolApy> = vec![
        &env,
        PoolApy {
            pool: pool1.clone(),
            apy_bps: 500,
            risk_score: 100,
        },
        PoolApy {
            pool: pool2.clone(),
            apy_bps: 800,
            risk_score: 300,
        },
        PoolApy {
            pool: pool3.clone(),
            apy_bps: 1200,
            risk_score: 700,
        },
    ];

    client.set_pool_apys(&admin, &pool_apys);
    let stored = client.get_pool_apys();
    assert_eq!(stored.len(), 3);
    assert_eq!(stored.get(0).unwrap().apy_bps, 500);
    assert_eq!(stored.get(2).unwrap().apy_bps, 1200);
}

#[test]
fn test_select_best_pool_conservative() {
    let (env, admin, _share_token, client) = setup();
    let pool1 = Address::generate(&env);
    let pool2 = Address::generate(&env);
    let pool3 = Address::generate(&env);

    let pool_apys: Vec<PoolApy> = vec![
        &env,
        PoolApy {
            pool: pool1.clone(),
            apy_bps: 1000,
            risk_score: 700,
        },
        PoolApy {
            pool: pool2.clone(),
            apy_bps: 500,
            risk_score: 100,
        },
        PoolApy {
            pool: pool3.clone(),
            apy_bps: 300,
            risk_score: 50,
        },
    ];

    client.set_pool_apys(&admin, &pool_apys);
    client.set_yield_strategy(&admin, &YieldStrategy::Conservative);

    let result = client.select_best_pool();
    assert_eq!(result, pool2);
}

#[test]
fn test_select_best_pool_aggressive() {
    let (env, admin, _share_token, client) = setup();
    let pool1 = Address::generate(&env);
    let pool2 = Address::generate(&env);
    let pool3 = Address::generate(&env);

    let pool_apys: Vec<PoolApy> = vec![
        &env,
        PoolApy {
            pool: pool1.clone(),
            apy_bps: 1000,
            risk_score: 700,
        },
        PoolApy {
            pool: pool2.clone(),
            apy_bps: 500,
            risk_score: 100,
        },
        PoolApy {
            pool: pool3.clone(),
            apy_bps: 1500,
            risk_score: 900,
        },
    ];

    client.set_pool_apys(&admin, &pool_apys);
    client.set_yield_strategy(&admin, &YieldStrategy::Aggressive);

    let result = client.select_best_pool();
    assert_eq!(result, pool3);
}

#[test]
fn test_compound_schedule_initial() {
    let (env, _admin, _share_token, client) = setup();
    let schedule = client.get_compound_schedule();
    assert!(schedule.can_compound);
    assert!(schedule.estimated_gas_stroops > 0);
}

#[test]
fn test_apy_snapshot_initial() {
    let (_env, _admin, _share_token, client) = setup();
    let snapshot = client.get_apy_snapshot();
    assert_eq!(snapshot.apy_base, 0);
    assert_eq!(snapshot.apy_compounded, 0);
    assert_eq!(snapshot.apy_boost_bps, 0);
    assert_eq!(snapshot.compound_count, 0);
}

#[test]
fn test_deposit_and_withdraw() {
    let (_env, _admin, _share_token, client) = setup();
    let user = Address::generate(&_env);

    let shares = client.deposit(&user, &1000, &0);
    assert_eq!(shares, 1000);

    let price = client.get_share_price();
    assert_eq!(price, 1_000_000_000);

    let assets = client.withdraw(&user, &500, &0);
    assert_eq!(assets, 500);
}

#[test]
fn test_deposit_min_shares_slippage() {
    let (_env, _admin, _share_token, client) = setup();
    let user = Address::generate(&_env);

    let result = client.try_deposit(&user, &1000, &1001);
    assert_eq!(result, Err(Ok(VaultError::SlippageExceeded)));
}

#[test]
fn test_withdraw_excessive_shares() {
    let (_env, _admin, _share_token, client) = setup();
    let user = Address::generate(&_env);

    let result = client.try_withdraw(&user, &1, &0);
    assert_eq!(result, Err(Ok(VaultError::InsufficientShares)));
}

#[test]
fn test_harvest_with_rewards() {
    let (_env, _admin, _share_token, client) = setup();
    let user = Address::generate(&_env);
    let caller = Address::generate(&_env);

    client.deposit(&user, &1_000_000, &0);

    let rewards = client.harvest(&caller, &0);
    assert!(rewards > 0);

    let snapshot = client.get_vault_snapshot();
    assert!(snapshot.total_assets > 1_000_000);
}

#[test]
fn test_auto_compound_no_pools() {
    let (_env, _admin, _share_token, client) = setup();
    let caller = Address::generate(&_env);

    let result = client.try_auto_compound(&caller, &0);
    assert_eq!(result, Err(Ok(VaultError::NoPoolsAvailable)));
}

#[test]
fn test_auto_compound_with_pools() {
    let (env, admin, _share_token, client) = setup();
    let user = Address::generate(&_env);
    let caller = Address::generate(&_env);
    let pool = Address::generate(&_env);

    let pool_apys: Vec<PoolApy> = vec![
        &env,
        PoolApy {
            pool: pool.clone(),
            apy_bps: 800,
            risk_score: 300,
        },
    ];

    client.set_pool_apys(&admin, &pool_apys);
    client.deposit(&user, &10_000_000, &0);

    let rewards = client.auto_compound(&caller, &0);
    assert!(rewards > 0);
}

#[test]
fn test_get_yield_router_not_set() {
    let (_env, _admin, _share_token, client) = setup();
    let router = client.get_yield_router();
    assert!(router.is_none());
}

#[test]
fn test_set_yield_router() {
    let (env, admin, _share_token, client) = setup();
    let router = Address::generate(&env);

    client.set_yield_router(&admin, &router);
    let stored = client.get_yield_router();
    assert_eq!(stored.unwrap(), router);
}

#[test]
fn test_estimate_optimal_interval() {
    let (_env, _admin, _share_token, client) = setup();
    let interval = client.estimate_optimal_interval();
    assert!(interval >= 3600);
    assert!(interval <= 604800);
}
