# Derivation Paths & Tools Notes

Contents:
1. [Derivation Path Programs (chronological)](#1-derivation-path-programs-chronological)
2. [Utility Programs](#2-utility-programs)

## 1. Derivation Path Programs (chronological)

| Program                                                  | Standard / Wallet                  | Derivation Path     | Address Type | Usage / reality                     | Notes / Era                                                                                    |
| -------------------------------------------------------- | ---------------------------------- | ------------------- | ------------ | ----------------------------------- | ---------------------------------------------------------------------------------------------- |
| <code style="white-space:nowrap">pre-hd-keygen</code>    | Pre-HD / early wallets             | (no path)           | P2PKH        | Historical                          | 2009–2011, non-deterministic keys                                                              |
| <code style="white-space:nowrap">m-0-i</code>            | Early Electrum                     | m/0/{i}             | P2PKH        | Historical                          | Electrum legacy receive (~2011)                                                                |
| <code style="white-space:nowrap">multibit-classic</code> | MultiBit Classic                   | (no path)           | P2PKH        | Historical                          | 2011–2015, non-HD wallet software                                                              |
| <code style="white-space:nowrap">m-0h-0h-0h</code>       | Bitcoin Core (old HD account)      | m/0'/0'/0'          | P2PKH        | Historical                          | Bitcoin Core old HD first receive (2012); not MultiBit HD                                      |
| <code style="white-space:nowrap">m-0h-0h-ih</code>       | Bitcoin Core (old HD, hardened)    | m/0'/0'/i'          | P2PKH        | Historical                          | Bitcoin Core old HD receive (2012); workspace only                                             |
| <code style="white-space:nowrap">m-0h-1h-ih</code>       | Bitcoin Core (old change, hard.)   | m/0'/1'/i'          | P2PKH        | Historical                          | Bitcoin Core old HD change (2012); workspace only                                              |
| <code style="white-space:nowrap">m-0h-0-i</code>         | MultiBit HD / Bread / Electrum 2.x | m/0'/0/{i}          | P2PKH        | Historical                          | MultiBit HD receive (2014); Bread/Electrum 2.x (2015); MultiBit Classic (2011–2015) was non-HD |
| <code style="white-space:nowrap">m-44h-0h-0h-0</code>    | BIP44 (external chain node)        | m/44'/0'/0'/0       | P2PKH        | Not an address path                 | BIP44 external-chain xpub boundary (2014); addresses live at /0/{i}                            |
| <code style="white-space:nowrap">m-44h-0h-0h-0-i</code>  | BIP44 (Legacy)                     | m/44'/0'/0'/0/{i}   | P2PKH        | Standard                            | Standard BIP44 receive (2014)                                                                  |
| <code style="white-space:nowrap">m-44h-0h-0h-1-i</code>  | BIP44 (Legacy change)              | m/44'/0'/0'/1/{i}   | P2PKH        | Standard                            | Standard BIP44 change (2014)                                                                   |
| <code style="white-space:nowrap">m-49h-0h-0h-0-i</code>  | BIP49 (Nested SegWit)              | m/49'/0'/0'/0/{i}   | P2SH-P2WPKH  | Standard                            | BIP49 (2016)                                                                                   |
| <code style="white-space:nowrap">m-49h-0h-0h-1-i</code>  | BIP49 (change)                     | m/49'/0'/0'/1/{i}   | P2SH-P2WPKH  | Standard                            | BIP49 change (2016)                                                                            |
| <code style="white-space:nowrap">m-84h-0h-0h-0-i</code>  | BIP84 (Native SegWit)              | m/84'/0'/0'/0/{i}   | P2WPKH       | Standard                            | BIP84 (2017) – most common today                                                               |
| <code style="white-space:nowrap">m-84h-0h-0h-1-i</code>  | BIP84 (change)                     | m/84'/0'/0'/1/{i}   | P2WPKH       | Standard                            | BIP84 change (2017)                                                                            |
| <code style="white-space:nowrap">m-86h-0h-0h-i</code>    | BIP86 (raw account)                | m/86'/0'/0'/0/{i}   | P2TR         | Reporting bug                       | BIP86 (2021); walks m/86'/0'/0'/0/{i}, reports m/86'/0'/0'/{i}                                 |
| <code style="white-space:nowrap">m-86h-0h-0h-0-i</code>  | BIP86 (Taproot)                    | m/86'/0'/0'/0/{i}   | P2TR         | Standard                            | BIP86 (2021)                                                                                   |
| <code style="white-space:nowrap">m-86h-0h-0h-1-i</code>  | BIP86 (change)                     | m/86'/0'/0'/1/{i}   | P2TR         | Standard                            | BIP86 change (2021)                                                                            |

## 2. Utility Programs

### Repo sweep / key utilities

| Program                                                   | Standard / Wallet                 | Derivation Path     | Address Type | Usage / reality                     | Notes / Era                                                                      |
| --------------------------------------------------------- | --------------------------------- | ------------------- | ------------ | ----------------------------------- | -------------------------------------------------------------------------------- |
| <code style="white-space:nowrap">all-address-types</code> | All derivation templates          | (all paths)         | Mixed        | Utility                             | Repo sweep utility; no wallet era                                                |
| <code style="white-space:nowrap">brain-wallet</code>      | Brain wallet                      | (passphrase hash)   | P2PKH        | Utility                             | Early brain-wallet era (~2011–2015); intentionally weak                          |
| <code style="white-space:nowrap">generate-mnemonic</code> | BIP39 mnemonic                    | —                   | —            | Utility                             | BIP39 (2013); repo utility                                                       |
| <code style="white-space:nowrap">gen-wallets</code>       | Electrum / BTCPay wallet files    | m/44'–86'/{c}'/{a}' | Mixed        | Utility                             | Seed file, single mnemonic, master key or WIF; batch BIP44/49/84/86 accounts     |

### Blockstream / Esplora network tools

| Program                                                          | Standard / Wallet                 | Derivation Path     | Address Type | Usage / reality                     | Notes / Era                                                                      |
| ---------------------------------------------------------------- | --------------------------------- | ------------------- | ------------ | ----------------------------------- | -------------------------------------------------------------------------------- |
| <code style="white-space:nowrap">blockstream-balance-loop</code> | Address balance loop              | —                   | —            | Utility                             | Modern Blockstream/Esplora tool; no wallet era                                   |
| <code style="white-space:nowrap">blockstream-tx</code>           | Transaction lookup                | —                   | —            | Utility                             | Modern Blockstream/Esplora tool; no wallet era                                   |
| <code style="white-space:nowrap">broadcast-tx</code>             | Broadcast transaction             | —                   | —            | Utility                             | Modern Blockstream/Esplora tool; no wallet era                                   |

### Transaction building tools

| Program                                              | Standard / Wallet                 | Derivation Path     | Address Type | Usage / reality                     | Notes / Era                                                                      |
| ---------------------------------------------------- | --------------------------------- | ------------------- | ------------ | ----------------------------------- | -------------------------------------------------------------------------------- |
| <code style="white-space:nowrap">create-tx</code>    | Create transaction                | —                   | —            | Utility                             | Repo transaction tool; no wallet era                                             |
| <code style="white-space:nowrap">estimate-fee</code> | Fee estimation                    | —                   | —            | Utility                             | Repo transaction tool; no wallet era                                             |
| <code style="white-space:nowrap">fetch-utxos</code>  | Fetch UTXOs                       | —                   | —            | Utility                             | Repo transaction tool; no wallet era                                             |
| <code style="white-space:nowrap">sign-tx</code>      | Sign transaction                  | —                   | —            | Utility                             | Repo transaction tool; no wallet era                                             |
