#!/bin/bash
# Quick rebuild for development iteration
# Usage: ./scripts/quick-rebuild.sh

set -e

echo "==> Building..."
cargo build --release

echo "==> Installing..."
sudo cp target/release/teald /usr/local/bin/
sudo cp target/release/teal /usr/local/bin/

echo "==> Restarting daemon..."
sudo pkill teald 2>/dev/null || true
sleep 1
sudo RUST_LOG=debug teald &

echo "==> Done! Daemon PID: $(pgrep teald)"
