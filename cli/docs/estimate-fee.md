# estimate-fee

Fetches Bitcoin fee estimates in sat/vbyte from the Blockstream Esplora API.

## Synopsis

```bash
./dist/estimate-fee [-h] [-V] [-v] [--network NETWORK] [--blocks BLOCKS]
```

## Options

- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.
- `--blocks BLOCKS` — optional confirmation target, for example `1`, `3`, `6`,
  `12`, `25`. `--blocks=N` is also accepted.
- `-v`, `--verbose` — print a human-readable summary to stderr.
- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit

## Output

- With `--blocks`: prints that target's fee rate as a single number.
- Without `--blocks`: prints a JSON object mapping confirmation targets to fee
  rates in sat/vbyte.

## Environment

- `BTCX_API_URL` — comma-separated Esplora API roots (default: the selected network's API)
- `BTCX_HTTP_TIMEOUT` — HTTP timeout in seconds (default: `30`)

## Exit codes

- `0` success
- `1` runtime failure (network, HTTP or API error)
- `2` usage error (bad arguments or invalid `BLOCKS` value)

## Examples

```bash
./dist/estimate-fee
./dist/estimate-fee --blocks 6
./dist/estimate-fee -v --blocks 3
```
