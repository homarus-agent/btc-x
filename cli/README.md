# Bitcoin Tools (btcx_tools)

**Disclaimer: Use at Your Own Risk** This is experimental beta software and may contain bugs or exhibit unexpected behavior. Use of this software is entirely at your own discretion and risk. See the full [project disclaimer](../README.md#disclaimer).

A comprehensive collection of Bitcoin utilities written in Rust, featuring command-line tools for Bitcoin address generation, mnemonics, wallet operations, and blockchain queries.

## Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) 1.88 or newer (see the top-level [Requirements](../README.md#requirements))

## Quick Start

### Building & Installation

#### One-command build (recommended)

The project includes a convenient build script that compiles **all** tools in release mode and places the binaries in the `dist/` directory. Run it from this `cli/` directory:

```bash
./scripts/build/build.sh --release
```

What it does:

- Builds all crates in release mode
- Copies binaries to ./dist/
- Strips debug symbols (if strip is available)
- Applies UPX compression (if upx is installed – optional)

#### Alternative: Build manually

Every crate is a workspace member, so a plain workspace build works:

```bash
cargo build --workspace            # debug
cargo build --workspace --release  # release
```

Individual tools can still be built on their own:

```bash
cargo build --release -p generate-mnemonic
cargo build --release -p m-44h-0h-0h-0-i
cargo build --release -p all-address-types
```

**Recommendation:** Use `./scripts/build/build.sh --release` — it's faster and keeps everything organized in one place.

The build script supports several options:

```bash
# Show help and usage information
./scripts/build/build.sh --help

# Build debug binaries (default)
./scripts/build/build.sh

# Build release binaries (recommended for production)
./scripts/build/build.sh --release

# Clean build directories and rebuild
./scripts/build/build.sh --clean --release

```

### CLI conventions

All tools follow [CLI_CONVENTIONS.md](CLI_CONVENTIONS.md):

- **Help and version:** every tool supports `-h`/`--help` (usage, parameter
  types, and exit codes on stdout) and `-V`/`--version` (a single
  `name version` line on stdout).
- **Options:** long options are primary; value-taking options accept both
  `--option VALUE` and `--option=VALUE`. `--` ends option parsing and `-` means
  stdin or stdout where input/output is supported.
- **Streams:** results and data go to stdout only; progress, warnings and
  diagnostics go to stderr. Human-readable detail is opt-in with `-v`/`--verbose`.
- **Exit codes:** `0` success, `1` runtime failure, `2` usage error (bad
  arguments, invalid options or values). The meaning of each code is listed in
  every tool's `--help`.
- **Compatibility exception:** the derivation tools (`m-*` and
  `all-address-types`) keep `-n` for the address count, even though
  `-n`/`--dry-run` is a conventional meaning. Use `--count N` (or `--count=N`)
  for unambiguous scripts.

Tool-specific notes:

- `gen-wallets` writes its progress and warnings to stderr; stdout is empty.
- `blockstream-tx` writes one JSON document to stdout; use `-v` to send the
  human-readable summary to stderr.
- `broadcast-tx` writes only the resulting txid to stdout; `-n`/`--dry-run`
  validates the hex without broadcasting, and `-` reads the transaction from
  stdin.
- `estimate-fee BLOCKS` prints a single fee rate; with no argument it prints a
  JSON object of all targets. `-v` adds a human summary on stderr.
- `create-tx` accepts optional `key=value` parameters (for example
  `fee_rate=10 rbf=true`) in addition to the full JSON request.

### Basic Usage

```bash
# Brain wallet from passphrase
./dist/brain-wallet "correct horse battery staple"

```

```bash
# Generate a Bitcoin v0.1 style keypair (uncompressed pubkey, P2PKH)
./dist/pre-hd-keygen

# ...or convert an existing private key to the v0.1 forms
./dist/pre-hd-keygen 0000000000000000000000000000000000000000000000000000000000000001

# ...or verify the built-in test vector
./dist/pre-hd-keygen --selftest
```

```bash
# Generate a 12-word mnemonic, its seed and BIP32 root key
./dist/generate-mnemonic

```

```bash
# Build Electrum + BTCPay wallet files from a file of BIP39 seeds
./dist/gen-wallets --input test-seeds.txt --outdir wallets

# watch-only Electrum files (no private keys)
./dist/gen-wallets --watch-only

# testnet coin type / key versions
./dist/gen-wallets --testnet

# optional BIP39 passphrase and account index
./dist/gen-wallets --passphrase "secret" --account 1

# inline input: single mnemonic, BIP32 master key (xprv/yprv/zprv/tprv...)
# or WIF private key (writes an Electrum imported-wallet file)
./dist/gen-wallets --key "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
./dist/gen-wallets --key xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPPqjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi
./dist/gen-wallets --key KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn

```

```bash
# Generate 3 addresses from the default test mnemonic
./dist/m-44h-0h-0h-0-i -n 3

# ...or supply your own mnemonic
./dist/m-44h-0h-0h-0-i -n 3 "word1 word2 ... word12"

# ...or use the bare-count / bare-mnemonic forms
./dist/m-44h-0h-0h-0-i 3
./dist/m-44h-0h-0h-0-i "word1 word2 ... word12" 3

```

```bash
# Sweep every configured derivation template at once
./dist/all-address-types -n 1

# ...or point it at your own mnemonic
./dist/all-address-types 5 "word1 word2 ... word12"

```

```bash
# Check balances of many addresses
./dist/blockstream-balance-loop addresses.txt  

# or
./dist/blockstream-balance-loop <<< 12cbQLTFMXRnSzktFkuoG3eHoMeFtpTu3S

# or
echo 12cbQLTFMXRnSzktFkuoG3eHoMeFtpTu3S | ./dist/blockstream-balance-loop

```
```bash
# To get a transaction ID (txid) (address used to send BTC to Hal Finney)
./dist/fetch-utxos 12cbQLTFMXRnSzktFkuoG3eHoMeFtpTu3S

```

```bash
# Look up transaction details by txid
./dist/blockstream-tx 3832f861eb0fd967fd079da2ee90e415d295dbc81bfb895b73a220aa689c89eb

```
```bash
# Create unsigned transaction (JSON from command-line)
./dist/create-tx  '{
  "utxos": [
    {
      "txid": "3832f861eb0fd967fd079da2ee90e415d295dbc81bfb895b73a220aa689c89eb",
      "vout": 0,
      "amount": 100000,
      "address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa"
    }
  ],
  "outputs": [
    {
      "address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa",
      "amount": 50000
    }
  ],
  "change_address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa",
  "fee_rate": 10.0,
  "shuffle_inputs": false,
  "shuffle_outputs": false
}'

# unsigned transaction output example
0200000001eb899c68aa20a2735b89fb1bc8db95d215e490eea29d07fd67d90feb61f832380000000000ffffffff0250c30000000000001976a91462e907b15cbf27d5425399ebf6f0fb50ebb88f1888ac7cba0000000000001976a91462e907b15cbf27d5425399ebf6f0fb50ebb88f1888ac00000000

```
```bash
# Create unsigned transaction from stdin
cat request.json | ./dist/create-tx
```
```bash
# Sign a transaction (JSON from a file or stdin; see below for the schema)
./dist/sign-tx '{"unsigned_tx_hex":"...","inputs":[{"private_key_wif":"K...","address":"bc1q...","amount":100000}]}'
```

## Advanced Usage Examples

> The generation tools emit JSON, so the pipeline examples below use [`jq`](https://jqlang.github.io/jq/)
> to pull individual fields out.

**Generate a mnemonic and derive its BIP44 addresses**

```bash
./dist/generate-mnemonic \
  | jq -r .bip39_mnemonic \
  | xargs -I {} ./dist/m-44h-0h-0h-0-i -n 10 {}
  
```

**Sweep every derivation template from one mnemonic -> check balances**

```bash
./dist/all-address-types 10 \
  | jq -r '.[].addresses[].address' \
  > ./addresses.txt \
  && ./dist/blockstream-balance-loop ./addresses.txt
  
```

**Generate addresses from quotes -> extract addresses -> check balances**

```bash
cat ./quotes.txt \
    | while read -r quote; do ./dist/brain-wallet "$quote"; done \
    | jq -r .address \
    > ./addresses.txt \
    && ./dist/blockstream-balance-loop ./addresses.txt
    
```

**Process multiple passphrases from a file**

```bash
while IFS= read -r line || [ -n "$line" ]; do \
./dist/brain-wallet "$line"; done \
< ./quotes.txt \
| jq -r .address > ./addresses.txt \
&& ./dist/blockstream-balance-loop ./addresses.txt

```

Shared argument syntax (all tools):

```bash
./dist/m_<tool>                       # 1 address from the test mnemonic
./dist/m_<tool> 5                     # 5 addresses from the test mnemonic
./dist/m_<tool> "mnemonic words"      # 1 address from your mnemonic
./dist/m_<tool> "mnemonic words" 5    # 5 addresses from your mnemonic
./dist/m_<tool> -n 5 "mnemonic words" # same, explicit flags
./dist/m_<tool> --help
```

#### Shared library (`derive/lib/`)

`btcx_gen` holds everything the binaries share: BIP39 parsing and seed
derivation, BIP32 extended key derivation (including the SLIP-132
`x`/`y`/`z`/`t`/`u`/`v` `pub`/`prv` key versions), the four address encoders,
WIF encoding, Electrum/BTCPay wallet file generation, the JSON report types and
the CLI parsing.

### transactions/ — Transactions

#### Create Transaction (`transactions/create-tx/`)

- CLI tool to create unsigned Bitcoin transactions using the same builder as
  the HTTP API
- Accepts JSON input via command-line argument or stdin
- Accepts UTXOs (`txid`, `vout`, `amount`, and `script_pubkey` or `address`) and
  outputs (`address`, `amount`)
- Performs coin selection, fee estimation, and change handling
- Options include `fee_rate`, `change_address`, `coin_selection`, `rbf`,
  `lock_time`, `version`, `dust_limit`, `min_change`, `shuffle_inputs`, and
  `shuffle_outputs`
- Returns the hex-encoded transaction on stdout
- Optional fields can be set with `key=value` parameters in addition to JSON

### Sign Transaction (`transactions/sign-tx/`)

- CLI tool to sign unsigned Bitcoin transactions
- Accepts JSON input as the first argument, or on stdin when the argument is
  omitted
- Supports **Legacy P2PKH** (`1...`), **Native SegWit P2WPKH** (`bc1q...`), **Nested SegWit P2SH-P2WPKH** (`3...`)
  and **P2TR** (`bc1p...`, BIP86 key-path) inputs, using BIP143 or BIP341
  sighashes as appropriate
- Verifies that each WIF controls the stated address, signs every input, and
  verifies each signature before returning
- Input schema:

  ```json
  {
    "unsigned_tx_hex": "0100...",
    "inputs": [
      {
        "private_key_wif": "K...",
        "address": "bc1q...",
        "amount": 100000
      }
    ]
  }
  ```

  `amount` is the value in satoshis of the output being spent. It is required
  for segwit and taproot inputs (their sighash commits to it) and ignored for
  P2PKH.
- By default prints the signed transaction hex. `--json` prints a report with a
  `style` marker, `txid`, `vsize`, `weight`, `input_total_sats`,
  `output_total_sats`, `fee_sats`, per-input spending types and the signed hex
- `--check-address <ADDRESS> [--json]` reports an `address_type` description,
  the network, script pubkey and dust threshold without signing anything

### Fetch UTXOs (`transactions/fetch-utxos/`)

- CLI tool to fetch Unspent Transaction Outputs for a Bitcoin address
- Queries Blockstream API for UTXO information
- Outputs JSON with a `style` marker and a `utxos` array including txid, vout,
  value, and confirmation status
- `BTCX_API_URL` overrides the API root; `BTCX_HTTP_TIMEOUT` sets the timeout in seconds

### Estimate Fee (`transactions/estimate-fee/`)

- CLI tool to estimate Bitcoin transaction fees
- Queries fee estimation APIs for current network conditions
- Provides fee estimates for different confirmation targets: a single number with
  `BLOCKS`, or a JSON object of all targets with no argument
- `BTCX_API_URL` and `BTCX_HTTP_TIMEOUT` work here too

### explorers/ — Blockstream API queries

#### Blockstream Balance Loop (`explorers/blockstream-balance-loop/`)

- CLI tool to check Bitcoin address balances
- Reads addresses from a file or stdin (use `-` as filename or pipe input)
- Queries Blockstream API for balance info
- Stops when it finds a non-zero balance
- Supports `--help` flag for usage information

#### Blockstream Transaction Lookup (`explorers/blockstream-tx/`)

- CLI tool to look up Bitcoin transaction details by txid
- Queries Blockstream API for transaction information
- Displays transaction details: inputs, outputs, fees, confirmation status
- Outputs a single JSON document with a `style` marker to stdout; `-v` sends a
  human-readable summary to stderr

#### Broadcast Transaction (`explorers/broadcast-tx/`)

- CLI tool to broadcast signed Bitcoin transactions to the network
- Submits transaction hex to Blockstream API
- Writes only the transaction ID (txid) to stdout on success
- `-n`/`--dry-run` validates the transaction hex without broadcasting; `-` reads the hex from stdin
- `BTCX_API_URL` and `BTCX_HTTP_TIMEOUT` select the API and timeout

### audit/ — Read-only wallet audit

#### Wallet Audit (`scripts/audit/audit-wallet.sh`)

- Audits one BIP39 mnemonic that you control: derives the first N addresses for
  every `all-address-types` template and reports balances from an
  Esplora-compatible API
- Read-only by construction: no signing, no broadcasting, and private keys are
  never written to disk
- Mnemonic comes from stdin or a file, never from the command line
- `--json` for machine-readable output, `--api` to use your own Esplora
  instance, `--funded-only`, and `--fail-if-funded` for scripted checks

See [`scripts/audit/README.md`](scripts/audit/README.md) for options, exit codes,
and limitations.

## Tests

```bash
cargo test --workspace
```

`derive/lib/tests/golden.rs` compares every generation tool against a fixture in
`derive/lib/tests/fixtures/`. Those fixtures were captured from the equivalent
`btc-py-scripts/gen/*.py` scripts, so the tests assert the Rust ports reproduce
the Python implementation exactly.

## Dependencies

### Key Dependencies

- `secp256k1` - Elliptic curve cryptography for Bitcoin
- `bitcoin` - Bitcoin library (addresses, BIP32 extended keys, WIF, SegWit/Taproot)
- `bip39` - BIP39 mnemonic parsing, generation and seed derivation
- `serde` & `serde_json` - Serialization
- `thiserror` - Error type definitions

### Development

Shared development conventions for the whole repository are documented in the
top-level [Development](../README.md#development) section.

## Probability Note

This project is primarily for educational purposes. The odds of finding an address with some bitcoins in it per cycle are approximately 2.94×10⁻³¹ to 1, assuming there are about 100 million seeds in use. This probability is extremely low, reflecting the vastness of the seed space and the security of Bitcoin's design. Alternatively, as a ratio, the odds are 1 to 3.4×10³⁰.

## License

See the top-level [License](../README.md#license) section.

## Contributing

See the top-level [Contributing](../README.md#contributing) section.

## Donations

If you find this project useful, you can support its development with Bitcoin.

```
bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d
```

Scan or tap:

![Bitcoin donation QR code](bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d.png)

## Disclaimer

Educational software, provided as-is with no warranties. Use at your own risk.