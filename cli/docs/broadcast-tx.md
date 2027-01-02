# broadcast-tx

Broadcasts a signed transaction hex to the Blockstream Esplora API.

## Synopsis

```bash
./dist/broadcast-tx [-h] [-V] [-v] [-n] [--] <signed_transaction_hex>
```

## Arguments

- `signed_transaction_hex` — required hex-encoded signed transaction, or `-`
  to read it from stdin.
- `-v`, `--verbose` — print a success confirmation to stderr.
- `-n`, `--dry-run` — validate the transaction hex without broadcasting.
- `--` — end of options.

## Environment

- `BTCX_API_URL` — comma-separated Esplora API roots (default: Blockstream)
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
./dist/broadcast-tx 0200000001...
./dist/broadcast-tx - < signed-tx.hex
./dist/broadcast-tx --dry-run 0200000001...
BTCX_API_URL=http://127.0.0.1:3000 ./dist/broadcast-tx 0200000001...
```
