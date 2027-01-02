#!/usr/bin/env bash
# 
# Generate mnemonic -> addresses -> check balances in one pipeline in a loop

set -uo pipefail

CLI_DIR="../../cli/dist"

"$CLI_DIR/generate-mnemonic" \
  | tee -a ./seeds.txt \
  | jq -r .bip39_mnemonic \
  | xargs -I {} "$CLI_DIR/m-44h-0h-0h-0-i" -n 3 --mnemonic "{}" \
  | jq -r '.addresses[].address' \
  > ./addresses.txt \
  && "$CLI_DIR/blockstream-balance-loop" --input ./addresses.txt