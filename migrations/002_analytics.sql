-- Additional analytics indexes and views

-- Wallet activity summary view (used by behavior analysis)
CREATE VIEW wallet_activity_summary AS
SELECT
    w.address,
    w.chain,
    w.profile_id,
    COUNT(DISTINCT t.tx_hash)                                      AS total_txns_90d,
    COUNT(DISTINCT t.tx_hash) FILTER (WHERE t.tx_type = 'SWAP')   AS swaps_90d,
    COUNT(DISTINCT t.tx_hash) FILTER (WHERE t.tx_type LIKE 'NFT_%') AS nft_txns_90d,
    COALESCE(AVG(t.usd_value), 0)                                  AS avg_txn_usd_90d,
    COALESCE(MAX(t.usd_value), 0)                                  AS max_txn_usd_90d,
    COUNT(DISTINCT DATE_TRUNC('day', t.block_time))                AS active_days_90d
FROM wallets w
LEFT JOIN transactions t
    ON (t.from_address = w.address OR t.to_address = w.address)
    AND t.chain = w.chain
    AND t.block_time > NOW() - INTERVAL '90 days'
GROUP BY w.address, w.chain, w.profile_id;

-- Profile reputation score computation (updated by analytics service)
CREATE OR REPLACE FUNCTION update_reputation_score(p_profile_id UUID)
RETURNS void AS $$
DECLARE
    score INTEGER := 0;
    wallet_count INTEGER;
    verified_count INTEGER;
    follower_count INTEGER;
BEGIN
    SELECT COUNT(*), COUNT(*) FILTER (WHERE verified_at IS NOT NULL)
    INTO wallet_count, verified_count
    FROM wallets WHERE profile_id = p_profile_id;

    SELECT COUNT(*) INTO follower_count
    FROM profile_follows WHERE followee_id = p_profile_id;

    -- Simple scoring: verified wallets + followers
    score := (verified_count * 10) + LEAST(follower_count, 100);

    UPDATE profiles SET reputation_score = score WHERE id = p_profile_id;
END;
$$ LANGUAGE plpgsql;
