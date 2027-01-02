# broadcast-tx

Broadcasts a signed transaction hex to the Blockstream Esplora API.

## Synopsis

```bash
./dist/broadcast-tx [-h] [-V] [-v] [-n] [--network NETWORK] --transaction-hex HEX
```

## Options

- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.
- `--transaction-hex HEX` — required hex-encoded signed transaction, or `-`
  to read it from stdin. `--transaction-hex=HEX` is also accepted.
- `-v`, `--verbose` — print a success confirmation to stderr.
- `-n`, `--dry-run` — validate the transaction hex without broadcasting.
- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit

## Environment

- `BTCX_API_URL` — comma-separated Esplora API roots (default: the selected network's API)
- `BTCX_HTTP_TIMEOUT` — HTTP timeout in seconds (default: `30`)

## Output

On success only the resulting transaction ID is written to stdout.
Progress, warnings and errors go to stderr.

## Exit codes

- `0` success
- `1` runtime failure (network, HTTP or API error)
- `2` usage error (bad arguments or invalid transaction hex)

## Examples

```bash
./dist/broadcast-tx --transaction-hex 0200000001...
./dist/broadcast-tx --transaction-hex - < signed-tx.hex
./dist/broadcast-tx --dry-run --transaction-hex 0200000001...
BTCX_API_URL=http://127.0.0.1:3000 ./dist/broadcast-tx --transaction-hex 0200000001...
```
