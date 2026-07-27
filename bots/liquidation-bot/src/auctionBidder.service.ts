import WebSocket from 'ws';
import axios from 'axios';
import { botConfig, BotConfig } from './config';
import { Logger } from './logger';

interface Auction {
  id: number;
  pool: string;
  collateralAsset: string;
  debtAsset: string;
  collateralAmount: number;
  debtAmount: number;
  oraclePrice: number;
  startPrice: number;
  currentPrice: number;
  startTime: number;
  endTime: number;
  status: 'Active' | 'Settled' | 'Expired';
  borrower: string;
  highestBidder: string | null;
  highestBidAmount: number | null;
}

interface BidResult {
  auctionId: number;
  success: boolean;
  txHash?: string;
  collateralReceived?: number;
  debtRepaid?: number;
  premiumBps?: number;
  error?: string;
  timestamp: number;
}

interface AuctionAnalytics {
  totalAuctions: number;
  settledAuctions: number;
  avgPremiumBps: number;
  avgTimeToFillSecs: number;
  totalCollateralLiquidated: number;
}

type BidStrategy = 'earliest_discount' | 'highest_premium' | 'fastest_fill';

interface DutchAuctionPrice {
  currentPrice: number;
  discountBps: number;
  elapsedRatio: number;
}

export class AuctionBidderService {
  private config: BotConfig;
  private logger: Logger;
  private running = false;
  private activeBids = 0;
  private results: BidResult[] = [];
  private ws: WebSocket | null = null;
  private watchedAuctions: Map<number, Auction> = new Map();
  private analyticsData: AuctionAnalytics = {
    totalAuctions: 0,
    settledAuctions: 0,
    avgPremiumBps: 0,
    avgTimeToFillSecs: 0,
    totalCollateralLiquidated: 0,
  };

  constructor() {
    this.config = botConfig;
    this.logger = new Logger(this.config.logLevel);
  }

  public async start(): Promise<void> {
    this.running = true;
    this.logger.info('Auction bidder starting', {
      dryRun: this.config.dryRun,
      minProfit: this.config.minProfitThresholdXlm,
      bidStrategy: this.config.bidStrategy,
    });

    this.connectWebSocket();
    this.startAuctionPolling();
  }

  public stop(): void {
    this.running = false;
    if (this.ws) {
      this.ws.close();
      this.ws = null;
    }
    this.watchedAuctions.clear();
    this.logger.info('Auction bidder stopped');
  }

  private connectWebSocket(): void {
    try {
      this.ws = new WebSocket(this.config.wsUrl);

      this.ws.on('open', () => {
        this.logger.info('Auction bidder WebSocket connected');
      });

      this.ws.on('message', (data: string) => {
        try {
          const msg = JSON.parse(data);
          if (msg.type === 'auction_update' || msg.type === 'auction_created') {
            this.handleAuctionUpdate(msg.auctions || []);
          }
        } catch (err) {
          this.logger.error('Failed to parse auction WS message', { error: err });
        }
      });

      this.ws.on('close', () => {
        this.logger.warn('Auction WebSocket disconnected, reconnecting');
        if (this.running) {
          setTimeout(() => this.connectWebSocket(), 5000);
        }
      });

      this.ws.on('error', (err) => {
        this.logger.error('Auction WebSocket error', { error: err.message });
      });
    } catch (err) {
      this.logger.error('Failed to connect auction WebSocket', { error: err });
    }
  }

  private startAuctionPolling(): void {
    const poll = async () => {
      if (!this.running) return;
      try {
        const res = await axios.get(`${this.config.apiBaseUrl}/auctions/active`, {
          timeout: 10000,
        });
        if (res.data?.auctions) {
          this.handleAuctionUpdate(res.data.auctions);
        }
      } catch (err: any) {
        this.logger.warn('Auction poll failed', { error: err.message });
      }
      if (this.running) {
        setTimeout(poll, this.config.pollIntervalMs);
      }
    };
    setTimeout(poll, this.config.pollIntervalMs);
  }

  private computeDutchPrice(auction: Auction): DutchAuctionPrice {
    const now = Math.floor(Date.now() / 1000);
    if (now >= auction.endTime) {
      const minPrice = auction.oraclePrice * 0.7;
      const discountBps = Math.round(((auction.oraclePrice - minPrice) * 10000) / auction.oraclePrice);
      return { currentPrice: Math.floor(minPrice), discountBps, elapsedRatio: 1.0 };
    }

    const elapsed = now - auction.startTime;
    const duration = auction.endTime - auction.startTime;
    const elapsedRatio = duration > 0 ? elapsed / duration : 0;

    const minPrice = auction.oraclePrice * 0.7;
    const priceRange = auction.oraclePrice - minPrice;
    const priceDrop = priceRange * elapsedRatio;
    const currentPrice = auction.oraclePrice - priceDrop;
    const discountBps = Math.round((priceDrop * 10000) / auction.oraclePrice);

    return { currentPrice: Math.floor(currentPrice), discountBps, elapsedRatio };
  }

  private handleAuctionUpdate(auctions: Auction[]): void {
    const profitableAuctions: Array<{ auction: Auction; score: number }> = [];

    for (const auction of auctions) {
      if (auction.status !== 'Active') {
        this.watchedAuctions.delete(auction.id);
        continue;
      }

      const computed = this.computeDutchPrice(auction);
      auction.currentPrice = computed.currentPrice;
      this.watchedAuctions.set(auction.id, auction);

      const profitPotential = this.estimateProfit(auction);

      if (
        computed.discountBps >= this.config.minDiscountBps &&
        profitPotential >= this.config.minProfitThresholdXlm * 10_000_000
      ) {
        const score = this.scoreAuction(auction, computed);
        profitableAuctions.push({ auction, score });

        this.logger.info('Profitable auction detected', {
          auctionId: auction.id,
          discountBps: computed.discountBps,
          currentPrice: auction.currentPrice,
          profitPotential,
          strategy: this.config.bidStrategy,
        });
      }
    }

    if (profitableAuctions.length > 0) {
      profitableAuctions.sort((a, b) => b.score - a.score);
      for (const { auction } of profitableAuctions) {
        this.placeBid(auction);
      }
    }
  }

  private scoreAuction(auction: Auction, computed: DutchAuctionPrice): number {
    switch (this.config.bidStrategy) {
      case 'earliest_discount':
        return computed.discountBps * (1 - computed.elapsedRatio);
      case 'highest_premium':
        return computed.discountBps;
      case 'fastest_fill':
        return (1 - computed.elapsedRatio) * 10000;
      default:
        return computed.discountBps;
    }
  }

  private calculateDiscountBps(auction: Auction): number {
    if (auction.oraclePrice <= 0) return 0;
    return Math.round(((auction.oraclePrice - auction.currentPrice) * 10_000) / auction.oraclePrice);
  }

  private estimateProfit(auction: Auction): number {
    const collateralValueAtCurrent = (auction.collateralAmount * auction.currentPrice) / 10_000;
    return collateralValueAtCurrent - auction.debtAmount;
  }

  private async placeBid(auction: Auction): Promise<void> {
    if (this.activeBids >= this.config.maxConcurrentLiquidations) {
      return;
    }

    this.activeBids++;
    const maxRepay = Math.min(
      Math.floor(auction.debtAmount * 0.5),
      this.config.maxAuctionBidAmount
    );

    const computed = this.computeDutchPrice(auction);
    const collateralEstimate = Math.floor(
      (maxRepay * computed.currentPrice) / auction.oraclePrice
    );

    this.logger.info('Placing auction bid', {
      auctionId: auction.id,
      maxRepay,
      currentPrice: computed.currentPrice,
      collateralEstimate,
      strategy: this.config.bidStrategy,
    });

    if (this.config.dryRun) {
      this.logger.info('DRY RUN - Would bid on auction', {
        auctionId: auction.id,
        estimatedCollateral: collateralEstimate,
      });

      this.results.push({
        auctionId: auction.id,
        success: true,
        collateralReceived: collateralEstimate,
        debtRepaid: maxRepay,
        premiumBps: computed.discountBps,
        timestamp: Date.now(),
      });
      this.updateAnalytics(true, computed.discountBps, 0, collateralEstimate);
      this.activeBids--;
      return;
    }

    try {
      const res = await axios.post(
        `${this.config.apiBaseUrl}/auctions/bid`,
        {
          auctionId: auction.id,
          bidder: this.config.botPublicKey,
          repayAmount: maxRepay.toString(),
        },
        { timeout: 30000 }
      );

      this.results.push({
        auctionId: auction.id,
        success: true,
        txHash: res.data?.txHash,
        collateralReceived: res.data?.collateralReceived ? parseFloat(res.data.collateralReceived) : collateralEstimate,
        debtRepaid: maxRepay,
        premiumBps: computed.discountBps,
        timestamp: Date.now(),
      });

      this.updateAnalytics(true, computed.discountBps, 0, collateralEstimate);

      this.logger.info('Auction bid successful', {
        auctionId: auction.id,
        txHash: res.data?.txHash,
        collateralReceived: res.data?.collateralReceived,
      });
    } catch (err: any) {
      this.results.push({
        auctionId: auction.id,
        success: false,
        error: err.message || 'Bid failed',
        timestamp: Date.now(),
      });
      this.logger.error('Auction bid failed', {
        auctionId: auction.id,
        error: err.message,
      });
    } finally {
      this.activeBids--;
    }
  }

  private updateAnalytics(success: boolean, premiumBps: number, timeToFillSecs: number, collateralLiquidated: number): void {
    if (!this.config.analyticsEnabled) return;

    this.analyticsData.totalAuctions++;
    if (success) {
      this.analyticsData.settledAuctions++;
      const totalPremium = this.analyticsData.avgPremiumBps * (this.analyticsData.settledAuctions - 1) + premiumBps;
      this.analyticsData.avgPremiumBps = Math.round(totalPremium / this.analyticsData.settledAuctions);
      const totalTime = this.analyticsData.avgTimeToFillSecs * (this.analyticsData.settledAuctions - 1) + timeToFillSecs;
      this.analyticsData.avgTimeToFillSecs = Math.round(totalTime / this.analyticsData.settledAuctions);
      this.analyticsData.totalCollateralLiquidated += collateralLiquidated;
    }
  }

  public getStats(): {
    totalBidAttempted: number;
    totalBidSuccessful: number;
    avgPremiumBps: number;
    totalCollateralReceived: number;
  } {
    const successful = this.results.filter((r) => r.success);
    return {
      totalBidAttempted: this.results.length,
      totalBidSuccessful: successful.length,
      avgPremiumBps:
        successful.length > 0
          ? Math.round(
              successful.reduce((s, r) => s + (r.premiumBps || 0), 0) / successful.length
            )
          : 0,
      totalCollateralReceived: successful.reduce(
        (s, r) => s + (r.collateralReceived || 0),
        0
      ),
    };
  }

  public getAnalytics(): AuctionAnalytics {
    return { ...this.analyticsData };
  }

  public getResults(): BidResult[] {
    return [...this.results];
  }

  public getWatchedAuctions(): Auction[] {
    return Array.from(this.watchedAuctions.values());
  }
}
