# blockstream-tx

Looks up a Bitcoin transaction by txid using the Blockstream Esplora API.

## Synopsis

```bash
./dist/blockstream-tx [-h] [-V] [-v] [--network NETWORK] --txid TXID
```

## Options

- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.
- `--txid TXID` — required 64-character hexadecimal transaction ID.
  `--txid=TXID` is also accepted.
- `-v`, `--verbose` — print a human-readable summary to stderr.
- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit

## Output

Writes one JSON document to stdout with a `description` marker plus transaction
fields such as:

- `transaction_id`, `version`, `lock_time`
- `size_bytes`, `weight`, `fee_satoshis`
- `inputs` — each with `transaction_id`, `output_index`, `previous_output`,
  `script_sig`, `script_sig_asm`, `witness`, `sequence`
- `outputs` — each with `script_pubkey`, `script_pubkey_asm`,
  `script_pubkey_type`, `script_pubkey_address`, `value_satoshis`
- `status` — `confirmed`, `block_height`, `block_hash`, `block_time`

## Exit codes

- `0` success
- `1` runtime failure (network, HTTP or API error)
- `2` usage error (bad arguments or invalid txid)

## Examples

```bash
./dist/blockstream-tx --txid 3832f861eb0fd967fd079da2ee90e415d295dbc81bfb895b73a220aa689c89eb
./dist/blockstream-tx -v --txid 3832f861eb0fd967fd079da2ee90e415d295dbc81bfb895b73a220aa689c89eb
```
