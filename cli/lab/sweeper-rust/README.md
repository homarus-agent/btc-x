# sweeper-rust

Rust experiment that watches a set of pre-derived addresses over ZMQ and races
to sweep deposits with Replace-By-Fee (RBF) fee bumps.

**Warning:** this signs and broadcasts real Bitcoin transactions without a
confirmation prompt. Test on signet/regtest with your own small-value
transactions first — a bug can burn the whole input to fees. Sweeping the
well-known public BIP39 test seeds is a heavily contested race; see
"Winning the race" below before risking funds.

## Files

- `Cargo.toml` — package definition and pinned dependencies (`bitcoin 0.30.2`,
  `bitcoincore-rpc 0.17.0`, plus `bip39`, `zmq`, `anyhow`, `serde`, `toml`,
  `log`, `env_logger`)
- `src/main.rs` — full implementation (address derivation, ZMQ listener,
  sweep, and RBF fee war)
- `config.toml` — template configuration (network, mnemonic, RPC/ZMQ endpoints,
  destination address, fee strategy). It contains placeholders; keep real
  mnemonics and RPC credentials out of git (copy it to `config.local.toml`,
  which is ignored, or pass another path on the command line).
- `seeds.txt` — public BIP39 test vectors used for local testing; ignored by git.

## Architecture

The program is synchronous (threads + channels, no async/tokio) because both
`bitcoincore-rpc` and `zmq` are blocking clients, keeping moving parts and
latency overhead low.

- **Detection**: ZMQ `rawtx` subscription on the standalone node — transactions
  are seen the moment they enter that node's mempool, with no polling delay.
- **Derivation**: all P2WPKH addresses for `m/84'/0'/0'/0/i` and `/1/i` up to
  `derive_count` are pre-derived at startup and held in a
  `HashMap<ScriptBuf, WatchedOutput>` for O(1) lookup per output.
- **Sweep**: on a match, immediately build and sign a 1-in-1-out P2WPKH spend
  and broadcast it via RPC to both configured nodes.
- **Fee war**: if a different transaction later spends the same outpoint
  (a competitor's replacement), bump the feerate and rebroadcast, up to
  `max_feerate_sat_vb` and `max_replacements`.

## Setup

### 1. Enable ZMQ on the standalone node

Check first:

```bash
bitcoin-cli getzmqnotifications
```

If it returns an empty array, add this to the node's `bitcoin.conf` (adjust
ports if needed):

```ini
zmqpubrawtx=tcp://127.0.0.1:28332
zmqpubhashblock=tcp://127.0.0.1:28333
```

Restart `bitcoind` and re-check `getzmqnotifications` — both endpoints should
be listed. ZMQ is not needed on the BTCPay node; it is only used as a second
broadcast path via RPC.

### 2. Configure

Copy the template and fill in your own values:

```bash
cp config.toml config.local.toml
```

Set the network, mnemonic and optional passphrase, derivation count, both
nodes' RPC endpoints/credentials, the ZMQ `rawtx` endpoint, your destination
address, and the fee strategy.

### 3. Build and run

```bash
cargo build --release
RUST_LOG=info cargo run --release -- --config config.local.toml
```

The binary defaults to `config.toml` when `--config` is omitted.

## Notes before building

- **Compile with care**: rust-bitcoin's API around `bip32`/`sighash`/`script`
  churns between versions. Versions are pinned to known-compatible
  `bitcoin 0.30.2` / `bitcoincore-rpc 0.17.0`; if `cargo build` errors on
  `push_slice`, `wpubkey_hash`, or `segwit_signature_hash`, check
  `docs.rs/bitcoin/0.30.2` — those are the spots most likely to need a small
  signature tweak.
- **Fee cap matters most**: `max_feerate_sat_vb` is the safety valve. Watch a
  few races on mempool.space first to see what feerates the winners pay rather
  than bidding blind.
- **RPC wallet not required**: signing is done manually with derived keys, so
  neither node needs the seed imported into its wallet — safer and faster.

## Winning the race

Why a naive script usually loses:

1. **Slow detection**: polling a public API every few seconds means competing
   bots see the deposit first; they receive it from their own node the moment
   it relays.
2. **Waiting for confirmation**: the sweep must spend the unconfirmed deposit
   output.
3. **Losing the fee fight**: once several sweepers see the deposit, each
   replacement must pay a higher absolute fee and a higher feerate (BIP125, at
   least +1 sat/vB over the original). Bidding continues until fees approach
   the deposit value. Core now uses full-RBF by default, so neither side needs
   to signal RBF for a transaction to be replaceable.
4. **Incomplete address coverage**: the deposit may land on an index or path
   you are not watching.

What a competitive bot needs:

- **Detection**: your own well-connected node subscribed via ZMQ `rawtx` (or
  very frequent `getrawmempool`/`getmempoolentry` polling); watch enough
  indices (for example up to 50–100) and ideally the other standard paths for
  the same seed (`44'`, `49'`, `86'`).
- **Speed**: pre-derive keys/addresses at startup and pre-build transaction
  templates so detection only requires plugging in the outpoint and value,
  signing, and broadcasting. Broadcast to many peers/paths in parallel.
- **Fee strategy**: start aggressively and keep a pre-signed ladder of
  higher-fee replacements ready instead of creeping up one round trip at a
  time. Set a hard cap — once the fee approaches the prize, bidding further
  is a pure loss.
- **Going around the public mempool**: the endgame is reaching miners directly
  (for example pools accepting direct submissions such as Marathon's
  Slipstream), bypassing public mempool replacement dynamics.

Expectations: top sweepers have optimized latency and fee policy for years, so
even a well-built bot will often lose or net very little after fees. Check
actual deposit amounts versus fees paid by winning transactions before
investing heavily.

## Debugging

Find out *how* a script fails before rewriting it:

- Does it broadcast at all? Read the error. `insufficient fee, rejecting
  replacement`, `txn-mempool-conflict`, and `bad-txns-inputs-missingorspent`
  each point to a different problem.
- Is its transaction briefly in the mempool, then replaced? Then it is losing
  on fee/timing.
- Does it never see the deposit? Then it is a detection or address-coverage
  problem.

## Donations

If you find this project useful, you can support its development with Bitcoin.

```
bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d
```

Scan or tap:

![Bitcoin donation QR code](bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d.png)

## Disclaimer

Educational software, provided as-is with no warranties. Use at your own risk.