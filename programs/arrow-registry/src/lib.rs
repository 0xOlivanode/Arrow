use anchor_lang::prelude::*;

declare_id!("ARRoWXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX");

pub mod constants {
    pub const PROFILE_SEED: &[u8]    = b"arrow-profile";
    pub const WATCHLIST_SEED: &[u8]  = b"arrow-watchlist";
    pub const FOLLOW_SEED: &[u8]     = b"follow";
    pub const MAX_USERNAME_LEN: usize = 32;
    pub const MAX_WATCHLIST_NAME_LEN: usize = 50;
}

#[program]
pub mod arrow_registry {
    use super::*;

    /// Create a public Arrow profile anchored to this wallet.
    /// Off-chain systems use this PDA to verify ownership.
    pub fn create_profile(
        ctx: Context<CreateProfile>,
        username: String,
        is_public: bool,
    ) -> Result<()> {
        require!(username.len() <= constants::MAX_USERNAME_LEN, ArrowError::UsernameTooLong);
        require!(!username.is_empty(), ArrowError::UsernameEmpty);

        let profile      = &mut ctx.accounts.profile;
        profile.authority       = ctx.accounts.authority.key();
        profile.username        = username.clone();
        profile.is_public       = is_public;
        profile.wallet_count    = 0;
        profile.follower_count  = 0;
        profile.reputation_score = 0;
        profile.created_at      = Clock::get()?.unix_timestamp;
        profile.updated_at      = Clock::get()?.unix_timestamp;
        profile.bump            = ctx.bumps.profile;

        emit!(ProfileCreated {
            authority: profile.authority,
            username,
            is_public,
            timestamp: profile.created_at,
        });

        Ok(())
    }

    /// Update profile visibility. Bio is stored off-chain; only its keccak256 hash is anchored.
    pub fn update_profile(
        ctx: Context<UpdateProfile>,
        is_public: Option<bool>,
        bio_hash: Option<[u8; 32]>,
    ) -> Result<()> {
        let profile = &mut ctx.accounts.profile;

        if let Some(public) = is_public {
            profile.is_public = public;
        }
        if let Some(hash) = bio_hash {
            profile.bio_hash = hash;
        }
        profile.updated_at = Clock::get()?.unix_timestamp;

        Ok(())
    }

    /// Register a watchlist on-chain for provenance.
    /// Actual wallet list is stored off-chain; only the merkle root is anchored here.
    pub fn create_watchlist(
        ctx: Context<CreateWatchlist>,
        watchlist_id: u64,
        name: String,
        is_public: bool,
        wallet_merkle_root: [u8; 32],
    ) -> Result<()> {
        require!(
            name.len() <= constants::MAX_WATCHLIST_NAME_LEN,
            ArrowError::NameTooLong
        );

        let watchlist              = &mut ctx.accounts.watchlist;
        watchlist.authority        = ctx.accounts.authority.key();
        watchlist.watchlist_id     = watchlist_id;
        watchlist.name             = name;
        watchlist.is_public        = is_public;
        watchlist.wallet_count     = 0;
        watchlist.wallet_merkle_root = wallet_merkle_root;
        watchlist.created_at       = Clock::get()?.unix_timestamp;
        watchlist.bump             = ctx.bumps.watchlist;

        let profile             = &mut ctx.accounts.profile;
        profile.wallet_count    = profile.wallet_count.checked_add(1).ok_or(ArrowError::Overflow)?;

        emit!(WatchlistCreated {
            authority: watchlist.authority,
            watchlist_id,
            is_public,
            timestamp: watchlist.created_at,
        });

        Ok(())
    }

    /// Update the merkle root when the off-chain wallet list changes.
    pub fn update_watchlist_root(
        ctx: Context<UpdateWatchlist>,
        new_merkle_root: [u8; 32],
        new_wallet_count: u32,
    ) -> Result<()> {
        let watchlist                  = &mut ctx.accounts.watchlist;
        watchlist.wallet_merkle_root   = new_merkle_root;
        watchlist.wallet_count         = new_wallet_count;
        Ok(())
    }

    /// Follow a public profile — creates an on-chain social graph edge.
    pub fn follow_profile(ctx: Context<FollowProfile>) -> Result<()> {
        let follow                     = &mut ctx.accounts.follow;
        follow.follower                = ctx.accounts.follower.key();
        follow.followee_profile        = ctx.accounts.followee_profile.key();
        follow.created_at              = Clock::get()?.unix_timestamp;
        follow.bump                    = ctx.bumps.follow;

        let followee_profile           = &mut ctx.accounts.followee_profile;
        require!(followee_profile.is_public, ArrowError::ProfileNotPublic);
        followee_profile.follower_count = followee_profile
            .follower_count
            .checked_add(1)
            .ok_or(ArrowError::Overflow)?;

        emit!(ProfileFollowed {
            follower: follow.follower,
            followee: follow.followee_profile,
            timestamp: follow.created_at,
        });

        Ok(())
    }

    /// Unfollow — closes the PDA and refunds rent to the follower.
    pub fn unfollow_profile(ctx: Context<UnfollowProfile>) -> Result<()> {
        let followee_profile           = &mut ctx.accounts.followee_profile;
        followee_profile.follower_count = followee_profile.follower_count.saturating_sub(1);

        emit!(ProfileUnfollowed {
            follower: ctx.accounts.follower.key(),
            followee: followee_profile.key(),
            timestamp: Clock::get()?.unix_timestamp,
        });

        Ok(())
    }
}

// ── Account Structs ─────────────────────────────────────────────────────────

#[account]
#[derive(Default)]
pub struct ArrowProfile {
    pub authority:        Pubkey,    // 32
    pub username:         String,    // 4 + 32
    pub is_public:        bool,      // 1
    pub wallet_count:     u16,       // 2
    pub follower_count:   u32,       // 4
    pub reputation_score: u32,       // 4
    pub bio_hash:         [u8; 32],  // 32
    pub created_at:       i64,       // 8
    pub updated_at:       i64,       // 8
    pub bump:             u8,        // 1
}

impl ArrowProfile {
    pub const LEN: usize = 8 + 32 + (4 + 32) + 1 + 2 + 4 + 4 + 32 + 8 + 8 + 1 + 64; // +64 padding
}

#[account]
#[derive(Default)]
pub struct ArrowWatchlist {
    pub authority:           Pubkey,    // 32
    pub watchlist_id:        u64,       // 8
    pub name:                String,    // 4 + 50
    pub is_public:           bool,      // 1
    pub wallet_count:        u32,       // 4
    pub wallet_merkle_root:  [u8; 32],  // 32
    pub created_at:          i64,       // 8
    pub bump:                u8,        // 1
}

impl ArrowWatchlist {
    pub const LEN: usize = 8 + 32 + 8 + (4 + 50) + 1 + 4 + 32 + 8 + 1 + 32; // +32 padding
}

#[account]
pub struct ProfileFollow {
    pub follower:         Pubkey,  // 32
    pub followee_profile: Pubkey,  // 32
    pub created_at:       i64,     // 8
    pub bump:             u8,      // 1
}

impl ProfileFollow {
    pub const LEN: usize = 8 + 32 + 32 + 8 + 1;
}

// ── Contexts ────────────────────────────────────────────────────────────────

#[derive(Accounts)]
#[instruction(username: String)]
pub struct CreateProfile<'info> {
    #[account(
        init,
        payer = authority,
        space = ArrowProfile::LEN,
        seeds = [constants::PROFILE_SEED, authority.key().as_ref()],
        bump
    )]
    pub profile:        Account<'info, ArrowProfile>,
    #[account(mut)]
    pub authority:      Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct UpdateProfile<'info> {
    #[account(
        mut,
        seeds = [constants::PROFILE_SEED, authority.key().as_ref()],
        bump = profile.bump,
        has_one = authority
    )]
    pub profile:   Account<'info, ArrowProfile>,
    pub authority: Signer<'info>,
}

#[derive(Accounts)]
#[instruction(watchlist_id: u64)]
pub struct CreateWatchlist<'info> {
    #[account(
        init,
        payer = authority,
        space = ArrowWatchlist::LEN,
        seeds = [
            constants::WATCHLIST_SEED,
            authority.key().as_ref(),
            &watchlist_id.to_le_bytes()
        ],
        bump
    )]
    pub watchlist:      Account<'info, ArrowWatchlist>,
    #[account(
        mut,
        seeds = [constants::PROFILE_SEED, authority.key().as_ref()],
        bump = profile.bump,
        has_one = authority
    )]
    pub profile:        Account<'info, ArrowProfile>,
    #[account(mut)]
    pub authority:      Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct UpdateWatchlist<'info> {
    #[account(
        mut,
        seeds = [
            constants::WATCHLIST_SEED,
            authority.key().as_ref(),
            &watchlist.watchlist_id.to_le_bytes()
        ],
        bump = watchlist.bump,
        has_one = authority
    )]
    pub watchlist:  Account<'info, ArrowWatchlist>,
    pub authority:  Signer<'info>,
}

#[derive(Accounts)]
pub struct FollowProfile<'info> {
    #[account(
        init,
        payer = follower,
        space = ProfileFollow::LEN,
        seeds = [
            constants::FOLLOW_SEED,
            follower.key().as_ref(),
            followee_profile.key().as_ref()
        ],
        bump
    )]
    pub follow:           Account<'info, ProfileFollow>,
    #[account(mut)]
    pub followee_profile: Account<'info, ArrowProfile>,
    #[account(mut)]
    pub follower:         Signer<'info>,
    pub system_program:   Program<'info, System>,
}

#[derive(Accounts)]
pub struct UnfollowProfile<'info> {
    #[account(
        mut,
        close = follower,
        seeds = [
            constants::FOLLOW_SEED,
            follower.key().as_ref(),
            followee_profile.key().as_ref()
        ],
        bump = follow.bump,
        has_one = follower
    )]
    pub follow:           Account<'info, ProfileFollow>,
    #[account(mut)]
    pub followee_profile: Account<'info, ArrowProfile>,
    #[account(mut)]
    pub follower:         Signer<'info>,
}

// ── Events ───────────────────────────────────────────────────────────────────

#[event]
pub struct ProfileCreated {
    pub authority: Pubkey,
    pub username:  String,
    pub is_public: bool,
    pub timestamp: i64,
}

#[event]
pub struct WatchlistCreated {
    pub authority:    Pubkey,
    pub watchlist_id: u64,
    pub is_public:    bool,
    pub timestamp:    i64,
}

#[event]
pub struct ProfileFollowed {
    pub follower:  Pubkey,
    pub followee:  Pubkey,
    pub timestamp: i64,
}

#[event]
pub struct ProfileUnfollowed {
    pub follower:  Pubkey,
    pub followee:  Pubkey,
    pub timestamp: i64,
}

// ── Errors ───────────────────────────────────────────────────────────────────

#[error_code]
pub enum ArrowError {
    #[msg("Username exceeds maximum length of 32 characters")]
    UsernameTooLong,
    #[msg("Username cannot be empty")]
    UsernameEmpty,
    #[msg("Name exceeds maximum length")]
    NameTooLong,
    #[msg("Arithmetic overflow")]
    Overflow,
    #[msg("Profile is not public")]
    ProfileNotPublic,
}
