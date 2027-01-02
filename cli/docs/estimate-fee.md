# estimate-fee

Fetches Bitcoin fee estimates in sat/vbyte from the Blockstream Esplora API.

## Synopsis

```bash
./dist/estimate-fee [-h] [-V] [-v] [--] [BLOCKS]
```

## Arguments

- `BLOCKS` — optional confirmation target, for example `1`, `3`, `6`, `12`, `25`.
- `-v`, `--verbose` — print a human-readable summary to stderr.
- `--` — end of options.

## Output

- With `BLOCKS`: prints that target's fee rate as a single number.
- Without `BLOCKS`: prints a JSON object mapping confirmation targets to fee
  rates in sat/vbyte.

## Environment

- `BTCX_API_URL` — comma-separated Esplora API roots (default: Blockstream)
- `BTCX_HTTP_TIMEOUT` — HTTP timeout in seconds (default: `30`)

## Exit codes

- `0` success
- `1` runtime failure (network, HTTP or API error)
- `2` usage error (bad arguments or invalid `BLOCKS` value)

## Examples

```bash
./dist/estimate-fee
./dist/estimate-fee 6
./dist/estimate-fee -v 3
```
