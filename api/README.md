# Bitcoin Transaction API

A small HTTP API that builds **unsigned** Bitcoin transactions. It shares the
`btcx_lib` builder with the `create-tx` CLI tool, so coin selection, fee
estimation, change handling, RBF, lock time, and input/output shuffling all
behave the same way.

- `POST /create-tx` is the only endpoint; it binds to `0.0.0.0:8081`
- Network is fixed to Bitcoin mainnet
- Returns the raw transaction hex plus fee, vsize, effective fee rate, and change

## Build and run

Requires Rust 1.88+ (see the top-level [Requirements](../README.md#requirements)).
Build from the repository root because the API depends on `cli/src/lib`:

```bash
cargo build --release --manifest-path api/Cargo.toml
./api/target/release/btcx_api
```

For development: `cd api && cargo run --release`.

## Request

Online at: https://btc-x.fly.dev/create-tx or localhost:

```bash
curl -X POST http://localhost:8081/create-tx \
  -H "Content-Type: application/json" \
  -d '{
    "utxos": [
      {
        "txid": "3832f861eb0fd967fd079da2ee90e415d295dbc81bfb895b73a220aa689c89eb",
        "vout": 0,
        "amount": 100000,
        "address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa"
      }
    ],
    "outputs": [
      { "address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa", "amount": 50000 }
    ],
    "change_address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa",
    "fee_rate": 10.0,
    "shuffle_inputs": false,
    "shuffle_outputs": false
  }'
```

The same body works against the deployed app at `https://btc-x-api.fly.dev`.

| Field | Type | Default | Notes |
| --- | --- | --- | --- |
| `utxos` | array | required | Each item: `txid` (64 hex chars), `vout`, `amount` (satoshis), and either `script_pubkey` (hex) or `address`. If both are given they must match. |
| `outputs` | array | required | Each item: `address` and `amount` (satoshis). Addresses must be valid for mainnet. |
| `change_address` | string | none | Required if the transaction would produce change. |
| `fee_rate` | number | `1.0` | Satoshis per virtual byte. |
| `coin_selection` | string | `branch_and_bound` | One of `branch_and_bound`, `smallest_first`, `largest_first`, `random`. |
| `rbf` | boolean | `false` | Signal replace-by-fee. |
| `lock_time` | number | `0` | Transaction lock time. |
| `version` | number | `2` | Transaction version. |
| `dust_limit` | number | `546` | Minimum value for a change output, in satoshis. |
| `min_change` | number | `1000` | Minimum change value, in satoshis. |
| `shuffle_inputs` | boolean | `true` | Shuffle inputs for privacy. |
| `shuffle_outputs` | boolean | `true` | Shuffle outputs for privacy. |

Change below `max(min_change, dust_limit)` is added to the fee. If change would
be larger than that and no `change_address` is given, the request is rejected.

## Response

```json
{
  "tx_hex": "<hex-encoded raw unsigned transaction>",
  "fee": 2260,
  "vsize": 226,
  "fee_rate": 10.0,
  "change": 47740
}
```

`tx_hex` varies with shuffling and coin selection; set both `shuffle_inputs` and
`shuffle_outputs` to `false` for reproducible output.

## Docker

The repository root is the build context because the API shares code with the CLI:

```bash
docker build -t btcx_api -f api/Dockerfile .
docker run -p 8081:8081 btcx_api
```

## Fly.io deployment

Install and authenticate the [Fly.io CLI](https://fly.io/docs/handbook/getting-started/):

```bash
curl -L https://fly.io/install.sh | sh
flyctl auth login
```

`fly.toml` lives at the repository root and already points at `api/Dockerfile`,
so deploy from there:

```bash
flyctl deploy
```

## Notes

- Only **unsigned** transactions are created. Sign with `cli/dist/sign-tx` or
  another signer.
- Malformed txids, addresses, amounts, and invalid fee rates return HTTP 400.
- See the top-level [Development](../README.md#development),
  [License](../README.md#license), and [Contributing](../README.md#contributing)
  sections for repository-wide conventions.

## Donations

If you find this project useful, you can support its development with Bitcoin.

```
bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d
```

Scan or tap:

![Bitcoin donation QR code](bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d.png)

## Disclaimer

Educational software, provided as-is with no warranties. Use at your own risk.