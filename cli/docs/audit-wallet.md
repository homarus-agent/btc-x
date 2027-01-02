# audit-wallet.sh

A read-only balance audit for one BIP39 mnemonic. It derives addresses for every
`all-address-types` template and queries an Esplora-compatible API for balances.
It never signs or broadcasts anything.

## Synopsis

```bash
./scripts/audit/audit-wallet.sh [OPTIONS]
```

## Options

| Option | Default | Description |
|---|---|---|
| `-n`, `--count N` | `5` | addresses per derivation template (capped at 500) |
| `--network NET` | `mainnet` | `mainnet`, `testnet`, `signet` or `regtest` |
| `--api URL` | network default | Esplora API root (regtest defaults to `http://127.0.0.1:3000`) |
| `--timeout SECS` | `15` | per-request timeout |
| `--delay MS` | `100` | pause between requests |
| `--mnemonic-file F` | — | read the mnemonic from `F` instead of stdin |
| `--funded-only` | off | hide addresses with a zero balance |
| `--json` | off | emit JSON instead of a table |
| `--fail-if-funded` | off | exit `3` when any audited address holds funds |

The mnemonic is read from stdin (or prompted with hidden input when stdin is a
terminal) or from `--mnemonic-file`; it is never accepted as a command-line
argument.

The script finds `all-address-types` in `dist/`, then `target/release`, then
`target/debug`, then `PATH`. Override with
`BTCX_ALL_ADDRESS_TYPES=/path/to/bin`.

## Output

Default output is a table with columns for scheme, path, address, UTXO count,
confirmed satoshis, pending satoshis, and transaction count, followed by totals.
`--json` emits an object with `addresses`, `errors`, and summary counters.

## Exit codes

- `0` audit completed
- `2` usage or runtime error (bad mnemonic, missing binary, ...)
- `3` audit completed, funds found, and `--fail-if-funded` was set
- `4` audit completed but at least one address could not be queried

## Examples

```bash
# Prompt for the mnemonic (hidden input), 5 addresses per template
./scripts/audit/audit-wallet.sh

# Pipe a mnemonic
printf '%s\n' "$MNEMONIC" | ./scripts/audit/audit-wallet.sh -n 5

# Read from a file and emit JSON
./scripts/audit/audit-wallet.sh --mnemonic-file ~/.wallet.seed --json > audit.json

# Query a local Esplora instance
./scripts/audit/audit-wallet.sh --api http://127.0.0.1:3000
```

See [`../scripts/audit/README.md`](../scripts/audit/README.md) for full safety
notes, limitations, and output details.
