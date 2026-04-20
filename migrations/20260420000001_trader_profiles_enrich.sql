-- Add enrichment columns for PolyVision score data and category tagging
ALTER TABLE trader_profiles
    ADD COLUMN IF NOT EXISTS primary_category TEXT NOT NULL DEFAULT 'OVERALL',
    ADD COLUMN IF NOT EXISTS profit_factor NUMERIC,
    ADD COLUMN IF NOT EXISTS roi_percent NUMERIC,
    ADD COLUMN IF NOT EXISTS tier TEXT,
    ADD COLUMN IF NOT EXISTS red_flags TEXT[] DEFAULT '{}',
    ADD COLUMN IF NOT EXISTS recommendation TEXT,
    ADD COLUMN IF NOT EXISTS track_record_days INTEGER,
    ADD COLUMN IF NOT EXISTS copiers_count INTEGER NOT NULL DEFAULT 0;

-- Rename old 'category' to avoid confusion (it was the leaderboard fetch category)
-- primary_category = the specific industry category the trader is best known for
-- category stays as-is for backward compat (the fetch source)

CREATE INDEX IF NOT EXISTS idx_trader_profiles_primary_category ON trader_profiles(primary_category);
CREATE INDEX IF NOT EXISTS idx_trader_profiles_roi ON trader_profiles(roi_percent DESC NULLS LAST);
CREATE INDEX IF NOT EXISTS idx_trader_profiles_win_rate ON trader_profiles(win_rate DESC NULLS LAST);
CREATE INDEX IF NOT EXISTS idx_trader_profiles_sharpe ON trader_profiles(sharpe_ratio DESC NULLS LAST);
CREATE INDEX IF NOT EXISTS idx_trader_profiles_copiers ON trader_profiles(copiers_count DESC);
CREATE INDEX IF NOT EXISTS idx_trader_profiles_copy_score ON trader_profiles(copy_score DESC NULLS LAST);
