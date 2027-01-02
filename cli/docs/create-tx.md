# create-tx

Creates an unsigned Bitcoin transaction from a JSON request or `key=value`
overrides and writes the hex-encoded transaction to stdout.

## Synopsis

```bash
./dist/create-tx [-h] [-V] [--] [JSON | -] [key=value ...]
```

## Input

The JSON request can be passed as a positional argument or read from stdin when
omitted or when `-` is used. Fields may also be overridden with repeatable
`key=value` parameters.

### Request fields

- `utxos` — required JSON array; each entry has `txid`, `vout`, `amount`, and
  either `address` or `script_pubkey`
- `outputs` — required JSON array; each entry has `address` and `amount`
- `change_address` — optional string; `""` or `null` skips change
- `fee_rate` — optional number, satoshis per vbyte
- `coin_selection` — optional: `smallest_first`, `largest_first`, `random` or
  `branch_and_bound`
- `rbf` — optional boolean
- `lock_time` — optional integer; `""` or `null` skips it
- `version` — optional integer
- `dust_limit` — optional integer, satoshis
- `min_change` — optional integer, satoshis
- `shuffle_inputs` — optional boolean
- `shuffle_outputs` — optional boolean

## Output

Prints only the unsigned transaction hex on stdout.

## Exit codes

- `0` success
- `1` runtime failure (transaction creation failed)
- `2` usage error (bad arguments, malformed JSON or invalid override)

## Examples

```bash
./dist/create-tx '{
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

cat request.json | ./dist/create-tx
./dist/create-tx request.json fee_rate=10 rbf=true
```
