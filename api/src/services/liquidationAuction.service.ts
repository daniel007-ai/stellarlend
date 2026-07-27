import axios from 'axios';

interface AuctionConfig {
  durationSecs: number;
  minPriceBps: number;
  discountFloorBps: number;
  maxParallelAuctions: number;
}

interface LiquidationAuction {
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

export class LiquidationAuctionService {
  private contractEndpoint: string;

  constructor(contractEndpoint: string) {
    this.contractEndpoint = contractEndpoint;
  }

  async createAuction(params: {
    pool: string;
    borrower: string;
    collateralAsset: string;
    debtAsset: string;
    collateralAmount: string;
    debtAmount: string;
    oraclePrice: string;
    durationSecs?: number;
  }): Promise<number> {
    const res = await axios.post(`${this.contractEndpoint}/auctions`, params);
    return res.data.auction.id;
  }

  async getActiveAuctions(): Promise<LiquidationAuction[]> {
    const res = await axios.get(`${this.contractEndpoint}/auctions/active`);
    return res.data.auctions || [];
  }

  async getCurrentPrice(auctionId: number): Promise<string> {
    const res = await axios.get(`${this.contractEndpoint}/auctions/${auctionId}`);
    const auction = res.data.auction;
    const now = Math.floor(Date.now() / 1000);

    if (now >= auction.endTime) {
      return (parseFloat(auction.oraclePrice) * 0.7).toFixed(7);
    }

    const elapsed = now - auction.startTime;
    const duration = auction.endTime - auction.startTime;
    const priceRange = parseFloat(auction.oraclePrice) * 0.3;
    const priceDrop = (priceRange * elapsed) / duration;
    return (parseFloat(auction.oraclePrice) - priceDrop).toFixed(7);
  }

  async placeBid(auctionId: number, bidder: string, repayAmount: string): Promise<{
    collateralReceived: string;
    debtRepaid: string;
  }> {
    const res = await axios.post(`${this.contractEndpoint}/auctions/bid`, {
      auctionId,
      bidder,
      repayAmount,
    });
    return res.data;
  }

  calculateDiscountBps(oraclePrice: string, currentPrice: string): number {
    const oracle = parseFloat(oraclePrice);
    const current = parseFloat(currentPrice);
    if (oracle <= 0) return 0;
    return Math.round(((oracle - current) * 10000) / oracle);
  }

  estimateProfit(auction: LiquidationAuction): number {
    const collateralVal = parseFloat(auction.collateralAmount) * parseFloat(auction.currentPrice) / 10000;
    return collateralVal - parseFloat(auction.debtAmount);
  }
}

export const liquidationAuctionService = new LiquidationAuctionService(
  process.env.CONTRACT_API_URL || 'http://localhost:3001/api'
);
