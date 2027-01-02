# sign-tx

Signs P2PKH, P2WPKH, P2SH-P2WPKH, and P2TR (BIP86 key-path) transaction inputs.
It verifies that each supplied WIF controls the stated address and verifies
each generated signature.

## Synopsis

```bash
./dist/sign-tx [-h] [-V] [--network NETWORK] [--json | --no-json]
               [--request JSON | -]
./dist/sign-tx --check-address ADDRESS [--network NETWORK] [--json]
```

## Request JSON

Pass request JSON with `--request`, or omit it / use `--request -` to read from
stdin:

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

- `unsigned_tx_hex` — required hex-encoded unsigned transaction
- `inputs` — required array, one entry per transaction input:
  - `private_key_wif` — required WIF private key
  - `address` — required address the key must control
  - `amount` — satoshis spent; required for SegWit and Taproot inputs and
    ignored for P2PKH

## Options

- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.

- `--request JSON | -` — request JSON; `-` means stdin. `--request=JSON` is
  also accepted.
- `--json`, `--no-json` — enable or suppress the JSON report
- `--check-address ADDRESS` — describe an address without signing.
  `--check-address=ADDRESS` is also accepted.
- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit

## Output

By default prints only the signed transaction hex.

With `--json`, prints a JSON report with:

- `description`, `network`, `transaction_id`, `version`
- `virtual_size`, `weight`, `input_count`, `output_count`
- `input_total_satoshis`, `output_total_satoshis`, `fee_satoshis`
- `inputs` — each with `index`, `address`, `transaction_id`, `output_index`,
  `value_satoshis`, `script_type`
- `outputs` — each with `index`, `address`, `value_satoshis`
- `signed_transaction_hex`

With `--check-address ADDRESS [--json]`, prints address details:
`network`, `address`, `script_type`, `script_pubkey`, `dust_satoshis`,
`supported_for_sweep`.

## Exit codes

- `0` success
- `1` runtime failure (signing error or invalid request data)
- `2` usage error (bad arguments, options or request JSON)

## Examples

```bash
# Sign from stdin, print signed hex
./dist/sign-tx < request.json

# Print the JSON report instead
./dist/sign-tx --json --request request.json

# Inspect an address without signing
./dist/sign-tx --check-address bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4 --json
```
