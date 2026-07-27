import { Request, Response, Router } from 'express';

const router = Router();

interface AuctionData {
  id: number;
  pool: string;
  borrower: string;
  collateralAsset: string;
  debtAsset: string;
  collateralAmount: string;
  debtAmount: string;
  oraclePrice: string;
  currentPrice: string;
  startTime: number;
  endTime: number;
  status: 'Active' | 'Settled' | 'Expired';
  highestBidder: string | null;
  highestBidAmount: string | null;
}

const auctions: Map<number, AuctionData> = new Map();
let nextId = 1;

router.post('/', (req: Request, res: Response) => {
  const { pool, borrower, collateralAsset, debtAsset, collateralAmount, debtAmount, oraclePrice, durationSecs } = req.body;

  const id = nextId++;
  const now = Math.floor(Date.now() / 1000);

  const auction: AuctionData = {
    id,
    pool,
    borrower,
    collateralAsset,
    debtAsset,
    collateralAmount,
    debtAmount,
    oraclePrice,
    currentPrice: oraclePrice,
    startTime: now,
    endTime: now + (durationSecs || 3600),
    status: 'Active',
    highestBidder: null,
    highestBidAmount: null,
  };

  auctions.set(id, auction);

  res.status(201).json({ success: true, auction });
});

router.get('/active', (req: Request, res: Response) => {
  const active = Array.from(auctions.values()).filter(a => a.status === 'Active');
  res.json({ auctions: active });
});

router.get('/pool/:poolAddress', (req: Request, res: Response) => {
  const poolAuctions = Array.from(auctions.values()).filter(
    a => a.pool === req.params.poolAddress
  );
  res.json({ auctions: poolAuctions });
});

router.get('/:id', (req: Request, res: Response) => {
  const auction = auctions.get(parseInt(req.params.id));
  if (!auction) return res.status(404).json({ error: 'Auction not found' });
  res.json({ auction });
});

router.post('/bid', (req: Request, res: Response) => {
  const { auctionId, bidder, repayAmount } = req.body;
  const auction = auctions.get(auctionId);

  if (!auction) return res.status(404).json({ error: 'Auction not found' });
  if (auction.status !== 'Active') return res.status(400).json({ error: 'Auction not active' });

  const now = Math.floor(Date.now() / 1000);
  if (now >= auction.endTime) {
    return res.status(400).json({ error: 'Auction has ended' });
  }

  const elapsed = now - auction.startTime;
  const duration = auction.endTime - auction.startTime;
  const oraclePrice = parseFloat(auction.oraclePrice);
  const minPrice = oraclePrice * 0.7;
  const priceRange = oraclePrice - minPrice;
  const priceDrop = (priceRange * elapsed) / duration;
  const currentPrice = (oraclePrice - priceDrop).toFixed(7);

  const repayNum = parseFloat(repayAmount);
  const collateralRatio = parseFloat(auction.collateralAmount) / parseFloat(auction.debtAmount);
  const collateralReceived = (repayNum * collateralRatio).toFixed(7);

  auction.status = 'Settled';
  auction.highestBidder = bidder;
  auction.highestBidAmount = repayAmount;
  auction.currentPrice = currentPrice;

  res.json({
    success: true,
    collateralReceived,
    debtRepaid: repayAmount,
    currentPrice,
  });
});

router.post('/:id/expire', (req: Request, res: Response) => {
  const auction = auctions.get(parseInt(req.params.id));
  if (!auction) return res.status(404).json({ error: 'Auction not found' });

  const now = Math.floor(Date.now() / 1000);
  const originalDuration = auction.endTime - auction.startTime;

  auction.endTime = now + originalDuration * 2;
  auction.currentPrice = (parseFloat(auction.oraclePrice) * 0.5).toFixed(7);

  res.json({ success: true, auction });
});

export default router;
