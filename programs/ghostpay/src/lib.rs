use anchor_lang::prelude::*;
use arcium_anchor::prelude::*;
use arcium_client::idl::arcium::types::CallbackAccount;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};

declare_id!("B5jvqCyziBvydWoGLBJLej6dGkVXbGNHg4Js59nbik8X");

const COMP_DEF_OFFSET_WRAP: u32 = comp_def_offset("wrap");
const COMP_DEF_OFFSET_TRANSFER: u32 = comp_def_offset("transfer");
const COMP_DEF_OFFSET_UNWRAP: u32 = comp_def_offset("unwrap");

#[arcium_program]
pub mod ghostpay {
    use super::*;

    pub fn init_comp_defs(ctx: Context<InitCompDefs>) -> Result<()> {
        init_comp_def(ctx.accounts, None, None)?;
        Ok(())
    }

    pub fn wrap(
        ctx: Context<WrapAccounts>,
        computation_offset: u64,
        amount: u64,
        encryption_key: [u8; 32],
        nonce: u128,
    ) -> Result<()> {
        let cpi_accounts = Transfer {
            from: ctx.accounts.user_token_account.to_account_info(),
            to: ctx.accounts.vault_token_account.to_account_info(),
            authority: ctx.accounts.payer.to_account_info(),
        };
        token::transfer(CpiContext::new(ctx.accounts.token_program.to_account_info(), cpi_accounts), amount)?;

        let args = ArgBuilder::new()
            .plaintext_u64(amount)
            .x25519_pubkey(encryption_key)
            .plaintext_u128(nonce)
            .build();

        ctx.accounts.sign_pda_account.bump = ctx.bumps.sign_pda_account;

        queue_computation(
            ctx.accounts,
            computation_offset,
            args,
            None,
            vec![WrapCallback::callback_ix(
                computation_offset,
                &ctx.accounts.mxe_account,
                &[CallbackAccount { pubkey: ctx.accounts.encrypted_balance_account.key(), is_writable: true }]
            )?],
            1, 0,
        )?;
        Ok(())
    }

    #[arcium_callback(encrypted_ix = "wrap")]
    pub fn wrap_callback(ctx: Context<WrapCallback>, output: SignedComputationOutputs<WrapOutput>) -> Result<()> {
        let result = match output.verify_output(&ctx.accounts.cluster_account, &ctx.accounts.computation_account) {
            Ok(WrapOutput { field_0 }) => field_0,
            Err(_) => return Err(ErrorCode::AbortedComputation.into()),
        };

        ctx.accounts.encrypted_balance_account.encrypted_balance = result.ciphertexts[0];
        ctx.accounts.encrypted_balance_account.nonce = result.nonce;
        ctx.accounts.encrypted_balance_account.encryption_key = result.encryption_key;
        Ok(())
    }

    pub fn transfer_payroll(
        ctx: Context<TransferPayrollAccounts>,
        computation_offset: u64,
        amount: u64,
    ) -> Result<()> {
        let args = ArgBuilder::new()
            .x25519_pubkey(ctx.accounts.sender_account.encryption_key)
            .plaintext_u128(ctx.accounts.sender_account.nonce)
            .encrypted_u64(ctx.accounts.sender_account.encrypted_balance)
            .x25519_pubkey(ctx.accounts.receiver_account.encryption_key)
            .plaintext_u128(ctx.accounts.receiver_account.nonce)
            .encrypted_u64(ctx.accounts.receiver_account.encrypted_balance)
            .plaintext_u64(amount)
            .build();

        ctx.accounts.sign_pda_account.bump = ctx.bumps.sign_pda_account;

        queue_computation(
            ctx.accounts,
            computation_offset,
            args,
            None,
            vec![TransferCallback::callback_ix(
                computation_offset,
                &ctx.accounts.mxe_account,
                &[
                    CallbackAccount { pubkey: ctx.accounts.sender_account.key(), is_writable: true },
                    CallbackAccount { pubkey: ctx.accounts.receiver_account.key(), is_writable: true },
                ]
            )?],
            1, 0,
        )?;
        Ok(())
    }

    #[arcium_callback(encrypted_ix = "transfer")]
    pub fn transfer_callback(ctx: Context<TransferCallback>, output: SignedComputationOutputs<TransferOutput>) -> Result<()> {
        let result = match output.verify_output(&ctx.accounts.cluster_account, &ctx.accounts.computation_account) {
            Ok(TransferOutput { field_0 }) => field_0,
            Err(_) => return Err(ErrorCode::AbortedComputation.into()),
        };

        if result.field_0 == 1 {
            ctx.accounts.sender_account.nonce = result.field_1.nonce;
            ctx.accounts.sender_account.encrypted_balance = result.field_1.ciphertexts[0];
            ctx.accounts.receiver_account.nonce = result.field_2.nonce;
            ctx.accounts.receiver_account.encrypted_balance = result.field_2.ciphertexts[0];
        }
        Ok(())
    }

    pub fn unwrap_payroll(ctx: Context<UnwrapPayrollAccounts>, computation_offset: u64, amount: u64) -> Result<()> {
        let args = ArgBuilder::new()
            .x25519_pubkey(ctx.accounts.encrypted_balance_account.encryption_key)
            .plaintext_u128(ctx.accounts.encrypted_balance_account.nonce)
            .encrypted_u64(ctx.accounts.encrypted_balance_account.encrypted_balance)
            .plaintext_u64(amount)
            .build();

        ctx.accounts.sign_pda_account.bump = ctx.bumps.sign_pda_account;

        queue_computation(
            ctx.accounts,
            computation_offset,
            args,
            None,
            vec![UnwrapCallback::callback_ix(
                computation_offset,
                &ctx.accounts.mxe_account,
                &[
                    CallbackAccount { pubkey: ctx.accounts.encrypted_balance_account.key(), is_writable: true },
                    CallbackAccount { pubkey: ctx.accounts.user_token_account.key(), is_writable: true },
                    CallbackAccount { pubkey: ctx.accounts.vault_token_account.key(), is_writable: true },
                ]
            )?],
            1, 0,
        )?;
        Ok(())
    }

    #[arcium_callback(encrypted_ix = "unwrap")]
    pub fn unwrap_callback(ctx: Context<UnwrapCallback>, output: SignedComputationOutputs<UnwrapOutput>) -> Result<()> {
        let result = match output.verify_output(&ctx.accounts.cluster_account, &ctx.accounts.computation_account) {
            Ok(UnwrapOutput { field_0 }) => field_0,
            Err(_) => return Err(ErrorCode::AbortedComputation.into()),
        };

        if result.field_0 == 1 {
            let amount_to_release = result.field_1;
            ctx.accounts.encrypted_balance_account.nonce = result.field_2.nonce;
            ctx.accounts.encrypted_balance_account.encrypted_balance = result.field_2.ciphertexts[0];

            let seeds = &[b"vault".as_ref(), &[ctx.bumps.vault_authority]];
            let signer = &[&seeds[..]];
            let cpi_accounts = Transfer {
                from: ctx.accounts.vault_token_account.to_account_info(),
                to: ctx.accounts.user_token_account.to_account_info(),
                authority: ctx.accounts.vault_authority.to_account_info(),
            };
            token::transfer(
                CpiContext::new_with_signer(ctx.accounts.token_program.to_account_info(), cpi_accounts, signer),
                amount_to_release
            )?;
        }
        Ok(())
    }
}

// --- ACCOUNT STRUCTS (ALL HEAVY ARCIUM ACCOUNTS BOXED) ---

#[init_computation_definition_accounts("transfer", payer)]
#[derive(Accounts)]
pub struct InitCompDefs<'info> {
    #[account(mut)] pub payer: Signer<'info>,
    #[account(mut, address = derive_mxe_pda!())] pub mxe_account: Box<Account<'info, MXEAccount>>,
    /// CHECK: Initialized via CPI
    #[account(mut)] pub comp_def_account: UncheckedAccount<'info>,
    pub arcium_program: Program<'info, Arcium>,
    pub system_program: Program<'info, System>,
}

#[queue_computation_accounts("wrap", payer)]
#[derive(Accounts)]
#[instruction(computation_offset: u64)]
pub struct WrapAccounts<'info> {
    #[account(mut)] pub payer: Signer<'info>,
    #[account(init_if_needed, space = 9, payer = payer, seeds = [&SIGN_PDA_SEED], bump, address = derive_sign_pda!())]
    pub sign_pda_account: Box<Account<'info, ArciumSignerAccount>>,
    #[account(address = derive_mxe_pda!())] pub mxe_account: Box<Account<'info, MXEAccount>>,
    /// CHECK: Arcium
    #[account(mut, address = derive_mempool_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub mempool_account: UncheckedAccount<'info>,
    /// CHECK: Arcium
    #[account(mut, address = derive_execpool_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub executing_pool: UncheckedAccount<'info>,
    /// CHECK: Arcium
    #[account(mut, address = derive_comp_pda!(computation_offset, mxe_account, ErrorCode::ClusterNotSet))] pub computation_account: UncheckedAccount<'info>,
    #[account(address = derive_comp_def_pda!(COMP_DEF_OFFSET_WRAP))] pub comp_def_account: Box<Account<'info, ComputationDefinitionAccount>>,
    #[account(mut, address = derive_cluster_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub cluster_account: Box<Account<'info, Cluster>>,
    #[account(mut, address = ARCIUM_FEE_POOL_ACCOUNT_ADDRESS)] pub pool_account: Box<Account<'info, FeePool>>,
    #[account(mut, address = ARCIUM_CLOCK_ACCOUNT_ADDRESS)] pub clock_account: Box<Account<'info, ClockAccount>>,
    pub system_program: Program<'info, System>,
    pub arcium_program: Program<'info, Arcium>,
    #[account(mut)] pub user_token_account: Account<'info, TokenAccount>,
    #[account(mut)] pub vault_token_account: Account<'info, TokenAccount>,
    #[account(init_if_needed, payer = payer, space = 8 + 32 + 16 + 32, seeds = [b"balance", payer.key().as_ref()], bump)]
    pub encrypted_balance_account: Account<'info, EncryptedBalance>,
    pub token_program: Program<'info, Token>,
}

#[callback_accounts("wrap")]
#[derive(Accounts)]
pub struct WrapCallback<'info> {
    pub arcium_program: Program<'info, Arcium>,
    #[account(address = derive_comp_def_pda!(COMP_DEF_OFFSET_WRAP))] pub comp_def_account: Box<Account<'info, ComputationDefinitionAccount>>,
    #[account(address = derive_mxe_pda!())] pub mxe_account: Box<Account<'info, MXEAccount>>,
    /// CHECK: Arcium
    pub computation_account: UncheckedAccount<'info>,
    #[account(address = derive_cluster_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub cluster_account: Box<Account<'info, Cluster>>,
    /// CHECK: Sysvar
    #[account(address = anchor_lang::solana_program::sysvar::instructions::ID)] pub instructions_sysvar: AccountInfo<'info>,
    #[account(mut)] pub encrypted_balance_account: Account<'info, EncryptedBalance>,
}

#[queue_computation_accounts("transfer", payer)]
#[derive(Accounts)]
#[instruction(computation_offset: u64)]
pub struct TransferPayrollAccounts<'info> {
    #[account(mut)] pub payer: Signer<'info>,
    #[account(init_if_needed, space = 9, payer = payer, seeds = [&SIGN_PDA_SEED], bump, address = derive_sign_pda!())]
    pub sign_pda_account: Box<Account<'info, ArciumSignerAccount>>,
    #[account(address = derive_mxe_pda!())] pub mxe_account: Box<Account<'info, MXEAccount>>,
    /// CHECK: Arcium
    #[account(mut, address = derive_mempool_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub mempool_account: UncheckedAccount<'info>,
    /// CHECK: Arcium
    #[account(mut, address = derive_execpool_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub executing_pool: UncheckedAccount<'info>,
    /// CHECK: Arcium
    #[account(mut, address = derive_comp_pda!(computation_offset, mxe_account, ErrorCode::ClusterNotSet))] pub computation_account: UncheckedAccount<'info>,
    #[account(address = derive_comp_def_pda!(COMP_DEF_OFFSET_TRANSFER))] pub comp_def_account: Box<Account<'info, ComputationDefinitionAccount>>,
    #[account(mut, address = derive_cluster_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub cluster_account: Box<Account<'info, Cluster>>,
    #[account(mut, address = ARCIUM_FEE_POOL_ACCOUNT_ADDRESS)] pub pool_account: Box<Account<'info, FeePool>>,
    #[account(mut, address = ARCIUM_CLOCK_ACCOUNT_ADDRESS)] pub clock_account: Box<Account<'info, ClockAccount>>,
    pub system_program: Program<'info, System>,
    pub arcium_program: Program<'info, Arcium>,
    #[account(mut)] pub sender_account: Account<'info, EncryptedBalance>,
    #[account(mut)] pub receiver_account: Account<'info, EncryptedBalance>,
}

#[callback_accounts("transfer")]
#[derive(Accounts)]
pub struct TransferCallback<'info> {
    pub arcium_program: Program<'info, Arcium>,
    #[account(address = derive_comp_def_pda!(COMP_DEF_OFFSET_TRANSFER))] pub comp_def_account: Box<Account<'info, ComputationDefinitionAccount>>,
    #[account(address = derive_mxe_pda!())] pub mxe_account: Box<Account<'info, MXEAccount>>,
    /// CHECK: Arcium
    pub computation_account: UncheckedAccount<'info>,
    #[account(address = derive_cluster_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub cluster_account: Box<Account<'info, Cluster>>,
    /// CHECK: Sysvar
    #[account(address = anchor_lang::solana_program::sysvar::instructions::ID)] pub instructions_sysvar: AccountInfo<'info>,
    #[account(mut)] pub sender_account: Account<'info, EncryptedBalance>,
    #[account(mut)] pub receiver_account: Account<'info, EncryptedBalance>,
}

#[queue_computation_accounts("unwrap", payer)]
#[derive(Accounts)]
#[instruction(computation_offset: u64)]
pub struct UnwrapPayrollAccounts<'info> {
    #[account(mut)] pub payer: Signer<'info>,
    #[account(init_if_needed, space = 9, payer = payer, seeds = [&SIGN_PDA_SEED], bump, address = derive_sign_pda!())]
    pub sign_pda_account: Box<Account<'info, ArciumSignerAccount>>,
    #[account(address = derive_mxe_pda!())] pub mxe_account: Box<Account<'info, MXEAccount>>,
    /// CHECK: Arcium
    #[account(mut, address = derive_mempool_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub mempool_account: UncheckedAccount<'info>,
    /// CHECK: Arcium
    #[account(mut, address = derive_execpool_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub executing_pool: UncheckedAccount<'info>,
    /// CHECK: Arcium
    #[account(mut, address = derive_comp_pda!(computation_offset, mxe_account, ErrorCode::ClusterNotSet))] pub computation_account: UncheckedAccount<'info>,
    #[account(address = derive_comp_def_pda!(COMP_DEF_OFFSET_UNWRAP))] pub comp_def_account: Box<Account<'info, ComputationDefinitionAccount>>,
    #[account(mut, address = derive_cluster_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub cluster_account: Box<Account<'info, Cluster>>,
    #[account(mut, address = ARCIUM_FEE_POOL_ACCOUNT_ADDRESS)] pub pool_account: Box<Account<'info, FeePool>>,
    #[account(mut, address = ARCIUM_CLOCK_ACCOUNT_ADDRESS)] pub clock_account: Box<Account<'info, ClockAccount>>,
    pub system_program: Program<'info, System>,
    pub arcium_program: Program<'info, Arcium>,
    #[account(mut)] pub encrypted_balance_account: Account<'info, EncryptedBalance>,
    #[account(mut)] pub user_token_account: Account<'info, TokenAccount>,
    #[account(mut)] pub vault_token_account: Account<'info, TokenAccount>,
    /// CHECK: Authority
    #[account(seeds = [b"vault"], bump)] pub vault_authority: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
}

#[callback_accounts("unwrap")]
#[derive(Accounts)]
pub struct UnwrapCallback<'info> {
    pub arcium_program: Program<'info, Arcium>,
    #[account(address = derive_comp_def_pda!(COMP_DEF_OFFSET_UNWRAP))] pub comp_def_account: Box<Account<'info, ComputationDefinitionAccount>>,
    #[account(address = derive_mxe_pda!())] pub mxe_account: Box<Account<'info, MXEAccount>>,
    /// CHECK: Arcium
    pub computation_account: UncheckedAccount<'info>,
    #[account(address = derive_cluster_pda!(mxe_account, ErrorCode::ClusterNotSet))] pub cluster_account: Box<Account<'info, Cluster>>,
    /// CHECK: Sysvar
    #[account(address = anchor_lang::solana_program::sysvar::instructions::ID)] pub instructions_sysvar: AccountInfo<'info>,
    #[account(mut)] pub encrypted_balance_account: Account<'info, EncryptedBalance>,
    #[account(mut)] pub user_token_account: Account<'info, TokenAccount>,
    #[account(mut)] pub vault_token_account: Account<'info, TokenAccount>,
    /// CHECK: Authority
    #[account(seeds = [b"vault"], bump)] pub vault_authority: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
}

#[account]
pub struct EncryptedBalance {
    pub encrypted_balance: [u8; 32],
    pub nonce: u128,
    pub encryption_key: [u8; 32],
}

#[error_code]
pub enum ErrorCode {
    #[msg("Aborted")] AbortedComputation,
    #[msg("No Cluster")] ClusterNotSet,
}