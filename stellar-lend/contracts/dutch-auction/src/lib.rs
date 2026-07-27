#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, token, Address, Env, Vec};

const BPS_BASE: i128 = 10_000;

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum AuctionStatus {
    Active,
    Settled,
    Expired,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct AuctionConfig {
    pub pool: Address,
    pub collateral_asset: Address,
    pub debt_asset: Address,
    pub collateral_amount: i128,
    pub debt_amount: i128,
    pub oracle_price: i128,
    pub duration_secs: u64,
    pub min_price_bps: i128,
    pub discount_floor_bps: i128,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct LiquidationAuctionConfig {
    pub pool: Address,
    pub default_duration_secs: u64,
    pub default_min_price_bps: i128,
    pub default_discount_floor_bps: i128,
    pub max_parallel_auctions: u32,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct Auction {
    pub id: u64,
    pub config: AuctionConfig,
    pub start_price: i128,
    pub current_price: i128,
    pub start_time: u64,
    pub end_time: u64,
    pub status: AuctionStatus,
    pub borrower: Address,
    pub highest_bidder: Option<Address>,
    pub highest_bid_amount: Option<i128>,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct AuctionBid {
    pub auction_id: u64,
    pub bidder: Address,
    pub amount: i128,
    pub collateral_received: i128,
    pub timestamp: u64,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct AuctionAnalytics {
    pub total_auctions: u64,
    pub settled_auctions: u64,
    pub avg_premium_bps: i128,
    pub avg_time_to_fill_secs: u64,
    pub total_collateral_liquidated: i128,
}

#[derive(Clone)]
#[contracttype]
enum DataKey {
    Admin,
    AuctionCount,
    Auction(u64),
    AuctionBid(u64),
    TotalPremiumBps,
    TotalTimeToFill,
    TotalCollateralLiquidated,
    PoolConfig(Address),
    PoolLiquidations(Address),
    ActiveCount,
}

#[contract]
pub struct DutchAuctionContract;

#[contractimpl]
impl DutchAuctionContract {
    pub fn initialize(env: Env, admin: Address) {
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::AuctionCount, &0u64);
        env.storage().instance().set(&DataKey::TotalPremiumBps, &0i128);
        env.storage().instance().set(&DataKey::TotalTimeToFill, &0u64);
        env.storage().instance().set(&DataKey::TotalCollateralLiquidated, &0i128);
        env.storage().instance().set(&DataKey::ActiveCount, &0u32);
    }

    pub fn initialize_pool(env: Env, admin: Address, config: LiquidationAuctionConfig) {
        admin.require_auth();
        assert!(config.default_duration_secs > 0, "duration must be positive");
        assert!(config.default_min_price_bps > 0 && config.default_min_price_bps <= BPS_BASE, "invalid min_price_bps");
        assert!(config.default_discount_floor_bps >= 0 && config.default_discount_floor_bps < BPS_BASE, "invalid discount_floor_bps");
        assert!(config.max_parallel_auctions > 0, "max_parallel_auctions must be positive");
        env.storage().persistent().set(&DataKey::PoolConfig(config.pool.clone()), &config);
        env.events().publish(
            (soroban_sdk::symbol_short!("PoolInit"), config.pool.clone()),
            (config.default_duration_secs, config.default_min_price_bps, config.default_discount_floor_bps),
        );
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

        let pool_config: LiquidationAuctionConfig = env.storage()
            .persistent()
            .get(&DataKey::PoolConfig(pool.clone()))
            .expect("pool not configured");

        let active: u32 = env.storage().instance().get(&DataKey::ActiveCount).unwrap_or(0);
        assert!((active as u32) < pool_config.max_parallel_auctions, "max parallel auctions reached");

        assert!(collateral_amount > 0, "collateral must be positive");
        assert!(debt_amount > 0, "debt must be positive");
        assert!(oracle_price > 0, "oracle price must be positive");

        let count: u64 = env.storage().instance().get(&DataKey::AuctionCount).unwrap_or(0);
        let auction_id = count + 1;

        let start_time = env.ledger().timestamp();
        let end_time = start_time + pool_config.default_duration_secs;
        let min_price = (oracle_price * pool_config.default_min_price_bps) / BPS_BASE;

        let config = AuctionConfig {
            pool: pool.clone(),
            collateral_asset: collateral_asset.clone(),
            debt_asset: debt_asset.clone(),
            collateral_amount,
            debt_amount,
            oracle_price,
            duration_secs: pool_config.default_duration_secs,
            min_price_bps: pool_config.default_min_price_bps,
            discount_floor_bps: pool_config.default_discount_floor_bps,
        };

        let auction = Auction {
            id: auction_id,
            config: config.clone(),
            start_price: oracle_price,
            current_price: oracle_price,
            start_time,
            end_time,
            status: AuctionStatus::Active,
            borrower: borrower.clone(),
            highest_bidder: None,
            highest_bid_amount: None,
        };

        env.storage().persistent().set(&DataKey::Auction(auction_id), &auction);
        env.storage().instance().set(&DataKey::AuctionCount, &auction_id);
        env.storage().instance().set(&DataKey::ActiveCount, &(active + 1));

        let mut pool_liquidations: Vec<u64> = env.storage()
            .persistent()
            .get(&DataKey::PoolLiquidations(pool.clone()))
            .unwrap_or_else(|| Vec::new(&env));
        pool_liquidations.push_back(auction_id);
        env.storage().persistent().set(&DataKey::PoolLiquidations(pool), &pool_liquidations);

        env.events().publish(
            (soroban_sdk::symbol_short!("AucCreate"), auction_id),
            (
                &pool,
                &borrower,
                &collateral_asset,
                &debt_asset,
                collateral_amount,
                debt_amount,
                oracle_price,
            ),
        );

        auction_id
    }

    pub fn create_auction(env: Env, borrower: Address, config: AuctionConfig) -> u64 {
        let admin: Address = env.storage().instance().get(&DataKey::Admin).expect("not initialized");
        admin.require_auth();

        assert!(config.duration_secs > 0, "duration must be positive");
        assert!(config.min_price_bps > 0 && config.min_price_bps <= BPS_BASE, "invalid min_price_bps");
        assert!(config.discount_floor_bps >= 0 && config.discount_floor_bps < BPS_BASE, "invalid discount_floor_bps");
        assert!(config.collateral_amount > 0, "collateral must be positive");
        assert!(config.debt_amount > 0, "debt must be positive");

        let count: u64 = env.storage().instance().get(&DataKey::AuctionCount).unwrap_or(0);
        let auction_id = count + 1;

        let start_time = env.ledger().timestamp();
        let end_time = start_time + config.duration_secs;

        let auction = Auction {
            id: auction_id,
            config: config.clone(),
            start_price: config.oracle_price,
            current_price: config.oracle_price,
            start_time,
            end_time,
            status: AuctionStatus::Active,
            borrower: borrower.clone(),
            highest_bidder: None,
            highest_bid_amount: None,
        };

        env.storage().persistent().set(&DataKey::Auction(auction_id), &auction);
        env.storage().instance().set(&DataKey::AuctionCount, &auction_id);

        let mut active: u32 = env.storage().instance().get(&DataKey::ActiveCount).unwrap_or(0);
        env.storage().instance().set(&DataKey::ActiveCount, &(active + 1));

        env.events().publish(
            (soroban_sdk::symbol_short!("AucCreate"), auction_id),
            (&config.pool, &config.collateral_asset, &config.debt_asset, config.oracle_price, config.duration_secs),
        );

        auction_id
    }

    pub fn get_current_price(env: Env, auction_id: u64) -> i128 {
        let auction: Auction = env.storage().persistent().get(&DataKey::Auction(auction_id)).expect("auction not found");

        if auction.status != AuctionStatus::Active {
            return auction.current_price;
        }

        let now = env.ledger().timestamp();
        if now >= auction.end_time {
            let min_price = (auction.config.oracle_price * auction.config.min_price_bps) / BPS_BASE;
            return min_price;
        }

        let elapsed = now - auction.start_time;
        let min_price = (auction.config.oracle_price * auction.config.min_price_bps) / BPS_BASE;
        let total_discount = auction.config.oracle_price - min_price;
        let price_reduction = (total_discount * (elapsed as i128)) / (auction.config.duration_secs as i128);

        auction.config.oracle_price - price_reduction
    }

    pub fn place_bid(env: Env, auction_id: u64, bidder: Address, debt_repay_amount: i128) -> AuctionBid {
        bidder.require_auth();

        let mut auction: Auction = env.storage().persistent().get(&DataKey::Auction(auction_id)).expect("auction not found");

        assert!(auction.status == AuctionStatus::Active, "auction not active");
        let now = env.ledger().timestamp();
        assert!(now < auction.end_time, "auction ended");
        assert!(debt_repay_amount > 0, "repay amount must be positive");
        assert!(debt_repay_amount <= auction.config.debt_amount, "exceeds debt amount");

        let current_price = Self::get_current_price(env.clone(), auction_id);
        let collateral_received = (debt_repay_amount * BPS_BASE) / current_price;
        assert!(collateral_received <= auction.config.collateral_amount, "exceeds collateral");

        let debt_client = token::Client::new(&env, &auction.config.debt_asset);
        debt_client.transfer(&bidder, &auction.config.pool, &debt_repay_amount);

        let collateral_client = token::Client::new(&env, &auction.config.collateral_asset);
        collateral_client.transfer(&env.current_contract_address(), &bidder, &collateral_received);

        auction.highest_bidder = Some(bidder.clone());
        auction.highest_bid_amount = Some(debt_repay_amount);
        auction.current_price = current_price;
        auction.status = AuctionStatus::Settled;

        env.storage().persistent().set(&DataKey::Auction(auction_id), &auction);

        let bid = AuctionBid {
            auction_id,
            bidder: bidder.clone(),
            amount: debt_repay_amount,
            collateral_received,
            timestamp: now,
        };

        env.storage().persistent().set(&DataKey::AuctionBid(auction_id), &bid);

        let premium_bps = ((auction.config.oracle_price - current_price) * BPS_BASE) / auction.config.oracle_price;

        let mut total_premium: i128 = env.storage().instance().get(&DataKey::TotalPremiumBps).unwrap_or(0);
        total_premium += premium_bps;
        env.storage().instance().set(&DataKey::TotalPremiumBps, &total_premium);

        let mut total_time: u64 = env.storage().instance().get(&DataKey::TotalTimeToFill).unwrap_or(0);
        total_time += now - auction.start_time;
        env.storage().instance().set(&DataKey::TotalTimeToFill, &total_time);

        let mut total_collateral: i128 = env.storage().instance().get(&DataKey::TotalCollateralLiquidated).unwrap_or(0);
        total_collateral += collateral_received;
        env.storage().instance().set(&DataKey::TotalCollateralLiquidated, &total_collateral);

        let mut active: u32 = env.storage().instance().get(&DataKey::ActiveCount).unwrap_or(0);
        if active > 0 { env.storage().instance().set(&DataKey::ActiveCount, &(active - 1)); }

        env.events().publish(
            (soroban_sdk::symbol_short!("BidPlace"), auction_id),
            (&bidder, debt_repay_amount, collateral_received, current_price),
        );

        bid
    }

    pub fn settle_auction(env: Env, auction_id: u64) {
        let admin: Address = env.storage().instance().get(&DataKey::Admin).expect("not initialized");
        admin.require_auth();

        let auction: Auction = env.storage().persistent().get(&DataKey::Auction(auction_id)).expect("auction not found");
        assert!(auction.status == AuctionStatus::Settled, "auction not settled");

        env.events().publish(
            (soroban_sdk::symbol_short!("AucSettle"), auction_id),
            (&auction.highest_bidder, auction.highest_bid_amount, auction.current_price),
        );
    }

    pub fn expire_auction(env: Env, auction_id: u64) {
        let mut auction: Auction = env.storage().persistent().get(&DataKey::Auction(auction_id)).expect("auction not found");

        assert!(auction.status == AuctionStatus::Active, "auction not active");
        let now = env.ledger().timestamp();
        assert!(now >= auction.end_time, "auction not yet ended");

        let new_duration = auction.config.duration_secs * 2;
        let new_end_time = auction.start_time + new_duration;

        let floor_price = (auction.config.oracle_price * (BPS_BASE - auction.config.discount_floor_bps)) / BPS_BASE;
        auction.current_price = floor_price;
        auction.end_time = new_end_time;

        env.storage().persistent().set(&DataKey::Auction(auction_id), &auction);

        env.events().publish(
            (soroban_sdk::symbol_short!("AucExpire"), auction_id),
            (floor_price, new_duration, auction.config.discount_floor_bps),
        );
    }

    pub fn get_auction(env: Env, auction_id: u64) -> Auction {
        env.storage().persistent().get(&DataKey::Auction(auction_id)).expect("auction not found")
    }

    pub fn get_auction_bid(env: Env, auction_id: u64) -> Option<AuctionBid> {
        env.storage().persistent().get(&DataKey::AuctionBid(auction_id))
    }

    pub fn get_active_auctions(env: Env) -> Vec<Auction> {
        let count: u64 = env.storage().instance().get(&DataKey::AuctionCount).unwrap_or(0);
        let mut active = Vec::new(&env);
        let mut i = 1u64;
        while i <= count {
            let auction: Auction = env.storage().persistent().get(&DataKey::Auction(i)).unwrap();
            if auction.status == AuctionStatus::Active {
                active.push_back(auction);
            }
            i += 1;
        }
        active
    }

    pub fn get_pool_liquidations(env: Env, pool: Address) -> Vec<Auction> {
        let ids: Vec<u64> = env.storage().persistent().get(&DataKey::PoolLiquidations(pool)).unwrap_or_else(|| Vec::new(&env));
        let mut auctions = Vec::new(&env);
        for i in 0..ids.len() {
            let auction: Auction = env.storage().persistent().get(&DataKey::Auction(ids.get(i).unwrap())).unwrap();
            auctions.push_back(auction);
        }
        auctions
    }

    pub fn get_analytics(env: Env) -> AuctionAnalytics {
        let total: u64 = env.storage().instance().get(&DataKey::AuctionCount).unwrap_or(0);
        let total_premium_bps: i128 = env.storage().instance().get(&DataKey::TotalPremiumBps).unwrap_or(0);
        let total_time: u64 = env.storage().instance().get(&DataKey::TotalTimeToFill).unwrap_or(0);
        let total_collateral: i128 = env.storage().instance().get(&DataKey::TotalCollateralLiquidated).unwrap_or(0);

        let mut settled: u64 = 0;
        let mut i = 1u64;
        while i <= total {
            let auction: Auction = env.storage().persistent().get(&DataKey::Auction(i)).unwrap();
            if auction.status == AuctionStatus::Settled {
                settled += 1;
            }
            i += 1;
        }

        let avg_premium = if settled > 0 { total_premium_bps / (settled as i128) } else { 0 };
        let avg_time = if settled > 0 { total_time / settled } else { 0 };

        AuctionAnalytics {
            total_auctions: total,
            settled_auctions: settled,
            avg_premium_bps: avg_premium,
            avg_time_to_fill_secs: avg_time,
            total_collateral_liquidated: total_collateral,
        }
    }

    pub fn get_pool_config(env: Env, pool: Address) -> Option<LiquidationAuctionConfig> {
        env.storage().persistent().get(&DataKey::PoolConfig(pool))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::testutils::{Address as _, Ledger as _, MockAuth, MockAuthInvoke};
    use soroban_sdk::IntoVal;

    struct TestEnv {
        env: Env,
        contract_id: Address,
        admin: Address,
        borrower: Address,
        pool: Address,
        config: AuctionConfig,
        pool_config: LiquidationAuctionConfig,
    }

    impl TestEnv {
        fn new() -> Self {
            let env = Env::default();
            let admin = Address::generate(&env);
            let borrower = Address::generate(&env);
            let pool = Address::generate(&env);
            let contract_id = env.register(DutchAuctionContract, ());
            let client = DutchAuctionContractClient::new(&env, &contract_id);
            client.initialize(&admin);

            let config = AuctionConfig {
                pool: pool.clone(),
                collateral_asset: Address::generate(&env),
                debt_asset: Address::generate(&env),
                collateral_amount: 1_000_000_000,
                debt_amount: 500_000_000,
                oracle_price: 20_000,
                duration_secs: 3600,
                min_price_bps: 7000,
                discount_floor_bps: 3000,
            };

            let pool_config = LiquidationAuctionConfig {
                pool: pool.clone(),
                default_duration_secs: 3600,
                default_min_price_bps: 7000,
                default_discount_floor_bps: 3000,
                max_parallel_auctions: 5,
            };

            TestEnv { env, contract_id, admin, borrower, pool, config, pool_config }
        }

        fn client(&self) -> DutchAuctionContractClient<'_> {
            DutchAuctionContractClient::new(&self.env, &self.contract_id)
        }

        fn mock_admin_auth(&self) {
            self.env.mock_auths(&[MockAuth {
                address: &self.admin,
                invoke: &MockAuthInvoke {
                    contract: &self.contract_id,
                    fn_name: "create_auction",
                    args: (&self.borrower, &self.config).into_val(&self.env),
                    sub_invokes: &[],
                },
            }]);
        }
    }

    #[test]
    fn test_initialize() {
        let t = TestEnv::new();
        let stored: Address = t.env.as_contract(&t.contract_id, || t.env.storage().instance().get(&DataKey::Admin)).unwrap();
        assert_eq!(stored, t.admin);
        let count: u64 = t.env.as_contract(&t.contract_id, || t.env.storage().instance().get(&DataKey::AuctionCount)).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn test_initialize_pool() {
        let t = TestEnv::new();
        let client = t.client();
        client.initialize_pool(&t.admin, &t.pool_config);
        let stored: LiquidationAuctionConfig = client.get_pool_config(&t.pool).unwrap();
        assert_eq!(stored.default_duration_secs, 3600);
        assert_eq!(stored.default_min_price_bps, 7000);
        assert_eq!(stored.max_parallel_auctions, 5);
    }

    #[test]
    fn test_create_auction() {
        let t = TestEnv::new();
        t.mock_admin_auth();
        let id = t.client().create_auction(&t.borrower, &t.config);
        assert_eq!(id, 1);
        let auction = t.client().get_auction(&id);
        assert_eq!(auction.status, AuctionStatus::Active);
        assert_eq!(auction.start_price, 20_000);
        assert_eq!(auction.borrower, t.borrower);
    }

    #[test]
    fn test_create_liquidation_auction() {
        let t = TestEnv::new();
        t.env.mock_all_auths();
        t.client().initialize_pool(&t.admin, &t.pool_config);

        let id = t.client().create_liquidation_auction(
            &t.pool, &t.borrower, &t.config.collateral_asset, &t.config.debt_asset,
            1_000_000_000, 500_000_000, 20_000,
        );
        assert_eq!(id, 1);
        let auction = t.client().get_auction(&id);
        assert_eq!(auction.status, AuctionStatus::Active);
        assert_eq!(auction.start_price, 20_000);
    }

    #[test]
    fn test_price_decay() {
        let t = TestEnv::new();
        t.mock_admin_auth();
        let id = t.client().create_auction(&t.borrower, &t.config);

        let p0 = t.client().get_current_price(&id);
        assert_eq!(p0, 20_000);

        t.env.ledger().set_timestamp(t.env.ledger().timestamp() + 1800);
        let p_mid = t.client().get_current_price(&id);
        assert!(p_mid < 20_000 && p_mid > 14_000);

        t.env.ledger().set_timestamp(t.env.ledger().timestamp() + 1800);
        let p_end = t.client().get_current_price(&id);
        assert_eq!(p_end, 14_000);
    }

    #[test]
    fn test_get_active_auctions() {
        let t = TestEnv::new();
        t.mock_admin_auth();
        t.client().create_auction(&t.borrower, &t.config);
        assert_eq!(t.client().get_active_auctions().len(), 1);
    }

    #[test]
    fn test_analytics_empty() {
        let t = TestEnv::new();
        let a = t.client().get_analytics();
        assert_eq!(a.total_auctions, 0);
        assert_eq!(a.settled_auctions, 0);
        assert_eq!(a.avg_premium_bps, 0);
        assert_eq!(a.avg_time_to_fill_secs, 0);
        assert_eq!(a.total_collateral_liquidated, 0);
    }

    #[test]
    fn test_create_multiple_auctions() {
        let t = TestEnv::new();
        t.env.mock_all_auths();
        let id1 = t.client().create_auction(&t.borrower, &t.config);
        let id2 = t.client().create_auction(&t.borrower, &t.config);
        assert_eq!(id1, 1);
        assert_eq!(id2, 2);
        assert_eq!(t.client().get_active_auctions().len(), 2);
    }

    #[test]
    #[should_panic(expected = "auction not found")]
    fn test_auction_not_found() {
        let t = TestEnv::new();
        t.client().get_auction(&999);
    }

    #[test]
    fn test_get_auction_bid_none() {
        let t = TestEnv::new();
        let bid = t.client().get_auction_bid(&1);
        assert!(bid.is_none());
    }

    #[test]
    fn test_expire_auction() {
        let t = TestEnv::new();
        t.env.mock_all_auths();
        let id = t.client().create_auction(&t.borrower, &t.config);

        t.env.ledger().set_timestamp(t.env.ledger().timestamp() + 7200);
        t.client().expire_auction(&id);

        let auction = t.client().get_auction(&id);
        assert!(auction.end_time > auction.start_time + 3600);
        assert!(auction.current_price < 20_000);
    }

    #[test]
    fn test_get_pool_liquidations_empty() {
        let t = TestEnv::new();
        let pool = Address::generate(&t.env);
        let auctions = t.client().get_pool_liquidations(&pool);
        assert_eq!(auctions.len(), 0);
    }

    #[test]
    fn test_get_pool_liquidations() {
        let t = TestEnv::new();
        t.env.mock_all_auths();
        t.client().initialize_pool(&t.admin, &t.pool_config);

        t.client().create_liquidation_auction(
            &t.pool, &t.borrower, &t.config.collateral_asset, &t.config.debt_asset,
            1_000_000_000, 500_000_000, 20_000,
        );
        t.client().create_liquidation_auction(
            &t.pool, &t.borrower, &t.config.collateral_asset, &t.config.debt_asset,
            2_000_000_000, 1_000_000_000, 20_000,
        );

        let auctions = t.client().get_pool_liquidations(&t.pool);
        assert_eq!(auctions.len(), 2);
    }

    #[test]
    #[should_panic(expected = "max parallel auctions reached")]
    fn test_max_parallel_auctions() {
        let t = TestEnv::new();
        t.env.mock_all_auths();
        let mut limited_config = t.pool_config.clone();
        limited_config.max_parallel_auctions = 1;
        t.client().initialize_pool(&t.admin, &limited_config);

        t.client().create_liquidation_auction(
            &t.pool, &t.borrower, &t.config.collateral_asset, &t.config.debt_asset,
            1_000_000_000, 500_000_000, 20_000,
        );
        t.client().create_liquidation_auction(
            &t.pool, &t.borrower, &t.config.collateral_asset, &t.config.debt_asset,
            2_000_000_000, 1_000_000_000, 20_000,
        );
    }
}
