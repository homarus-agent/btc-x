# create-tx

Creates an unsigned Bitcoin transaction from a JSON request and optional named
parameters, and writes the hex-encoded transaction to stdout.

## Synopsis

```bash
./dist/create-tx [-h] [-V] [--network NETWORK] [--request JSON | -] [options]
```

## Input

The JSON request is passed with `--request`, or read from stdin when `--request`
is omitted or is `-`. Fields may also be set or overridden with named options.

## Options

- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.

- `--request JSON | -` — request JSON; `-` means stdin. `--request=JSON` is
  also accepted.
- `--utxos JSON` — JSON array of inputs: `txid`, `vout`, `amount`, and either
  `address` or `script_pubkey`
- `--outputs JSON` — JSON array of outputs: `address` and `amount`
- `--change-address ADDRESS` — optional change address; `""` or `null` skips
  change
- `--fee-rate NUMBER` — fee rate in satoshis per vbyte
- `--coin-selection STRATEGY` — one of `smallest_first`, `largest_first`,
  `random`, or `branch_and_bound`
- `--rbf`, `--no-rbf` — enable or disable replace-by-fee
- `--lock-time INTEGER` — optional lock time; `""` or `null` skips it
- `--transaction-version INTEGER` — optional transaction version
- `--dust-limit SATOSHIS` — optional dust limit
- `--min-change SATOSHIS` — optional minimum change
- `--shuffle-inputs`, `--no-shuffle-inputs` — shuffle inputs or not
- `--shuffle-outputs`, `--no-shuffle-outputs` — shuffle outputs or not
- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit

All value-taking options accept both `--name VALUE` and `--name=VALUE`.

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
- `version` — optional integer (use `--transaction-version` on the command line)
- `dust_limit` — optional integer, satoshis
- `min_change` — optional integer, satoshis
- `shuffle_inputs` — optional boolean
- `shuffle_outputs` — optional boolean

## Output

Prints only the unsigned transaction hex on stdout.

## Exit codes

- `0` success
- `1` runtime failure (transaction creation failed)
- `2` usage error (bad arguments, malformed JSON or invalid option)

## Examples

```bash
./dist/create-tx --request '{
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
./dist/create-tx --request request.json --fee-rate 10 --rbf
```
