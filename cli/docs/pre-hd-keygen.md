# pre-hd-keygen

Generates or converts a secp256k1 key into Bitcoin v0.1-style encodings:
uncompressed public key, P2PKH address, uncompressed WIF, and the OpenSSL
`ECPrivateKey` DER blob stored in early `wallet.dat` files.

> **Warning:** Output includes raw private keys. Never use this for real funds
> without understanding the risks.

## Synopsis

```bash
./dist/pre-hd-keygen [-h] [-V] [--selftest] [--private-key PRIVATE_KEY_HEX]
                          [--network NETWORK]
```

## Options

- `--private-key PRIVATE_KEY_HEX` — optional hex private key (1 to 64 hex
  characters, optional `0x` prefix). A random key is generated when omitted.
  `--private-key=HEX` is also accepted.
- `--selftest` — verify against the private key `1` test vector
- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.
- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit

## Output

Prints JSON to stdout with fields:

- `script_type` — scheme description
- `private_key` — 32-byte private key in hex
- `private_key_wif_uncompressed` — uncompressed WIF private key
- `public_key_uncompressed` — 65-byte uncompressed public key in hex
- `hash160` — RIPEMD-160(SHA-256(pubkey)) in hex
- `address` — P2PKH address for the selected network
- `openssl_der_private_key_hex` — OpenSSL DER `ECPrivateKey` blob in hex

## Exit codes

- `0` success (or self-test passed)
- `1` runtime failure (self-test failed or internal error)
- `2` usage error (bad arguments or bad key)

## Examples

```bash
# Generate a random v0.1-style key
./dist/pre-hd-keygen

# Convert an existing private key
./dist/pre-hd-keygen --private-key 0000000000000000000000000000000000000000000000000000000000000001

# Verify the built-in test vector
./dist/pre-hd-keygen --selftest
```
