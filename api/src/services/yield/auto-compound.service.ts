import axios from 'axios';

interface VaultConfig {
  performanceFeeBps: number;
  managementFeeBps: number;
  harvestIntervalSecs: number;
  slippageToleranceBps: number;
  depositPaused: boolean;
  withdrawPaused: boolean;
  active: boolean;
}

interface VaultSnapshot {
  totalAssets: number;
  totalShares: number;
  sharePrice: number;
  lastHarvestedAt: number;
  accruedManagementFees: number;
  accruedPerformanceFees: number;
}

interface CompoundingEvent {
  rewardsClaimed: number;
  rewardsReinvested: number;
  performanceFee: number;
  newTotalAssets: number;
  timestamp: number;
}

type YieldStrategy = 'conservative' | 'moderate' | 'aggressive';

export class AutoCompoundService {
  private contractEndpoint: string;

  constructor(contractEndpoint: string) {
    this.contractEndpoint = contractEndpoint;
  }

  async getVaultSnapshot(vault: string): Promise<VaultSnapshot> {
    const res = await axios.get(`${this.contractEndpoint}/vault/${vault}/snapshot`);
    return res.data.snapshot;
  }

  async getCompoundSchedule(vault: string): Promise<{
    canCompound: boolean;
    nextCompoundAt: number;
    estimatedGasStroops: number;
  }> {
    const res = await axios.get(`${this.contractEndpoint}/vault/${vault}/compound-schedule`);
    return res.data;
  }

  async executeCompound(vault: string, caller: string, minRewards: number): Promise<CompoundingEvent> {
    const res = await axios.post(`${this.contractEndpoint}/vault/${vault}/harvest`, {
      caller,
      minRewards,
    });
    return res.data.event;
  }

  async previewDeposit(vault: string, amount: number): Promise<{ shares: number }> {
    const res = await axios.get(`${this.contractEndpoint}/vault/${vault}/preview-deposit`, {
      params: { amount },
    });
    return res.data;
  }

  async previewWithdraw(vault: string, shares: number): Promise<{ assets: number }> {
    const res = await axios.get(`${this.contractEndpoint}/vault/${vault}/preview-withdraw`, {
      params: { shares },
    });
    return res.data;
  }

  calculateApyBoost(baseApy: number, compoundFrequency: number, compoundIntervalDays: number): number {
    if (baseApy <= 0) return 0;
    const ratePerPeriod = baseApy / compoundFrequency;
    const compoundedApy = (1 + ratePerPeriod) ** compoundFrequency - 1;
    return compoundedApy - baseApy;
  }

  estimateOptimalCompoundInterval(
    gasCostStroops: number,
    rewardAmount: number,
    assetPrice: number,
    baseApy: number,
  ): number {
    if (rewardAmount <= 0 || gasCostStroops <= 0) return 86400; // default 1 day
    const profitPerCompound = rewardAmount * assetPrice;
    const gasCostUsd = gasCostStroops * 0.00001; // approximate
    const minProfitRatio = gasCostUsd / profitPerCompound;
    if (minProfitRatio <= 0) return 3600; // min 1 hour
    const optimalDays = Math.ceil(1 / (minProfitRatio * 365));
    return Math.max(3600, Math.min(604800, optimalDays * 86400)); // between 1 hour and 7 days
  }

  selectBestStrategy(poolApys: { pool: string; apy: number; risk: number }[], riskTolerance: 'low' | 'medium' | 'high'): YieldStrategy {
    if (riskTolerance === 'low') return 'conservative';
    if (riskTolerance === 'high') return 'aggressive';
    return 'moderate';
  }
}

export const autoCompoundService = new AutoCompoundService(
  process.env.CONTRACT_API_URL || 'http://localhost:3001/api'
);
