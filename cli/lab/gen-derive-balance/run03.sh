#!/usr/bin/env bash
# 
# Generate mnemonic -> addresses -> check balances in one pipeline in a loop
# checks if an input contains at least one line that does not include the exact text 

set -uo pipefail

MNEMONIC_FILE="seeds.txt"
ADDRESSES_FILE="addresses.txt"
CLI_DIR="../../cli/dist"
DELAY=15 # Seconds to wait on each iteration (60 seconds = 1 minute)
COUNT=1000 # Number of times the loop should run

for ((i = 1; i <= COUNT; i++)); do
  "$CLI_DIR/generate-mnemonic" -s 128 \
    | jq -r .bip39_mnemonic \
    | tee $MNEMONIC_FILE \
    | xargs -I {} "$CLI_DIR/m-44h-0h-0h-0-i" -n 3 --mnemonic "{}" \
    | jq -r '.addresses[].address' > $ADDRESSES_FILE \
    && "$CLI_DIR/blockstream-balance-loop" --input "$ADDRESSES_FILE" \
          | tee /dev/tty \
          | grep -q -v "Balance: 0 satoshis" \
          && break
    echo "Iteration $i of $COUNT at $(date '+%H:%M:%S')"
    sleep "$DELAY"
done