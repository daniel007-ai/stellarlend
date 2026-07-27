ALTER TABLE auction_events ADD COLUMN IF NOT EXISTS pool_address TEXT;
ALTER TABLE auction_events ADD COLUMN IF NOT EXISTS borrower TEXT;
ALTER TABLE auction_events ADD COLUMN IF NOT EXISTS liquidation_type TEXT DEFAULT 'dutch_auction';
ALTER TABLE auction_events ADD COLUMN IF NOT EXISTS discount_floor_bps INTEGER;
ALTER TABLE auction_events ADD COLUMN IF NOT EXISTS min_price_bps INTEGER;
