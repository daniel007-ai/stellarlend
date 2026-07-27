#![no_std]
use soroban_sdk::{contract, contractimpl, contracttype, token, Address, Env, Vec};

use stellarlend_dutch_auction::LiquidationAuctionConfig;
use stellarlend_lending_types::Position;

const BPS_BASE: i128 = 10_000;

#[contracttype]
#[derive(Clone, Debug)]
pub struct LiquidationAuction {
    pub auction_id: u64,
    pub pool: Address,
    pub borrower: Address,
    pub collateral_asset: Address,
    pub debt_asset: Address,
    pub collateral_amount: i128,
    pub debt_amount: i128,
    pub oracle_price: i128,
    pub start_price: i128,
    pub current_price: i128,
    pub start_time: u64,
    pub end_time: u64,
    pub status: u32,
    pub highest_bidder: Option<Address>,
    pub highest_bid_amount: Option<i128>,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Config(Address),
    LiquidationCount,
    Liquidation(u64),
    PoolLiquidations(Address),
    ActiveCount,
}

#[contract]
pub struct LiquidationIntegration;

#[contractimpl]
impl LiquidationIntegration {
    pub fn initialize(env: Env, admin: Address) {
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::LiquidationCount, &0u64);
        env.storage().instance().set(&DataKey::ActiveCount, &0u32);
    }

    pub fn set_pool_config(env: Env, admin: Address, pool: Address, config: LiquidationAuctionConfig) {
        admin.require_auth();
        env.storage().persistent().set(&DataKey::Config(pool), &config);
    }

    pub fn from_liquidation(
        env: Env,
        pool: Address,
        borrower: Address,
        position: Position,
        collateral_asset: Address,
        debt_asset: Address,
        oracle_price: i128,
    ) -> u64 {
        pool.require_auth();

        assert!(position.collateral_amount > 0, "no collateral");
        assert!(position.debt_amount > 0, "no debt");
        assert!(oracle_price > 0, "invalid price");

        Self::create_liquidation_auction(
            env,
            pool,
            borrower,
            collateral_asset,
            debt_asset,
            position.collateral_amount,
            position.debt_amount,
            oracle_price,
        )
    }

    pub fn create_liquidation_auction(
        env: Env,
        pool: Address,
        borrower: Address,
        collateral_asset: Address,
        debt_asset: Address,
        collateral_amount: i128,
        debt_amount: i128,
        oracle_price: i128,
    ) -> u64 {
        pool.require_auth();

        let config: LiquidationAuctionConfig = env.storage()
            .persistent()
            .get(&DataKey::Config(pool.clone()))
            .expect("pool not configured");

        let count: u64 = env.storage().instance().get(&DataKey::LiquidationCount).unwrap_or(0);
        let auction_id = count + 1;
        let now = env.ledger().timestamp();

        let start_price = oracle_price;
        let end_time = now + config.default_duration_secs;

        let auction = LiquidationAuction {
            auction_id,
            pool: pool.clone(),
            borrower: borrower.clone(),
            collateral_asset: collateral_asset.clone(),
            debt_asset: debt_asset.clone(),
            collateral_amount,
            debt_amount,
            oracle_price,
            start_price,
            current_price: start_price,
            start_time: now,
            end_time,
            status: 0,
            highest_bidder: None,
            highest_bid_amount: None,
        };

        env.storage().persistent().set(&DataKey::Liquidation(auction_id), &auction);
        env.storage().instance().set(&DataKey::LiquidationCount, &auction_id);

        let mut pool_liquidations: Vec<u64> = env.storage()
            .persistent()
            .get(&DataKey::PoolLiquidations(pool.clone()))
            .unwrap_or_else(|| Vec::new(&env));
        pool_liquidations.push_back(auction_id);
        env.storage().persistent().set(&DataKey::PoolLiquidations(pool), &pool_liquidations);

        let mut active: u32 = env.storage().instance().get(&DataKey::ActiveCount).unwrap_or(0);
        env.storage().instance().set(&DataKey::ActiveCount, &(active + 1));

        env.events().publish(
            (soroban_sdk::symbol_short!("LiqCreated"), auction_id),
            (&pool, &borrower, collateral_amount, debt_amount, oracle_price),
        );

        auction_id
    }

    pub fn get_current_price(env: Env, auction_id: u64) -> i128 {
        let auction: LiquidationAuction = env.storage()
            .persistent()
            .get(&DataKey::Liquidation(auction_id))
            .expect("auction not found");

        if auction.status != 0 {
            return auction.current_price;
        }

        let now = env.ledger().timestamp();
        if now >= auction.end_time {
            return (auction.oracle_price * 7000) / BPS_BASE;
        }

        let elapsed = now - auction.start_time;
        let total_duration = auction.end_time - auction.start_time;
        if total_duration == 0 {
            return auction.start_price;
        }

        let min_price = (auction.oracle_price * 7000) / BPS_BASE;
        let price_range = auction.start_price - min_price;
        let price_drop = (price_range * (elapsed as i128)) / (total_duration as i128);

        auction.start_price - price_drop
    }

    pub fn place_bid(env: Env, auction_id: u64, bidder: Address, repay_amount: i128) -> i128 {
        bidder.require_auth();

        let mut auction: LiquidationAuction = env.storage()
            .persistent()
            .get(&DataKey::Liquidation(auction_id))
            .expect("auction not found");

        assert_eq!(auction.status, 0, "auction not active");
        assert!(env.ledger().timestamp() < auction.end_time, "auction ended");
        assert!(repay_amount > 0, "invalid amount");
        assert!(repay_amount <= auction.debt_amount, "exceeds debt");

        let current_price = Self::get_current_price(env.clone(), auction_id);
        let collateral_ratio = (auction.collateral_amount * BPS_BASE) / auction.debt_amount;
        let collateral_to_transfer = (repay_amount * collateral_ratio) / BPS_BASE;

        let debt_client = token::Client::new(&env, &auction.debt_asset);
        debt_client.transfer(&bidder, &auction.pool, &repay_amount);

        let collateral_client = token::Client::new(&env, &auction.collateral_asset);
        collateral_client.transfer(&env.current_contract_address(), &bidder, &collateral_to_transfer);

        auction.highest_bidder = Some(bidder.clone());
        auction.highest_bid_amount = Some(repay_amount);
        auction.current_price = current_price;
        auction.status = 1;

        env.storage().persistent().set(&DataKey::Liquidation(auction_id), &auction);

        let mut active: u32 = env.storage().instance().get(&DataKey::ActiveCount).unwrap_or(0);
        if active > 0 { env.storage().instance().set(&DataKey::ActiveCount, &(active - 1)); }

        env.events().publish(
            (soroban_sdk::symbol_short!("BidPlaced"), auction_id),
            (&bidder, repay_amount, collateral_to_transfer, current_price),
        );

        collateral_to_transfer
    }

    pub fn expire_auction(env: Env, auction_id: u64) {
        let mut auction: LiquidationAuction = env.storage()
            .persistent()
            .get(&DataKey::Liquidation(auction_id))
            .expect("auction not found");

        assert_eq!(auction.status, 0, "auction not active");
        assert!(env.ledger().timestamp() >= auction.end_time, "auction not yet ended");

        let new_duration = (auction.end_time - auction.start_time) * 2;
        auction.end_time = auction.start_time + new_duration;
        auction.current_price = (auction.oracle_price * 5000) / BPS_BASE;

        env.storage().persistent().set(&DataKey::Liquidation(auction_id), &auction);

        env.events().publish(
            (soroban_sdk::symbol_short!("AucExpired"), auction_id),
            (auction.current_price, new_duration),
        );
    }

    pub fn get_auction(env: Env, auction_id: u64) -> LiquidationAuction {
        env.storage().persistent().get(&DataKey::Liquidation(auction_id)).expect("not found")
    }

    pub fn get_active_liquidations(env: Env) -> Vec<LiquidationAuction> {
        let count: u64 = env.storage().instance().get(&DataKey::LiquidationCount).unwrap_or(0);
        let mut active = Vec::new(&env);
        for i in 1u64..=count {
            let a: LiquidationAuction = env.storage().persistent().get(&DataKey::Liquidation(i)).unwrap();
            if a.status == 0 {
                active.push_back(a);
            }
        }
        active
    }

    pub fn get_pool_config(env: Env, pool: Address) -> Option<LiquidationAuctionConfig> {
        env.storage().persistent().get(&DataKey::Config(pool))
    }

    pub fn get_pool_liquidations(env: Env, pool: Address) -> Vec<LiquidationAuction> {
        let ids: Vec<u64> = env.storage()
            .persistent()
            .get(&DataKey::PoolLiquidations(pool))
            .unwrap_or_else(|| Vec::new(&env));
        let mut auctions = Vec::new(&env);
        for i in 0..ids.len() {
            let a: LiquidationAuction = env.storage().persistent().get(&DataKey::Liquidation(ids.get(i).unwrap())).unwrap();
            auctions.push_back(a);
        }
        auctions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::testutils::{Address as _, Ledger as _};
    use soroban_sdk::Env;

    fn setup() -> (Env, LiquidationIntegrationClient<'static>, Address, Address, LiquidationAuctionConfig) {
        let env = Env::default();
        let admin = Address::generate(&env);
        let pool = Address::generate(&env);

        let contract_id = env.register(LiquidationIntegration, ());
        let client = LiquidationIntegrationClient::new(&env, &contract_id);
        client.initialize(&admin);

        let config = LiquidationAuctionConfig {
            pool: pool.clone(),
            default_duration_secs: 3600,
            default_min_price_bps: 7000,
            default_discount_floor_bps: 3000,
            max_parallel_auctions: 5,
        };

        (env, client, admin, pool, config)
    }

    #[test]
    fn test_initialize() {
        let (env, _client, admin, _pool, _config) = setup();
        let stored: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        assert_eq!(stored, admin);
    }

    #[test]
    fn test_set_pool_config() {
        let (_env, client, admin, pool, config) = setup();
        client.set_pool_config(&admin, &pool, &config);
        let stored: LiquidationAuctionConfig = client.get_pool_config(&pool).unwrap();
        assert_eq!(stored.default_duration_secs, 3600);
    }

    #[test]
    fn test_create_liquidation_auction() {
        let (env, client, admin, pool, config) = setup();
        env.mock_all_auths();
        client.set_pool_config(&admin, &pool, &config);

        let borrower = Address::generate(&env);
        let coll_asset = Address::generate(&env);
        let debt_asset = Address::generate(&env);

        let id = client.create_liquidation_auction(
            &pool, &borrower, &coll_asset, &debt_asset,
            &1_000_000_000, &500_000_000, &20_000,
        );
        assert_eq!(id, 1);
    }

    #[test]
    fn test_from_liquidation() {
        let (env, client, admin, pool, config) = setup();
        env.mock_all_auths();
        client.set_pool_config(&admin, &pool, &config);

        let borrower = Address::generate(&env);
        let coll_asset = Address::generate(&env);
        let debt_asset = Address::generate(&env);
        let position = Position {
            collateral_amount: 2_000_000_000,
            debt_amount: 1_000_000_000,
            last_updated: 0,
        };

        let id = client.from_liquidation(
            &pool, &borrower, &position, &coll_asset, &debt_asset, &20_000,
        );
        assert_eq!(id, 1);
        let auction = client.get_auction(&id);
        assert_eq!(auction.collateral_amount, 2_000_000_000);
    }

    #[test]
    fn test_get_current_price() {
        let (env, client, admin, pool, config) = setup();
        env.mock_all_auths();
        client.set_pool_config(&admin, &pool, &config);

        let borrower = Address::generate(&env);
        let coll_asset = Address::generate(&env);
        let debt_asset = Address::generate(&env);

        let id = client.create_liquidation_auction(
            &pool, &borrower, &coll_asset, &debt_asset,
            &1_000_000_000, &500_000_000, &20_000,
        );

        let price = client.get_current_price(&id);
        assert_eq!(price, 20_000);
    }

    #[test]
    fn test_get_active_liquidations_empty() {
        let (_env, client, _admin, _pool, _config) = setup();
        let active = client.get_active_liquidations();
        assert_eq!(active.len(), 0);
    }
}
