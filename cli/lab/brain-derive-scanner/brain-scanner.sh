#!/usr/bin/env bash
#
# 

set -uo pipefail

xargs -a ./quotes.txt -d '\n' -I {} ../../cli/dist/brain-wallet --passphrase "{}" | \
  jq -r '.address' | \
  grep -F -f <(cut -d, -f3 ./early-btc-scanner-block-175.csv | grep -v '^$')
