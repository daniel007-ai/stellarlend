import { Request, Response, Router } from 'express';
import { riskScoringService } from '../services/risk/scoring.service';

const router = Router();

interface RiskScoreRecord {
  pool: string;
  overallScore: number;
  rating: string;
  scores: {
    assetVolatility: number;
    oracleDeviation: number;
    poolUtilization: number;
    liquidationHistory: number;
    collateralQuality: number;
    concentrationRisk: number;
  };
}

const riskScores: Map<string, RiskScoreRecord> = new Map();

router.post('/score', (req: Request, res: Response) => {
  const { pool, assetVolatility, oracleDeviation, poolUtilization, liquidationCount, totalLoans, collateralQuality, concentrationRisk } = req.body;

  const volScore = 1000 - Math.min(1000, Math.max(0, assetVolatility));
  const oracleScore = 1000 - Math.min(1000, Math.max(0, oracleDeviation));

  let utilScore: number;
  if (poolUtilization > 1000) utilScore = 0;
  else if (poolUtilization > 700) utilScore = 1000 - (poolUtilization - 700) * 3;
  else if (poolUtilization > 300) utilScore = 1000 - (700 - poolUtilization) * 2;
  else utilScore = poolUtilization * 2;
  utilScore = Math.min(1000, Math.max(0, utilScore));

  const liqRate = totalLoans > 0 ? (liquidationCount / totalLoans) * 1000 : 0;
  const liqScore = 1000 - Math.min(1000, Math.round(liqRate));
  const qualScore = Math.min(1000, Math.max(0, collateralQuality));
  const concScore = 1000 - Math.min(1000, Math.max(0, concentrationRisk));

  const weights = { vol: 0.25, oracle: 0.20, util: 0.20, liq: 0.15, qual: 0.10, conc: 0.10 };
  const overall = Math.round(
    volScore * weights.vol +
    oracleScore * weights.oracle +
    utilScore * weights.util +
    liqScore * weights.liq +
    qualScore * weights.qual +
    concScore * weights.conc
  );

  const getRating = (score: number): string => {
    if (score >= 950) return 'A+';
    if (score >= 900) return 'A';
    if (score >= 850) return 'A-';
    if (score >= 800) return 'B+';
    if (score >= 750) return 'B';
    if (score >= 700) return 'B-';
    if (score >= 650) return 'C+';
    if (score >= 600) return 'C';
    if (score >= 550) return 'C-';
    if (score >= 500) return 'D+';
    if (score >= 400) return 'D';
    return 'D-';
  };

  const record: RiskScoreRecord = {
    pool,
    overallScore: overall,
    rating: getRating(overall),
    scores: {
      assetVolatility: volScore,
      oracleDeviation: oracleScore,
      poolUtilization: utilScore,
      liquidationHistory: liqScore,
      collateralQuality: qualScore,
      concentrationRisk: concScore,
    },
  };

  riskScores.set(pool, record);

  res.json({ success: true, score: record });
});

router.get('/score/:pool', (req: Request, res: Response) => {
  const record = riskScores.get(req.params.pool);
  if (!record) return res.status(404).json({ error: 'No risk score found for pool' });
  res.json({ score: record });
});

router.get('/scores', (req: Request, res: Response) => {
  const scores = Array.from(riskScores.values());
  res.json({ scores });
});

router.get('/history/:pool', (req: Request, res: Response) => {
  const record = riskScores.get(req.params.pool);
  res.json({ scores: record ? [record] : [], pool: req.params.pool });
});

export default router;
