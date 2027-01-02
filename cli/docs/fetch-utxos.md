# fetch-utxos

Fetches the unspent transaction output (UTXO) set for one Bitcoin address from the Blockstream Esplora API.

## Synopsis

```bash
./dist/fetch-utxos [-h] [-V] [--network NETWORK] --address ADDRESS
```

## Options

- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.
- `--address ADDRESS` — required Bitcoin address for the selected network. `--address=ADDRESS`
  is also accepted.
- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit

## Environment

- `BTCX_API_URL` — comma-separated Esplora API roots (default: the selected network's API)
- `BTCX_HTTP_TIMEOUT` — HTTP timeout in seconds (default: `30`)
- `BTCX_HTTP_RETRIES` — retry attempts per endpoint (default: `3`)
- `BTCX_HTTP_BACKOFF_MS` — initial backoff in milliseconds (default: `500`)
- `BTCX_HTTP_MAX_BACKOFF_MS` — maximum backoff in milliseconds (default: `30000`)

## Output

Writes one JSON document to stdout:

```json
{
    "description": "Bitcoin UTXO set (Blockstream Esplora API, mainnet)",
    "utxos": [
        {
            "transaction_id": "3832f861...",
            "output_index": 0,
            "status": {
                "confirmed": true,
                "block_height": 1,
                "block_hash": "000000...",
                "block_time": 1231006505
            },
            "value_satoshis": 5000000000,
            "address": "12cbQLTFMXRnSzktFkuoG3eHoMeFtpTu3S",
            "script_pubkey": "76a914..."
        }
    ]
}
```

## Exit codes

- `0` success
- `1` runtime failure (network, HTTP or API error)
- `2` usage error (bad arguments or invalid address)

## Examples

```bash
./dist/fetch-utxos --address 12cbQLTFMXRnSzktFkuoG3eHoMeFtpTu3S
./dist/fetch-utxos --address 12cbQLTFMXRnSzktFkuoG3eHoMeFtpTu3S | jq '.utxos[].value_satoshis'
```
