#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, symbol_short, Address, Bytes, Env, Symbol, Vec};

#[derive(Clone)]
#[contracttype]
pub struct PoolConfig {
    pub asset: Address,
    pub oracle: Address,
    pub ltv_bps: u32,
    pub liquidation_threshold_bps: u32,
    pub interest_model: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct Pool {
    pub address: Address,
    pub config: PoolConfig,
    pub created_at: u64,
    pub created_by: Address,
    pub tvl: i128,
    pub status: u32,
    pub total_borrows: i128,
    pub total_defaults: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct DeployerProfile {
    pub address: Address,
    pub pool_count: u32,
    pub total_tvl: i128,
    pub total_defaults: u32,
    pub total_borrows: i128,
    pub flagged: bool,
    pub reputation_score: u32,
    pub reputation_tier: u32,
    pub bond_amount: i128,
}

#[contract]
pub struct PoolFactory;

#[contractimpl]
impl PoolFactory {
    pub fn initialize(env: Env, admin: Address) {
        admin.require_auth();

        env.storage()
            .instance()
            .set(&Symbol::new(&env, "admin"), &admin);

        env.storage()
            .instance()
            .set(&Symbol::new(&env, "pool_count"), &0u64);
    }

    pub fn create_pool(
        env: Env,
        asset: Address,
        oracle: Address,
        ltv_bps: u32,
        liquidation_threshold_bps: u32,
        interest_model: Address,
        bond_amount: i128,
    ) -> Address {
        let caller = env.current_contract_address();

        if ltv_bps > 10000 || liquidation_threshold_bps > 10000 {
            panic!("Invalid LTV or liquidation threshold");
        }
        if ltv_bps > liquidation_threshold_bps {
            panic!("LTV must be less than or equal to liquidation threshold");
        }
        if bond_amount < 1_000_000_000 {
            panic!("Bond too low, minimum 1000 units required");
        }

        let config = PoolConfig {
            asset,
            oracle,
            ltv_bps,
            liquidation_threshold_bps,
            interest_model,
        };

        let pool_count: u64 = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "pool_count"))
            .unwrap_or(0);

        let pool_index = pool_count + 1;

        let pool_address = Address::from_contract_id(&env.contract_id());

        let pool = Pool {
            address: pool_address.clone(),
            config: config.clone(),
            created_at: env.ledger().timestamp(),
            created_by: caller.clone(),
            tvl: 0,
            status: 0,
            total_borrows: 0,
            total_defaults: 0,
        };

        let pools_key = Symbol::new(&env, "pools");
        let mut pools: Vec<Pool> = env
            .storage()
            .instance()
            .get(&pools_key)
            .unwrap_or_else(|| Vec::new(&env));

        pools.push_back(pool);

        env.storage().instance().set(&pools_key, &pools);

        env.storage()
            .instance()
            .set(&Symbol::new(&env, "pool_count"), &pool_index);

        let mut profile: DeployerProfile = env.storage().persistent()
            .get(&DataKey::Deployer(caller.clone()))
            .unwrap_or(DeployerProfile {
                address: caller.clone(),
                pool_count: 0,
                total_tvl: 0,
                total_defaults: 0,
                total_borrows: 0,
                flagged: false,
                reputation_score: 0,
                reputation_tier: 0,
                bond_amount: 0,
            });

        profile.pool_count += 1;
        profile.bond_amount += bond_amount;
        env.storage().persistent().set(&DataKey::Deployer(caller), &profile);

        env.events()
            .publish(
                (symbol_short!("pool_created"),),
                (pool_address.clone(), caller, ltv_bps),
            );

        pool_address
    }

    pub fn update_pool_stats(env: Env, pool_index: u32, tvl: i128, total_borrows: i128, defaults: u32) {
        let admin: Address = env.storage().instance()
            .get(&Symbol::new(&env, "admin"))
            .expect("Admin not set");
        admin.require_auth();

        let pools_key = Symbol::new(&env, "pools");
        let mut pools: Vec<Pool> = env.storage().instance()
            .get(&pools_key)
            .unwrap_or_else(|| Vec::new(&env));

        if (pool_index as usize) < pools.len() {
            let mut pool = pools.get(pool_index as usize).unwrap();
            pool.tvl = tvl;
            pool.total_borrows = total_borrows;
            pool.total_defaults = defaults;
            pools.set(pool_index as usize, pool);
            env.storage().instance().set(&pools_key, &pools);
        }
    }

    pub fn flag_pool(env: Env, admin: Address, pool_index: u32) {
        admin.require_auth();
        let pools_key = Symbol::new(&env, "pools");
        let mut pools: Vec<Pool> = env.storage().instance()
            .get(&pools_key)
            .unwrap_or_else(|| Vec::new(&env));

        if (pool_index as usize) < pools.len() {
            let mut pool = pools.get(pool_index as usize).unwrap();
            pool.status = 2;
            pools.set(pool_index as usize, pool);
            env.storage().instance().set(&pools_key, &pools);
        }
    }

    pub fn flag_deployer(env: Env, admin: Address, deployer: Address) {
        admin.require_auth();
        let mut profile: DeployerProfile = env.storage().persistent()
            .get(&DataKey::Deployer(deployer.clone()))
            .expect("deployer not found");
        profile.flagged = true;
        env.storage().persistent().set(&DataKey::Deployer(deployer), &profile);
    }

    pub fn get_deployer_profile(env: Env, deployer: Address) -> Option<DeployerProfile> {
        env.storage().persistent().get(&DataKey::Deployer(deployer))
    }

    pub fn get_pool_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&Symbol::new(&env, "pool_count"))
            .unwrap_or(0)
    }

    pub fn get_pools(env: Env) -> Vec<Pool> {
        env.storage()
            .instance()
            .get(&Symbol::new(&env, "pools"))
            .unwrap_or_else(|| Vec::new(&env))
    }

    pub fn get_pool_by_index(env: Env, index: u32) -> Option<Pool> {
        let pools: Vec<Pool> = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "pools"))
            .unwrap_or_else(|| Vec::new(&env));

        if (index as usize) < pools.len() {
            Some(pools.get(index as usize).unwrap())
        } else {
            None
        }
    }

    pub fn update_pool_config(env: Env, pool_index: u32, config: PoolConfig) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "admin"))
            .expect("Admin not set");

        admin.require_auth();

        if config.ltv_bps > 10000 || config.liquidation_threshold_bps > 10000 {
            panic!("Invalid LTV or liquidation threshold");
        }

        let pools_key = Symbol::new(&env, "pools");
        let mut pools: Vec<Pool> = env
            .storage()
            .instance()
            .get(&pools_key)
            .unwrap_or_else(|| Vec::new(&env));

        if (pool_index as usize) < pools.len() {
            let mut pool = pools.get(pool_index as usize).unwrap();
            pool.config = config;
            pools.set(pool_index as usize, pool);
            env.storage().instance().set(&pools_key, &pools);
        }
    }
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Deployer(Address),
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::testutils::{Address as _, Env};

    #[test]
    fn test_initialize() {
        let env = Env::default();
        let contract = PoolFactoryClient::new(&env, &env.register_contract(None, PoolFactory));
        let admin = Address::random(&env);

        contract.initialize(&admin);

        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "admin"))
            .unwrap();

        assert_eq!(stored_admin, admin);
    }

    #[test]
    fn test_create_pool() {
        let env = Env::default();
        let contract = PoolFactoryClient::new(&env, &env.register_contract(None, PoolFactory));
        let admin = Address::random(&env);
        let asset = Address::random(&env);
        let oracle = Address::random(&env);
        let interest_model = Address::random(&env);

        contract.initialize(&admin);

        let _pool = contract.create_pool(&asset, &oracle, &5000, &7500, &interest_model, &1_000_000_000);

        let count = contract.get_pool_count();
        assert_eq!(count, 1);
    }
}
