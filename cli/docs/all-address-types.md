# all-address-types

Walks every supported derivation template and prints all derived addresses
grouped by template, including uncompressed WIFs.

## Synopsis

```bash
./dist/all-address-types [-h] [-V] [-n COUNT] [--count COUNT] [--mnemonic MNEMONIC]
    [--network NETWORK]
```

## Arguments

- `--mnemonic MNEMONIC` — optional quoted 12- or 24-word BIP39 mnemonic.
  Defaults to
  `abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about`.
  `--mnemonic=MNEMONIC` is also accepted.
- `-n COUNT`, `--count COUNT` — number of addresses per indexed template
  (default: `1`). `--count=N` is also accepted.
- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.

The BIP39 passphrase is always empty.

## Output

Writes a JSON object to stdout:

```json
{
    "templates": [
        {
            "template": "m-44h-0h-0h-0-i",
            "script_type": "p2pkh",
            "derivation_pattern": "m/44'/0'/0'/0/i",
            "addresses": [
                {
                    "index": 0,
                    "derivation": "m/44'/0'/0'/0/0",
                    "script_type": "Legacy P2PKH",
                    "address": "1LqBGSKuX5yYUonjxT5qGfpUsXKYYWeabA",
                    "public_key": "03aaeb52dd7494c361049de67cc680e83ebcbbbdbeb13637d92cd845f70308af5e",
                    "private_key": "e284129cc0922579a535bbf4d1a3b25773090d28c909bc0fed73b5e0222cc372",
                    "private_key_wif": "L4p2b9VAf8k5aUahF1JCJUzZkgNEAqLfq8DDdQiyAprQAKSbu8hf"
                }
            ]
        }
    ]
}
```

Templates without an `i` placeholder emit a single entry with `"index": null`
per requested count entry as appropriate.

## Exit codes

- `0` success
- `1` runtime failure (invalid mnemonic or derivation error)
- `2` usage error

## Examples

```bash
# One address per template from the default test mnemonic
./dist/all-address-types

# Five addresses per template from your mnemonic
./dist/all-address-types --count 5 --mnemonic "word1 word2 ... word12"

# Extract every address
./dist/all-address-types --count=10 | jq -r '.templates[].addresses[].address'
```
