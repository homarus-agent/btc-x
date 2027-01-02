# Tool Documentation

Each CLI program has its own usage document:

## Derivation and key tools

- [`generate-mnemonic`](generate-mnemonic.md)
- [`gen-electrum-wallets`](gen-electrum-wallets.md)
- [`gen-descriptors`](gen-descriptors.md)
- [`gen-bitcoin-core-descriptors`](gen-bitcoin-core-descriptors.md)
- [`brain-wallet`](brain-wallet.md)
- [`pre-hd-keygen`](pre-hd-keygen.md)
- [`all-address-types`](all-address-types.md)
- [`m-0-i`](m-0-i.md)
- [`m-0h-0-i`](m-0h-0-i.md)
- [`m-0h-0h-0h`](m-0h-0h-0h.md)
- [`m-44h-0h-0h-0`](m-44h-0h-0h-0.md)
- [`m-44h-0h-0h-0-i`](m-44h-0h-0h-0-i.md)
- [`m-44h-0h-0h-1-i`](m-44h-0h-0h-1-i.md)
- [`m-49h-0h-0h-0-i`](m-49h-0h-0h-0-i.md)
- [`m-49h-0h-0h-1-i`](m-49h-0h-0h-1-i.md)
- [`m-84h-0h-0h-0-i`](m-84h-0h-0h-0-i.md)
- [`m-84h-0h-0h-1-i`](m-84h-0h-0h-1-i.md)
- [`m-86h-0h-0h-0-i`](m-86h-0h-0h-0-i.md)
- [`m-86h-0h-0h-1-i`](m-86h-0h-0h-1-i.md)
- [`m-86h-0h-0h-i`](m-86h-0h-0h-i.md)

## Transactions

- [`create-psbt`](create-psbt.md)
- [`create-tx`](create-tx.md)
- [`sign-tx`](sign-tx.md)
- [`fetch-utxos`](fetch-utxos.md)
- [`estimate-fee`](estimate-fee.md)

## Explorers and network tools

- [`blockstream-balance-loop`](blockstream-balance-loop.md)
- [`blockstream-tx`](blockstream-tx.md)
- [`broadcast-tx`](broadcast-tx.md)

## Audit

- [`audit-wallet.sh`](audit-wallet.md)

All tools follow [`../CLI_CONVENTIONS.md`](../CLI_CONVENTIONS.md).

## Shared library (`derive/lib/`)

`btcx_gen` holds everything the derive binaries share: BIP39 parsing and seed
derivation, BIP32 extended key derivation (including the SLIP-132
`x`/`y`/`z`/`t`/`u`/`v` `pub`/`prv` key versions), the four address encoders,
WIF encoding for mainnet, testnet, signet and regtest, Electrum/BTCPay wallet file generation, public/private output
descriptor generation, the JSON report types and the CLI parsing.
