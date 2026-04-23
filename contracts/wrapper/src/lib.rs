//! # SoroMint Wrapper Contract
//!
//! Wraps any SAC (Stellar Asset Contract) token — including native XLM — into
//! the SoroMint standard, adding:
//!
//! - **Pause / unpause** via `soromint-lifecycle`
//! - **Configurable transfer fee** (basis-points, capped at 10 %)
//! - **Admin-controlled metadata** (name, symbol, metadata hash)
//! - **Standard `TokenInterface`** so wrapped tokens are drop-in compatible
//!
//! ## Wrap / Unwrap flow
//!
//! ```text
//! User ──wrap(amount)──► [Wrapper holds underlying SAC]
//!                              │
//!                    1:1 wrapped tokens minted to user
//!
//! User ──unwrap(amount)──► wrapped tokens burned
//!                              │
//!                    underlying SAC returned to user
//! ```
//!
//! The wrapper always holds a 1:1 reserve of the underlying token.

#![no_std]

mod events;

#[cfg(test)]
mod test;

use soroban_sdk::{
    contract, contractimpl, contracttype, token::TokenInterface, Address, Env, String,
};

// ── Storage keys ─────────────────────────────────────────────────────────────

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    /// Contract administrator.
    Admin,
    /// Address of the underlying SAC / token being wrapped.
    Underlying,
    /// Wrapped-token name.
    Name,
    /// Wrapped-token symbol.
    Symbol,
    /// Wrapped-token decimals (mirrors underlying).
    Decimals,
    /// Total wrapped supply.
    Supply,
    /// Per-address wrapped balance.
    Balance(Address),
    /// Spender allowances.
    Allowance(Address, Address),
    /// Optional IPFS / content-addressed metadata hash.
    MetadataHash,
    /// Transfer-fee configuration.
    FeeConfig,
}

// ── Types ─────────────────────────────────────────────────────────────────────

/// Transfer-fee configuration (mirrors `soromint-token`).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeConfig {
    pub enabled: bool,
    /// Basis points (100 = 1 %, max 1000 = 10 %).
    pub fee_bps: u32,
    pub treasury: Address,
}

// ── Contract ──────────────────────────────────────────────────────────────────

#[contract]
pub struct SoroMintWrapper;

#[contractimpl]
impl SoroMintWrapper {
    // ── Internal helpers ──────────────────────────────────────────────────────

    fn read_balance(e: &Env, id: &Address) -> i128 {
        e.storage()
            .persistent()
            .get(&DataKey::Balance(id.clone()))
            .unwrap_or(0)
    }

    fn write_balance(e: &Env, id: &Address, balance: i128) {
        e.storage()
            .persistent()
            .set(&DataKey::Balance(id.clone()), &balance);
    }

    fn read_allowance(e: &Env, from: &Address, spender: &Address) -> i128 {
        e.storage()
            .persistent()
            .get(&DataKey::Allowance(from.clone(), spender.clone()))
            .unwrap_or(0)
    }

    fn write_allowance(e: &Env, from: &Address, spender: &Address, amount: i128) {
        e.storage()
            .persistent()
            .set(&DataKey::Allowance(from.clone(), spender.clone()), &amount);
    }

    /// Move wrapped balances, applying the optional transfer fee.
    fn move_balance(e: &Env, from: &Address, to: &Address, amount: i128) {
        let from_bal = Self::read_balance(e, from);
        if from_bal < amount {
            panic!("insufficient balance");
        }
        if from == to {
            return;
        }

        let mut receive = amount;

        // Apply fee if configured
        if let Some(cfg) = e
            .storage()
            .instance()
            .get::<_, FeeConfig>(&DataKey::FeeConfig)
        {
            if cfg.enabled && cfg.fee_bps > 0 {
                let fee = amount
                    .checked_mul(cfg.fee_bps as i128)
                    .unwrap()
                    .checked_div(10_000)
                    .unwrap();
                if fee > 0 {
                    let tb = Self::read_balance(e, &cfg.treasury);
                    Self::write_balance(e, &cfg.treasury, tb + fee);
                    receive -= fee;
                    events::emit_fee_collected(e, from, &cfg.treasury, fee);
                }
            }
        }

        Self::write_balance(e, from, from_bal - amount);
        let to_bal = Self::read_balance(e, to);
        Self::write_balance(e, to, to_bal + receive);
    }

    /// Transfer `amount` of the underlying SAC from `from` to `to`.
    fn transfer_underlying(e: &Env, from: &Address, to: &Address, amount: i128) {
        let underlying: Address = e
            .storage()
            .instance()
            .get(&DataKey::Underlying)
            .unwrap();
        let args = soroban_sdk::vec![
            e,
            from.clone().into(),
            to.clone().into(),
            amount.into(),
        ];
        e.invoke_contract::<()>(&underlying, &soroban_sdk::Symbol::new(e, "transfer"), args);
    }

    // ── Initialisation ────────────────────────────────────────────────────────

    /// Initialise the wrapper.
    ///
    /// # Arguments
    /// * `admin`      – Administrator address.
    /// * `underlying` – Address of the SAC token to wrap (e.g. native XLM SAC).
    /// * `decimals`   – Decimal precision (should match the underlying token).
    /// * `name`       – Human-readable name for the wrapped token.
    /// * `symbol`     – Ticker symbol for the wrapped token.
    ///
    /// # Panics
    /// Panics if already initialised.
    pub fn initialize(
        e: Env,
        admin: Address,
        underlying: Address,
        decimals: u32,
        name: String,
        symbol: String,
    ) {
        if e.storage().instance().has(&DataKey::Admin) {
            panic!("already initialized");
        }
        e.storage().instance().set(&DataKey::Admin, &admin);
        e.storage().instance().set(&DataKey::Underlying, &underlying);
        e.storage().instance().set(&DataKey::Decimals, &decimals);
        e.storage().instance().set(&DataKey::Name, &name);
        e.storage().instance().set(&DataKey::Symbol, &symbol);
        e.storage().instance().set(&DataKey::Supply, &0i128);

        events::emit_initialized(&e, &admin, &underlying, &name, &symbol);
    }

    // ── Wrap / Unwrap ─────────────────────────────────────────────────────────

    /// Deposit `amount` of the underlying token and receive an equal amount of
    /// wrapped tokens.
    ///
    /// # Authorization
    /// `caller` must authorise the transaction (the wrapper will pull the
    /// underlying from `caller` via `transfer`).
    pub fn wrap(e: Env, caller: Address, amount: i128) {
        soromint_lifecycle::require_not_paused(&e);
        caller.require_auth();
        if amount <= 0 {
            panic!("amount must be positive");
        }

        // Pull underlying from caller into this contract
        Self::transfer_underlying(&e, &caller, &e.current_contract_address(), amount);

        // Mint wrapped tokens 1:1
        let bal = Self::read_balance(&e, &caller);
        Self::write_balance(&e, &caller, bal + amount);

        let supply: i128 = e.storage().instance().get(&DataKey::Supply).unwrap_or(0);
        e.storage()
            .instance()
            .set(&DataKey::Supply, &(supply + amount));

        events::emit_wrapped(&e, &caller, amount, bal + amount);
    }

    /// Burn `amount` of wrapped tokens and receive the underlying back.
    ///
    /// # Authorization
    /// `caller` must authorise the transaction.
    pub fn unwrap(e: Env, caller: Address, amount: i128) {
        soromint_lifecycle::require_not_paused(&e);
        caller.require_auth();
        if amount <= 0 {
            panic!("amount must be positive");
        }

        let bal = Self::read_balance(&e, &caller);
        if bal < amount {
            panic!("insufficient wrapped balance");
        }

        // Burn wrapped tokens
        Self::write_balance(&e, &caller, bal - amount);
        let supply: i128 = e.storage().instance().get(&DataKey::Supply).unwrap_or(0);
        e.storage()
            .instance()
            .set(&DataKey::Supply, &(supply - amount));

        // Return underlying to caller
        Self::transfer_underlying(&e, &e.current_contract_address(), &caller, amount);

        events::emit_unwrapped(&e, &caller, amount, bal - amount);
    }

    // ── SoroMint-specific features ────────────────────────────────────────────

    /// Configure the transfer fee.
    ///
    /// # Arguments
    /// * `enabled`  – Whether the fee is active.
    /// * `fee_bps`  – Fee in basis points (max 1000 = 10 %).
    /// * `treasury` – Address that receives collected fees.
    pub fn set_fee_config(e: Env, enabled: bool, fee_bps: u32, treasury: Address) {
        let admin: Address = e.storage().instance().get(&DataKey::Admin).unwrap();
        admin.require_auth();
        if fee_bps > 1000 {
            panic!("fee exceeds 10% cap");
        }
        let cfg = FeeConfig { enabled, fee_bps, treasury: treasury.clone() };
        e.storage().instance().set(&DataKey::FeeConfig, &cfg);
        events::emit_fee_config_updated(&e, &admin, enabled, fee_bps, &treasury);
    }

    /// Return the current fee configuration, if any.
    pub fn fee_config(e: Env) -> Option<FeeConfig> {
        e.storage().instance().get(&DataKey::FeeConfig)
    }

    /// Pause all mutating operations.
    pub fn pause(e: Env) {
        let admin: Address = e.storage().instance().get(&DataKey::Admin).unwrap();
        soromint_lifecycle::pause(e, admin);
    }

    /// Resume operations after a pause.
    pub fn unpause(e: Env) {
        let admin: Address = e.storage().instance().get(&DataKey::Admin).unwrap();
        soromint_lifecycle::unpause(e, admin);
    }

    /// Update the wrapped-token name and symbol.
    pub fn update_metadata(e: Env, new_name: String, new_symbol: String) {
        let admin: Address = e.storage().instance().get(&DataKey::Admin).unwrap();
        admin.require_auth();
        e.storage().instance().set(&DataKey::Name, &new_name);
        e.storage().instance().set(&DataKey::Symbol, &new_symbol);
        events::emit_metadata_updated(&e, &admin, &new_name, &new_symbol);
    }

    /// Store an IPFS / content-addressed metadata hash.
    pub fn set_metadata_hash(e: Env, hash: String) {
        let admin: Address = e.storage().instance().get(&DataKey::Admin).unwrap();
        admin.require_auth();
        e.storage().instance().set(&DataKey::MetadataHash, &hash);
    }

    /// Return the stored metadata hash, if any.
    pub fn metadata_hash(e: Env) -> Option<String> {
        e.storage().instance().get(&DataKey::MetadataHash)
    }

    /// Transfer admin ownership.
    pub fn transfer_ownership(e: Env, new_admin: Address) {
        let admin: Address = e.storage().instance().get(&DataKey::Admin).unwrap();
        admin.require_auth();
        e.storage().instance().set(&DataKey::Admin, &new_admin);
        events::emit_ownership_transfer(&e, &admin, &new_admin);
    }

    // ── Queries ───────────────────────────────────────────────────────────────

    /// Total wrapped supply.
    pub fn supply(e: Env) -> i128 {
        e.storage().instance().get(&DataKey::Supply).unwrap_or(0)
    }

    /// Address of the underlying SAC token.
    pub fn underlying(e: Env) -> Address {
        e.storage().instance().get(&DataKey::Underlying).unwrap()
    }

    /// Contract version.
    pub fn version(e: Env) -> String {
        String::from_str(&e, "1.0.0")
    }

    /// Health status.
    pub fn status(e: Env) -> String {
        String::from_str(&e, "alive")
    }
}

// ── TokenInterface ────────────────────────────────────────────────────────────

#[contractimpl]
impl TokenInterface for SoroMintWrapper {
    fn allowance(e: Env, from: Address, spender: Address) -> i128 {
        Self::read_allowance(&e, &from, &spender)
    }

    fn approve(e: Env, from: Address, spender: Address, amount: i128, _expiration_ledger: u32) {
        from.require_auth();
        if amount < 0 {
            panic!("approval amount must be non-negative");
        }
        Self::write_allowance(&e, &from, &spender, amount);
        events::emit_approve(&e, &from, &spender, amount);
    }

    fn balance(e: Env, id: Address) -> i128 {
        Self::read_balance(&e, &id)
    }

    fn transfer(e: Env, from: Address, to: Address, amount: i128) {
        soromint_lifecycle::require_not_paused(&e);
        from.require_auth();
        if amount <= 0 {
            panic!("transfer amount must be positive");
        }
        Self::move_balance(&e, &from, &to, amount);
        events::emit_transfer(&e, &from, &to, amount);
    }

    fn transfer_from(e: Env, spender: Address, from: Address, to: Address, amount: i128) {
        soromint_lifecycle::require_not_paused(&e);
        spender.require_auth();
        if amount <= 0 {
            panic!("transfer amount must be positive");
        }
        let al = Self::read_allowance(&e, &from, &spender);
        if al < amount {
            panic!("insufficient allowance");
        }
        Self::move_balance(&e, &from, &to, amount);
        Self::write_allowance(&e, &from, &spender, al - amount);
        events::emit_transfer(&e, &from, &to, amount);
    }

    fn burn(e: Env, from: Address, amount: i128) {
        soromint_lifecycle::require_not_paused(&e);
        from.require_auth();
        if amount <= 0 {
            panic!("burn amount must be positive");
        }
        let bal = Self::read_balance(&e, &from);
        if bal < amount {
            panic!("insufficient balance");
        }
        Self::write_balance(&e, &from, bal - amount);
        let supply: i128 = e.storage().instance().get(&DataKey::Supply).unwrap_or(0);
        e.storage()
            .instance()
            .set(&DataKey::Supply, &(supply - amount));
    }

    fn burn_from(e: Env, spender: Address, from: Address, amount: i128) {
        soromint_lifecycle::require_not_paused(&e);
        spender.require_auth();
        if amount <= 0 {
            panic!("burn amount must be positive");
        }
        let al = Self::read_allowance(&e, &from, &spender);
        if al < amount {
            panic!("insufficient allowance");
        }
        let bal = Self::read_balance(&e, &from);
        if bal < amount {
            panic!("insufficient balance");
        }
        Self::write_allowance(&e, &from, &spender, al - amount);
        Self::write_balance(&e, &from, bal - amount);
        let supply: i128 = e.storage().instance().get(&DataKey::Supply).unwrap_or(0);
        e.storage()
            .instance()
            .set(&DataKey::Supply, &(supply - amount));
    }

    fn decimals(e: Env) -> u32 {
        e.storage()
            .instance()
            .get(&DataKey::Decimals)
            .unwrap_or(7)
    }

    fn name(e: Env) -> String {
        e.storage()
            .instance()
            .get(&DataKey::Name)
            .unwrap_or_else(|| String::from_str(&e, "Wrapped Token"))
    }

    fn symbol(e: Env) -> String {
        e.storage()
            .instance()
            .get(&DataKey::Symbol)
            .unwrap_or_else(|| String::from_str(&e, "wTKN"))
    }
}
