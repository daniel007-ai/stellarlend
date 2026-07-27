import { Request, Response, Router } from 'express';

const router = Router();

interface YieldVault {
  address: string;
  shareToken: string;
  underlyingAsset: string;
  rewardAsset: string;
  totalAssets: number;
  totalShares: number;
  sharePrice: number;
  apyBase: number;
  apyCompounded: number;
  apyBoostBps: number;
  lastHarvestedAt: number | null;
  createdAt: number;
}

const vaults: Map<string, YieldVault> = new Map();

// POST /api/yield/vault - Create or update vault info
router.post('/vault', (req: Request, res: Response) => {
  const { address, shareToken, underlyingAsset, rewardAsset } = req.body;
  const vault: YieldVault = {
    address,
    shareToken,
    underlyingAsset,
    rewardAsset,
    totalAssets: 0,
    totalShares: 0,
    sharePrice: 1000000000,
    apyBase: 0,
    apyCompounded: 0,
    apyBoostBps: 0,
    lastHarvestedAt: null,
    createdAt: Math.floor(Date.now() / 1000),
  };
  vaults.set(address, vault);
  res.status(201).json({ success: true, vault });
});

// GET /api/yield/vault/:address - Get vault details
router.get('/vault/:address', (req: Request, res: Response) => {
  const vault = vaults.get(req.params.address);
  if (!vault) return res.status(404).json({ error: 'Vault not found' });
  res.json({ vault });
});

// GET /api/yield/vaults - Get all vaults
router.get('/vaults', (req: Request, res: Response) => {
  res.json({ vaults: Array.from(vaults.values()) });
});

// POST /api/yield/vault/:address/harvest - Execute harvest/compound
router.post('/vault/:address/harvest', (req: Request, res: Response) => {
  const vault = vaults.get(req.params.address);
  if (!vault) return res.status(404).json({ error: 'Vault not found' });

  const { minRewards } = req.body;
  const now = Math.floor(Date.now() / 1000);

  // Simulate harvest (in production this calls the contract)
  const rewardsClaimed = Math.floor(vault.totalAssets * 0.01); // 1% simulation
  const performanceFee = Math.floor(rewardsClaimed * 0.1); // 10% perf fee
  const rewardsReinvested = rewardsClaimed - performanceFee;

  vault.totalAssets += rewardsReinvested;
  vault.sharePrice = vault.totalShares > 0
    ? Math.floor(vault.totalAssets * 1000000000 / vault.totalShares)
    : 1000000000;
  vault.lastHarvestedAt = now;
  vaults.set(req.params.address, vault);

  res.json({
    success: true,
    event: {
      rewardsClaimed,
      rewardsReinvested,
      performanceFee,
      newTotalAssets: vault.totalAssets,
      timestamp: now,
    },
  });
});

// GET /api/yield/vault/:address/preview-deposit
router.get('/vault/:address/preview-deposit', (req: Request, res: Response) => {
  const vault = vaults.get(req.params.address);
  if (!vault) return res.status(404).json({ error: 'Vault not found' });

  const amount = parseInt(req.query.amount as string) || 0;
  let shares = amount;
  if (vault.totalShares > 0 && vault.totalAssets > 0) {
    shares = Math.floor(amount * vault.totalShares / vault.totalAssets);
  }
  res.json({ shares });
});

// GET /api/yield/vault/:address/preview-withdraw
router.get('/vault/:address/preview-withdraw', (req: Request, res: Response) => {
  const vault = vaults.get(req.params.address);
  if (!vault) return res.status(404).json({ error: 'Vault not found' });

  const shares = parseInt(req.query.shares as string) || 0;
  let assets = 0;
  if (vault.totalShares > 0) {
    assets = Math.floor(shares * vault.totalAssets / vault.totalShares);
  }
  res.json({ assets });
});

// POST /api/yield/strategy - Set yield strategy
router.post('/strategy', (req: Request, res: Response) => {
  const { vaultAddress, strategyType, targetPools, minApyBps, maxAllocationPct } = req.body;
  res.json({
    success: true,
    strategy: {
      vaultAddress,
      strategyType,
      targetPools: targetPools || [],
      minApyBps: minApyBps || 0,
      maxAllocationPct: maxAllocationPct || 100,
      isActive: true,
    },
  });
});

export default router;
