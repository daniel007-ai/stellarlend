import { Request, Response, Router } from 'express';

const router = Router();

interface DeployerProfileRecord {
  deployerAddress: string;
  poolCount: number;
  totalTvl: number;
  totalBorrows: number;
  totalDefaults: number;
  flagged: boolean;
  reputationScore: number;
  reputationTier: string;
  bondAmount: number;
}

const deployers: Map<string, DeployerProfileRecord> = new Map();
const reviews: Map<string, { reviewer: string; rating: number; comment: string | null; verifiedDeposit: boolean; depositAmount: number | null; createdAt: number }[]> = new Map();

router.get('/:address', (req: Request, res: Response) => {
  const profile = deployers.get(req.params.address);
  if (!profile) return res.status(404).json({ error: 'Deployer not found' });
  res.json({ profile });
});

router.get('/leaderboard', (req: Request, res: Response) => {
  const sorted = Array.from(deployers.values()).sort((a, b) => b.reputationScore - a.reputationScore);
  res.json({ profiles: sorted });
});

router.post('/', (req: Request, res: Response) => {
  const { deployerAddress, poolCount, totalTvl, totalBorrows, totalDefaults, bondAmount } = req.body;

  let score = 0;
  score += Math.min(300, (poolCount || 0) * 30);
  score += Math.min(300, Math.round((totalTvl || 0) / 100000));
  score += Math.min(200, Math.round((totalBorrows || 0) / 100000));
  score -= Math.min(200, (totalDefaults || 0) * 50);
  score = Math.max(0, Math.min(1000, score));

  const tier = score >= 750 ? 'Platinum' : score >= 500 ? 'Gold' : score >= 250 ? 'Silver' : 'Bronze';

  const profile: DeployerProfileRecord = {
    deployerAddress,
    poolCount: poolCount || 0,
    totalTvl: totalTvl || 0,
    totalBorrows: totalBorrows || 0,
    totalDefaults: totalDefaults || 0,
    flagged: false,
    reputationScore: score,
    reputationTier: tier,
    bondAmount: bondAmount || 0,
  };

  deployers.set(deployerAddress, profile);
  res.status(201).json({ success: true, profile });
});

router.post('/flag', (req: Request, res: Response) => {
  const { deployerAddress } = req.body;
  const profile = deployers.get(deployerAddress);
  if (!profile) return res.status(404).json({ error: 'Deployer not found' });

  profile.flagged = true;
  deployers.set(deployerAddress, profile);
  res.json({ success: true, profile });
});

router.post('/reviews', (req: Request, res: Response) => {
  const { poolAddress, reviewerAddress, rating, comment } = req.body;

  if (rating < 1 || rating > 5) {
    return res.status(400).json({ error: 'Rating must be between 1 and 5' });
  }

  const key = `pool:${poolAddress}`;
  const poolReviews = reviews.get(key) || [];

  const existing = poolReviews.find(r => r.reviewer === reviewerAddress);
  if (existing) {
    return res.status(400).json({ error: 'Review already exists from this reviewer' });
  }

  poolReviews.push({
    reviewer: reviewerAddress,
    rating,
    comment: comment || null,
    verifiedDeposit: false,
    depositAmount: null,
    createdAt: Math.floor(Date.now() / 1000),
  });

  reviews.set(key, poolReviews);
  res.status(201).json({ success: true, review: poolReviews[poolReviews.length - 1] });
});

router.get('/reviews/:poolAddress', (req: Request, res: Response) => {
  const key = `pool:${req.params.poolAddress}`;
  res.json({ reviews: reviews.get(key) || [] });
});

export default router;
