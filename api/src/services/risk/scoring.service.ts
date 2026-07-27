import axios from 'axios';

interface RiskWeights {
  assetVolatilityWeightBps: number;
  oracleDeviationWeightBps: number;
  poolUtilizationWeightBps: number;
  liquidationHistoryWeightBps: number;
  collateralQualityWeightBps: number;
  concentrationRiskWeightBps: number;
}

interface RiskScore {
  pool: string;
  overallScore: number;
  rating: string;
  assetVolatilityScore: number;
  oracleDeviationScore: number;
  poolUtilizationScore: number;
  liquidationHistoryScore: number;
  collateralQualityScore: number;
  concentrationRiskScore: number;
  updatedAt: number;
}

interface PoolMetrics {
  poolAddress: string;
  assetVolatility: number;
  oracleDeviation: number;
  poolUtilization: number;
  liquidationCount: number;
  totalLoans: number;
  collateralQuality: number;
  concentrationRisk: number;
}

export class RiskScoringService {
  private contractEndpoint: string;

  constructor(contractEndpoint: string) {
    this.contractEndpoint = contractEndpoint;
  }

  async calculateAndUpdateScore(pool: string, metrics: PoolMetrics): Promise<RiskScore> {
    const res = await axios.post(`${this.contractEndpoint}/risk/score`, {
      pool,
      ...metrics,
    });
    return res.data.score;
  }

  async getPoolRiskScore(pool: string): Promise<RiskScore | null> {
    try {
      const res = await axios.get(`${this.contractEndpoint}/risk/score/${pool}`);
      return res.data.score;
    } catch {
      return null;
    }
  }

  async getRiskHistory(pool: string): Promise<RiskScore[]> {
    const res = await axios.get(`${this.contractEndpoint}/risk/history/${pool}`);
    return res.data.scores || [];
  }

  async getAllPoolScores(): Promise<RiskScore[]> {
    const res = await axios.get(`${this.contractEndpoint}/risk/scores`);
    return res.data.scores || [];
  }

  computeAssetVolatility(priceHistory: number[]): number {
    if (priceHistory.length < 2) return 500;
    const returns: number[] = [];
    for (let i = 1; i < priceHistory.length; i++) {
      returns.push((priceHistory[i] - priceHistory[i - 1]) / priceHistory[i - 1]);
    }
    const mean = returns.reduce((a, b) => a + b, 0) / returns.length;
    const variance = returns.reduce((sum, r) => sum + (r - mean) ** 2, 0) / returns.length;
    const annualizedVol = Math.sqrt(variance * 365) * 100;
    return Math.min(1000, Math.round(annualizedVol * 10));
  }

  computeOracleDeviation(oraclePrice: number, marketPrice: number): number {
    if (oraclePrice <= 0) return 1000;
    const deviation = Math.abs(oraclePrice - marketPrice) / oraclePrice;
    return Math.min(1000, Math.round(deviation * 10000));
  }

  computeUtilizationScore(totalDeposits: number, totalBorrows: number): number {
    if (totalDeposits <= 0) return 0;
    const utilization = totalBorrows / totalDeposits;
    return Math.min(1000, Math.round(utilization * 1000));
  }

  computeCollateralQuality(collateralTypes: { weight: number; score: number }[]): number {
    if (collateralTypes.length === 0) return 500;
    const totalWeight = collateralTypes.reduce((s, c) => s + c.weight, 0);
    if (totalWeight <= 0) return 500;
    const weighted = collateralTypes.reduce((s, c) => s + c.weight * c.score, 0);
    return Math.min(1000, Math.round(weighted / totalWeight));
  }
}

export const riskScoringService = new RiskScoringService(
  process.env.CONTRACT_API_URL || 'http://localhost:3001/api'
);
