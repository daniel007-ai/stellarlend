import axios from 'axios';

interface DeployerProfile {
  deployerAddress: string;
  poolCount: number;
  totalTvl: number;
  totalBorrows: number;
  totalDefaults: number;
  flagged: boolean;
  reputationScore: number;
  reputationTier: 'Bronze' | 'Silver' | 'Gold' | 'Platinum';
  bondAmount: number;
}

interface PoolReview {
  poolAddress: string;
  reviewerAddress: string;
  rating: number;
  comment: string | null;
  verifiedDeposit: boolean;
  depositAmount: number | null;
  createdAt: number;
}

export class DeployerReputationService {
  private contractEndpoint: string;

  constructor(contractEndpoint: string) {
    this.contractEndpoint = contractEndpoint;
  }

  async getDeployerProfile(deployerAddress: string): Promise<DeployerProfile | null> {
    try {
      const res = await axios.get(`${this.contractEndpoint}/deployers/${deployerAddress}`);
      return res.data.profile;
    } catch {
      return null;
    }
  }

  async getDeployerLeaderboard(): Promise<DeployerProfile[]> {
    const res = await axios.get(`${this.contractEndpoint}/deployers/leaderboard`);
    return res.data.profiles || [];
  }

  async flagDeployer(adminAddress: string, deployerAddress: string): Promise<boolean> {
    const res = await axios.post(`${this.contractEndpoint}/deployers/flag`, {
      adminAddress,
      deployerAddress,
    });
    return res.data.success;
  }

  async submitReview(reviewerAddress: string, poolAddress: string, rating: number, comment?: string): Promise<boolean> {
    const res = await axios.post(`${this.contractEndpoint}/reviews`, {
      reviewerAddress,
      poolAddress,
      rating,
      comment,
    });
    return res.data.success;
  }

  async getPoolReviews(poolAddress: string): Promise<PoolReview[]> {
    const res = await axios.get(`${this.contractEndpoint}/reviews/${poolAddress}`);
    return res.data.reviews || [];
  }

  calculateReputationScore(profile: {
    poolCount: number;
    totalTvl: number;
    totalDefaults: number;
    totalBorrows: number;
  }): { score: number; tier: string } {
    let score = 0;

    score += Math.min(300, profile.poolCount * 30);

    const tvlScore = Math.min(300, Math.round(profile.totalTvl / 100000));
    score += tvlScore;

    const borrowScore = Math.min(200, Math.round(profile.totalBorrows / 100000));
    score += borrowScore;

    const defaultPenalty = Math.min(200, profile.totalDefaults * 50);
    score = Math.max(0, score - defaultPenalty);

    score = Math.min(1000, score);

    const tier = score >= 750 ? 'Platinum' : score >= 500 ? 'Gold' : score >= 250 ? 'Silver' : 'Bronze';

    return { score, tier };
  }
}

export const deployerReputationService = new DeployerReputationService(
  process.env.CONTRACT_API_URL || 'http://localhost:3001/api'
);
