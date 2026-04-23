# SoroMint Wrapper Contract

The `soromint-wrapper` contract wraps any SAC (Stellar Asset Contract) token —
including native XLM — into the SoroMint standard, providing all SoroMint-specific
features on top of the underlying asset.

## Overview

```text
User ──wrap(amount)──► [Wrapper holds underlying SAC]
                             │
                   1:1 wrapped tokens minted to user

User ──unwrap(amount)──► wrapped tokens burned
                             │
                   underlying SAC returned to user
```

The wrapper always holds a 1:1 reserve of the underlying token. Wrapped tokens
are fully `TokenInterface`-compatible and can be used anywhere a SoroMint token
is accepted.

## Features

| Feature | Description |
|---|---|
| **Wrap / Unwrap** | Deposit underlying SAC, receive wrapped tokens 1:1 |
| **TokenInterface** | Full `transfer`, `transfer_from`, `approve`, `burn`, `burn_from` |
| **Transfer fee** | Optional basis-point fee (max 10 %) routed to a treasury |
| **Pause / Unpause** | Admin circuit-breaker via `soromint-lifecycle` |
| **Metadata** | Updatable name, symbol, and IPFS metadata hash |
| **Ownership transfer** | Admin key rotation |

## Contract API

### Initialisation

```rust
fn initialize(
    admin: Address,
    underlying: Address,   // SAC token address (e.g. native XLM SAC)
    decimals: u32,         // should match underlying
    name: String,
    symbol: String,
)
```

### Wrap / Unwrap

```rust
fn wrap(caller: Address, amount: i128)
fn unwrap(caller: Address, amount: i128)
```

### TokenInterface (standard)

```rust
fn transfer(from, to, amount)
fn transfer_from(spender, from, to, amount)
fn approve(from, spender, amount, expiration_ledger)
fn burn(from, amount)
fn burn_from(spender, from, amount)
fn balance(id) -> i128
fn allowance(from, spender) -> i128
fn decimals() -> u32
fn name() -> String
fn symbol() -> String
```

### SoroMint-specific

```rust
fn set_fee_config(enabled: bool, fee_bps: u32, treasury: Address)
fn fee_config() -> Option<FeeConfig>
fn pause()
fn unpause()
fn update_metadata(new_name: String, new_symbol: String)
fn set_metadata_hash(hash: String)
fn metadata_hash() -> Option<String>
fn transfer_ownership(new_admin: Address)
fn supply() -> i128
fn underlying() -> Address
fn version() -> String
fn status() -> String
```

## Factory Deployment

The `soromint-factory` contract supports deploying wrappers in one transaction:

```rust
// Admin stores the wrapper WASM hash once
factory.set_wrapper_wasm_hash(admin, wasm_hash);

// Deploy a wrapper for native XLM
let wrapper_addr = factory.create_wrapper(
    salt,
    admin,
    xlm_sac_address,
    7,                          // XLM has 7 decimals
    String::from("Wrapped XLM"),
    String::from("wXLM"),
);

// List all deployed wrappers
let wrappers = factory.get_wrappers();
```

## Events

| Event | Topics | Data |
|---|---|---|
| `wrap_init` | `(wrap_init, admin)` | `(underlying, name, symbol)` |
| `wrapped` | `(wrapped, caller)` | `(amount, new_balance)` |
| `unwrapped` | `(unwrapped, caller)` | `(amount, new_balance)` |
| `transfer` | `(transfer, from, to)` | `amount` |
| `approve` | `(approve, from, spender)` | `amount` |
| `fee_cfg` | `(fee_cfg, admin)` | `(enabled, fee_bps, treasury)` |
| `fee_coll` | `(fee_coll, from, treasury)` | `amount` |
| `owner_tx` | `(owner_tx, prev, next)` | `next` |
| `upd_meta` | `(upd_meta, admin)` | `(new_name, new_symbol)` |

## Security Notes

- The wrapper holds a 1:1 reserve; `supply()` always equals the underlying balance held.
- `wrap` / `unwrap` / `transfer` / `burn` are all blocked when paused.
- Transfer fee is capped at 10 % (1000 bps) and cannot be set higher.
- Admin functions require `require_auth()`.
