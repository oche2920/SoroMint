//! Events emitted by the SoroMint Wrapper contract.

use soroban_sdk::{symbol_short, Address, Env, String};

/// Emitted when the wrapper is initialized.
pub fn emit_initialized(e: &Env, admin: &Address, underlying: &Address, name: &String, symbol: &String) {
    e.events().publish(
        (symbol_short!("wrap_init"), admin.clone()),
        (underlying.clone(), name.clone(), symbol.clone()),
    );
}

/// Emitted when a user wraps (deposits) underlying tokens.
pub fn emit_wrapped(e: &Env, caller: &Address, amount: i128, new_balance: i128) {
    e.events().publish(
        (symbol_short!("wrapped"), caller.clone()),
        (amount, new_balance),
    );
}

/// Emitted when a user unwraps (withdraws) underlying tokens.
pub fn emit_unwrapped(e: &Env, caller: &Address, amount: i128, new_balance: i128) {
    e.events().publish(
        (symbol_short!("unwrapped"), caller.clone()),
        (amount, new_balance),
    );
}

/// Emitted on a standard token transfer.
pub fn emit_transfer(e: &Env, from: &Address, to: &Address, amount: i128) {
    e.events().publish(
        (symbol_short!("transfer"), from.clone(), to.clone()),
        amount,
    );
}

/// Emitted when an allowance is set.
pub fn emit_approve(e: &Env, from: &Address, spender: &Address, amount: i128) {
    e.events().publish(
        (symbol_short!("approve"), from.clone(), spender.clone()),
        amount,
    );
}

/// Emitted when the fee config is updated.
pub fn emit_fee_config_updated(e: &Env, admin: &Address, enabled: bool, fee_bps: u32, treasury: &Address) {
    e.events().publish(
        (symbol_short!("fee_cfg"), admin.clone()),
        (enabled, fee_bps, treasury.clone()),
    );
}

/// Emitted when a transfer fee is collected.
pub fn emit_fee_collected(e: &Env, from: &Address, treasury: &Address, amount: i128) {
    e.events().publish(
        (symbol_short!("fee_coll"), from.clone(), treasury.clone()),
        amount,
    );
}

/// Emitted when admin ownership is transferred.
pub fn emit_ownership_transfer(e: &Env, prev: &Address, next: &Address) {
    e.events().publish(
        (symbol_short!("owner_tx"), prev.clone(), next.clone()),
        next.clone(),
    );
}

/// Emitted when metadata (name/symbol) is updated.
pub fn emit_metadata_updated(e: &Env, admin: &Address, new_name: &String, new_symbol: &String) {
    e.events().publish(
        (symbol_short!("upd_meta"), admin.clone()),
        (new_name.clone(), new_symbol.clone()),
    );
}
