# audit-wallet.sh

A read-only balance audit for **one** BIP39 mnemonic that you control.

It derives the first N addresses for every derivation template shipped with
[`all-address-types`](../../derive/all-address-types/), queries an
Esplora-compatible API for their balances, and prints a report.

This is an audit tool, not a wallet. It has no signing path and no broadcast
path: there is no code in the script that can move funds.

## Safety properties

- **No secrets on disk.** The derivation JSON contains private keys and WIFs.
  It stays inside a shell variable and is reduced to public fields (template,
  scheme, path, index, address) with `jq` before anything is written to the
  temporary directory. The temporary directory is mode `700` and removed on
  exit.
- **Mnemonic on stdin.** The mnemonic is read from stdin, or prompted for with
  echo disabled when stdin is a terminal. It is never accepted as a command
  line argument and never printed.
- **Read-only.** Only `GET /address/{address}` is used. Nothing is signed.
- **Unique-address accounting.** Some templates derive the same address (for
  example `m-44h-0h-0h-0` and `m-44h-0h-0h-0-i` at index 0). The query results
  are cached per address and the totals are computed over the unique set, so
  funds are not double counted in the summary.

## Usage

```bash
# Prompt for the mnemonic (hidden input), 5 addresses per template
./scripts/audit/audit-wallet.sh

# Pipe it in (careful: this puts the mnemonic in your shell history)
printf '%s\n' "$MNEMONIC" | ./scripts/audit/audit-wallet.sh -n 5

# Read it from a file (mode 600 recommended)
./scripts/audit/audit-wallet.sh --mnemonic-file ~/.wallet.seed

# Machine-readable output
./scripts/audit/audit-wallet.sh --mnemonic-file ~/.wallet.seed --json > audit.json

# Query your own Esplora instance instead of a public provider
./scripts/audit/audit-wallet.sh --api http://127.0.0.1:3000
```

The script finds `all-address-types` in `dist/`, then `target/release`, then
`target/debug`, then `PATH`. Override with `BTCX_ALL_ADDRESS_TYPES=/path/to/bin`.

## Options

| Option | Default | Description |
|---|---|---|
| `-n`, `--count N` | `5` | addresses per derivation template (capped at 500) |
| `--api URL` | `https://blockstream.info/api` | Esplora API root |
| `--timeout SECS` | `15` | per-request timeout |
| `--delay MS` | `100` | pause between requests |
| `--mnemonic-file F` | — | read the mnemonic from `F` instead of stdin |
| `--funded-only` | off | hide addresses with a zero balance |
| `--json` | off | emit JSON instead of a table |
| `--fail-if-funded` | off | exit `3` when any audited address holds funds |

## Output

```
SCHEME       PATH                     ADDRESS                                                           UTXO            SATS      PENDING  TXS
---------------------------------------------------------------------------------------------------------------------------------------------------------------
p2wpkh       m/84'/0'/0'/0/0          bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu                           2          100000          700    5
...
---------------------------------------------------------------------------------------------------------------------------------------------------------------
TOTAL: 100000 sats confirmed, 700 sats pending (1 of 46 unique addresses funded, 46 queried)

read-only audit: nothing was signed or broadcast.
```

`SATS` is `chain_stats.funded_txo_sum - chain_stats.spent_txo_sum`; `PENDING`
is the same calculation over `mempool_stats`; `UTXO` is
`funded_txo_count - spent_txo_count`; `TXS` counts confirmed plus mempool
transactions touching the address.

`--json` emits the same data as an object with `addresses`, `errors`, and
summary counters. See the `jq` filter in the script for the exact schema.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | audit completed |
| `2` | usage or runtime error (bad mnemonic, missing binary, ...) |
| `3` | audit completed, funds found, and `--fail-if-funded` was set |
| `4` | audit completed but at least one address could not be queried |

## Limitations

- **Network selection.** Use `--network mainnet|testnet|signet|regtest`
  (default: `mainnet`). Non-mainnet runs derive the BIP44/49/84/86 coin type
  `1'` paths and query the matching default Esplora endpoint unless `--api` is
  supplied.
- **Empty BIP39 passphrase.** `all-address-types` does not take a passphrase.
  Wallets created with one will show the wrong addresses, and their balances
  will not appear.
- **Template coverage, not "every wallet".** The audit covers the derivation
  templates this repository knows about (BIP44/49/84/86 accounts and a set of
  non-standard layouts). Addresses at other paths, higher accounts, or beyond
  the requested index range are not covered.
- **Privacy.** A public explorer learns the entire address set you query. Use
  `--api` with your own Esplora instance if that matters. The script warns when
  the API host is not local.
- **`ps` exposure.** The existing `all-address-types` binary accepts the
  mnemonic only via `--mnemonic`, so it is briefly visible to other local users
  through `/proc` while derivation runs. Run the audit on a single-user host.
- **No UTXO detail.** The report says whether an address holds funds and how
  many outputs are unspent; it does not list txids. Balance data comes from the
  explorer and is only as current as that explorer.

## Donations

If you find this project useful, you can support its development with Bitcoin.

```
bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d
```

Scan or tap:

![Bitcoin donation QR code](bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d.png)

## Disclaimer

Educational software, provided as-is with no warranties. Use at your own risk.