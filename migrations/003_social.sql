-- Social features and feed optimization

-- Trigger: keep follower_count in sync on profiles table
CREATE OR REPLACE FUNCTION sync_follower_count()
RETURNS TRIGGER AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        UPDATE profiles SET follower_count = follower_count + 1 WHERE id = NEW.followee_id;
    ELSIF TG_OP = 'DELETE' THEN
        UPDATE profiles SET follower_count = GREATEST(follower_count - 1, 0) WHERE id = OLD.followee_id;
    END IF;
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_sync_follower_count
AFTER INSERT OR DELETE ON profile_follows
FOR EACH ROW EXECUTE FUNCTION sync_follower_count();

-- Index to speed up social feed queries
CREATE INDEX idx_txns_from_time ON transactions(from_address, block_time DESC)
    INCLUDE (tx_type, usd_value, to_address);

-- Leaderboard view: top profiles by portfolio value
CREATE VIEW leaderboard AS
SELECT
    p.id,
    p.username,
    p.reputation_score,
    p.follower_count,
    ps.total_usd_value,
    ps.snapshot_at
FROM profiles p
JOIN LATERAL (
    SELECT total_usd_value, snapshot_at
    FROM portfolio_snapshots
    WHERE profile_id = p.id
    ORDER BY snapshot_at DESC
    LIMIT 1
) ps ON true
WHERE p.is_public = true
ORDER BY ps.total_usd_value DESC;
