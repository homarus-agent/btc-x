#!/usr/bin/env bash
set -euo pipefail

# Source common functions
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"

# Default values
BUILD_TYPE="debug"
TARGET=""
CLEAN=false

# Print usage information
print_usage() {
    echo "Usage: $0 [OPTIONS]"
    echo
    echo "Build all btcx_tools workspace members and copy binaries to dist/ directory."
    echo
    echo "Options:"
    echo "  --release           Build in release mode (default: debug)"
    echo "  --target TARGET     Build for specific target triple"
    echo "  --clean             Clean build directories before building"
    echo "  -h, --help          Show this help message"
    echo
    echo "Examples:"
    echo "  $0                  # Build debug binaries"
    echo "  $0 --release        # Build release binaries"
    echo "  $0 --clean --release # Clean and build release"
}

# Parse command line arguments
while [[ $# -gt 0 ]]; do
    case "$1" in
        --release)
            BUILD_TYPE="release"
            shift
            ;;
        --target)
            TARGET="$2"
            shift 2
            ;;
        --clean)
            CLEAN=true
            shift
            ;;
        -h|--help)
            print_usage
            exit 0
            ;;
        *)
            error "Unknown option: $1\nUse --help for usage information."
            ;;
    esac
done

# Clean if requested
if [[ "$CLEAN" == true ]]; then
    info "Cleaning build directories..."
    cargo clean
    rm -rf "$DIST_DIR"/*
fi

# Build all workspace members
info "Building all workspace members ($BUILD_TYPE)..."
cargo build --workspace $([[ "$BUILD_TYPE" == "release" ]] && echo "--release") $([[ -n "$TARGET" ]] && echo "--target $TARGET")

# Create list of crates to process
CRATES=(
    "explorers/blockstream-balance-loop:blockstream-balance-loop"
    "explorers/blockstream-tx:blockstream-tx"
    "explorers/broadcast-tx:broadcast-tx"
    "transactions/create-psbt:create-psbt"
    "transactions/create-tx:create-tx"
    "transactions/estimate-fee:estimate-fee"
    "transactions/fetch-utxos:fetch-utxos"
    "transactions/sign-tx:sign-tx"
    "derive/all-address-types:all-address-types"
    "derive/brain-wallet:brain-wallet"
    "derive/gen-electrum-wallets:gen-electrum-wallets"
    "derive/gen-descriptors:gen-descriptors"
    "derive/gen-bitcoin-core-descriptors:gen-bitcoin-core-descriptors"
    "derive/generate-mnemonic:generate-mnemonic"
    "derive/m-0-i:m-0-i"
    "derive/m-0h-0-i:m-0h-0-i"
    "derive/m-0h-0h-0h:m-0h-0h-0h"
    "derive/m-44h-0h-0h-0:m-44h-0h-0h-0"
    "derive/m-44h-0h-0h-0-i:m-44h-0h-0h-0-i"
    "derive/m-44h-0h-0h-1-i:m-44h-0h-0h-1-i"
    "derive/m-49h-0h-0h-0-i:m-49h-0h-0h-0-i"
    "derive/m-49h-0h-0h-1-i:m-49h-0h-0h-1-i"
    "derive/m-84h-0h-0h-0-i:m-84h-0h-0h-0-i"
    "derive/m-84h-0h-0h-1-i:m-84h-0h-0h-1-i"
    "derive/m-86h-0h-0h-0-i:m-86h-0h-0h-0-i"
    "derive/m-86h-0h-0h-1-i:m-86h-0h-0h-1-i"
    "derive/m-86h-0h-0h-i:m-86h-0h-0h-i"
    "derive/pre-hd-keygen:pre-hd-keygen"
)

# Process each crate
for crate_spec in "${CRATES[@]}"; do
    IFS=':' read -r crate_dir bin_name <<< "$crate_spec"
    
    # Determine source path based on target and build type
    target_dir=""
    if [[ -n "$TARGET" ]]; then
        target_dir="$TARGET/$([[ "$BUILD_TYPE" == "release" ]] && echo "release" || echo "debug")"
    else
        target_dir="$([[ "$BUILD_TYPE" == "release" ]] && echo "release" || echo "debug")"
    fi
    
    src_path="$PROJECT_ROOT/target/$target_dir/$bin_name"
    dest_path="$DIST_DIR/$bin_name"
    
    # Copy binary
    if [[ -f "$src_path" ]]; then
        copy_binary "$src_path" "$dest_path"
        post_process_binary "$dest_path"
    else
        error "Binary not found: $src_path"
    fi
done

# Copy library files if they exist
for lib_ext in so dll dylib; do
    lib_path="$PROJECT_ROOT/target/$([[ "$BUILD_TYPE" == "release" ]] && echo "release" || echo "debug")/libbtcx_lib.$lib_ext"
    if [[ -f "$lib_path" ]]; then
        copy_binary "$lib_path" "$DIST_DIR/libbtcx_lib.$lib_ext"
        post_process_binary "$DIST_DIR/libbtcx_lib.$lib_ext"
    fi
done

success "\nBuild completed successfully!"
echo "Binaries are available in: $DIST_DIR"
ls -lh "$DIST_DIR"
