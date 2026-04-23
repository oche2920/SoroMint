//! Tests for the SoroMint Wrapper contract.

#![cfg(test)]

use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token::{StellarAssetClient, TokenClient},
    Address, Env, String,
};

use crate::{SoroMintWrapper, SoroMintWrapperClient};

// ── helpers ───────────────────────────────────────────────────────────────────

fn create_underlying(e: &Env, admin: &Address, mint_to: &Address, amount: i128) -> Address {
    let sac_admin = Address::generate(e);
    let underlying = e
        .register_stellar_asset_contract_v2(sac_admin.clone())
        .address();
    let sac = StellarAssetClient::new(e, &underlying);
    sac.mint(mint_to, &amount);
    underlying
}

struct TestCtx<'a> {
    env: Env,
    client: SoroMintWrapperClient<'a>,
    admin: Address,
    underlying: Address,
    user: Address,
}

impl<'a> TestCtx<'a> {
    fn new() -> Self {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let user = Address::generate(&env);
        let underlying = create_underlying(&env, &admin, &user, 1_000_000_000);
        let contract_id = env.register(SoroMintWrapper, ());
        let client = SoroMintWrapperClient::new(&env, &contract_id);
        client.initialize(
            &admin,
            &underlying,
            &7u32,
            &String::from_str(&env, "Wrapped XLM"),
            &String::from_str(&env, "wXLM"),
        );
        Self { env, client, admin, underlying, user }
    }
}

// ── initialisation ────────────────────────────────────────────────────────────

#[test]
fn test_initialize() {
    let ctx = TestCtx::new();
    assert_eq!(ctx.client.decimals(), 7);
    assert_eq!(ctx.client.name(), String::from_str(&ctx.env, "Wrapped XLM"));
    assert_eq!(ctx.client.symbol(), String::from_str(&ctx.env, "wXLM"));
    assert_eq!(ctx.client.supply(), 0);
    assert_eq!(ctx.client.underlying(), ctx.underlying);
}

#[test]
#[should_panic(expected = "already initialized")]
fn test_double_initialize_panics() {
    let ctx = TestCtx::new();
    ctx.client.initialize(
        &ctx.admin,
        &ctx.underlying,
        &7u32,
        &String::from_str(&ctx.env, "X"),
        &String::from_str(&ctx.env, "X"),
    );
}

// ── wrap / unwrap ─────────────────────────────────────────────────────────────

#[test]
fn test_wrap_increases_balance_and_supply() {
    let ctx = TestCtx::new();
    ctx.client.wrap(&ctx.user, &100_000_000);
    assert_eq!(ctx.client.balance(&ctx.user), 100_000_000);
    assert_eq!(ctx.client.supply(), 100_000_000);
}

#[test]
fn test_unwrap_returns_underlying() {
    let ctx = TestCtx::new();
    ctx.client.wrap(&ctx.user, &100_000_000);

    let underlying_client = TokenClient::new(&ctx.env, &ctx.underlying);
    let before = underlying_client.balance(&ctx.user);

    ctx.client.unwrap(&ctx.user, &50_000_000);

    assert_eq!(ctx.client.balance(&ctx.user), 50_000_000);
    assert_eq!(ctx.client.supply(), 50_000_000);
    assert_eq!(underlying_client.balance(&ctx.user), before + 50_000_000);
}

#[test]
#[should_panic(expected = "insufficient wrapped balance")]
fn test_unwrap_more_than_balance_panics() {
    let ctx = TestCtx::new();
    ctx.client.wrap(&ctx.user, &10_000_000);
    ctx.client.unwrap(&ctx.user, &20_000_000);
}

#[test]
#[should_panic(expected = "amount must be positive")]
fn test_wrap_zero_panics() {
    let ctx = TestCtx::new();
    ctx.client.wrap(&ctx.user, &0);
}

// ── TokenInterface ────────────────────────────────────────────────────────────

#[test]
fn test_transfer_wrapped_tokens() {
    let ctx = TestCtx::new();
    let recipient = Address::generate(&ctx.env);
    ctx.client.wrap(&ctx.user, &100_000_000);
    ctx.client.transfer(&ctx.user, &recipient, &30_000_000);
    assert_eq!(ctx.client.balance(&ctx.user), 70_000_000);
    assert_eq!(ctx.client.balance(&recipient), 30_000_000);
}

#[test]
fn test_approve_and_transfer_from() {
    let ctx = TestCtx::new();
    let spender = Address::generate(&ctx.env);
    let recipient = Address::generate(&ctx.env);
    ctx.client.wrap(&ctx.user, &100_000_000);
    ctx.client.approve(&ctx.user, &spender, &50_000_000, &100u32);
    assert_eq!(ctx.client.allowance(&ctx.user, &spender), 50_000_000);
    ctx.client.transfer_from(&spender, &ctx.user, &recipient, &20_000_000);
    assert_eq!(ctx.client.allowance(&ctx.user, &spender), 30_000_000);
    assert_eq!(ctx.client.balance(&recipient), 20_000_000);
}

#[test]
fn test_burn_reduces_supply() {
    let ctx = TestCtx::new();
    ctx.client.wrap(&ctx.user, &100_000_000);
    ctx.client.burn(&ctx.user, &40_000_000);
    assert_eq!(ctx.client.balance(&ctx.user), 60_000_000);
    assert_eq!(ctx.client.supply(), 60_000_000);
}

// ── fee config ────────────────────────────────────────────────────────────────

#[test]
fn test_fee_config_set_and_applied() {
    let ctx = TestCtx::new();
    let treasury = Address::generate(&ctx.env);
    let recipient = Address::generate(&ctx.env);

    ctx.client.set_fee_config(&true, &100u32, &treasury); // 1 %
    ctx.client.wrap(&ctx.user, &100_000_000);
    ctx.client.transfer(&ctx.user, &recipient, &100_000_000);

    // 1 % fee on 100_000_000 = 1_000_000
    assert_eq!(ctx.client.balance(&treasury), 1_000_000);
    assert_eq!(ctx.client.balance(&recipient), 99_000_000);
}

#[test]
#[should_panic(expected = "fee exceeds 10% cap")]
fn test_fee_above_cap_panics() {
    let ctx = TestCtx::new();
    let treasury = Address::generate(&ctx.env);
    ctx.client.set_fee_config(&true, &1001u32, &treasury);
}

// ── pause / unpause ───────────────────────────────────────────────────────────

#[test]
#[should_panic(expected = "Contract is paused")]
fn test_wrap_while_paused_panics() {
    let ctx = TestCtx::new();
    ctx.client.pause();
    ctx.client.wrap(&ctx.user, &10_000_000);
}

#[test]
fn test_unpause_resumes_operations() {
    let ctx = TestCtx::new();
    ctx.client.pause();
    ctx.client.unpause();
    ctx.client.wrap(&ctx.user, &10_000_000);
    assert_eq!(ctx.client.balance(&ctx.user), 10_000_000);
}

// ── metadata ──────────────────────────────────────────────────────────────────

#[test]
fn test_update_metadata() {
    let ctx = TestCtx::new();
    ctx.client.update_metadata(
        &String::from_str(&ctx.env, "Wrapped Stellar"),
        &String::from_str(&ctx.env, "wXLM2"),
    );
    assert_eq!(ctx.client.name(), String::from_str(&ctx.env, "Wrapped Stellar"));
    assert_eq!(ctx.client.symbol(), String::from_str(&ctx.env, "wXLM2"));
}

#[test]
fn test_metadata_hash() {
    let ctx = TestCtx::new();
    assert_eq!(ctx.client.metadata_hash(), None);
    ctx.client.set_metadata_hash(&String::from_str(&ctx.env, "QmHash123"));
    assert_eq!(
        ctx.client.metadata_hash(),
        Some(String::from_str(&ctx.env, "QmHash123"))
    );
}

// ── ownership ─────────────────────────────────────────────────────────────────

#[test]
fn test_transfer_ownership() {
    let ctx = TestCtx::new();
    let new_admin = Address::generate(&ctx.env);
    ctx.client.transfer_ownership(&new_admin);
    // New admin can now call admin-only functions
    ctx.client.update_metadata(
        &String::from_str(&ctx.env, "New Name"),
        &String::from_str(&ctx.env, "NN"),
    );
}

// ── version / status ──────────────────────────────────────────────────────────

#[test]
fn test_version_and_status() {
    let ctx = TestCtx::new();
    assert_eq!(ctx.client.version(), String::from_str(&ctx.env, "1.0.0"));
    assert_eq!(ctx.client.status(), String::from_str(&ctx.env, "alive"));
}
