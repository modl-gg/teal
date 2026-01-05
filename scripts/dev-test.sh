#!/bin/bash
set -e

# Dev testing script for teal
# Usage: ./scripts/dev-test.sh [rebuild|test-app|full]

ACTION=${1:-full}

build_teal() {
    echo "==> Building teal..."
    cargo build --release

    echo "==> Installing binaries..."
    sudo cp target/release/teald /usr/local/bin/
    sudo cp target/release/teal /usr/local/bin/

    echo "==> Build complete"
}

create_test_app() {
    APP_DIR="/var/apps/test-app"

    echo "==> Creating test application at $APP_DIR..."

    sudo mkdir -p "$APP_DIR"/{original,blue,green,logs,history}

    # Create a simple shell script that acts as our "app"
    sudo tee "$APP_DIR/original/app.sh" > /dev/null << 'EOF'
#!/bin/bash
PORT=${1:-3000}
echo "Test app starting on port $PORT..."
echo "PID: $$"

# Simple HTTP server using bash
while true; do
    echo -e "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nHello from port $PORT! PID=$$" | nc -l -p "$PORT" -q 1 2>/dev/null || true
done
EOF
    sudo chmod +x "$APP_DIR/original/app.sh"

    # Create teal config
    sudo tee "$APP_DIR/config.toml" > /dev/null << 'EOF'
[app]
name = "test-app"
run_as_user = "www-data"

[deployment]
runner = "shell"
command = "./app.sh $PORT"
health_check_path = "/"
health_check_timeout_secs = 30
stop_signal = "SIGTERM"
drain_time_secs = 5

[ports]
blue = 3001
green = 3002

[nginx]
domain = "test-app.local"
EOF

    echo "==> Test app created"
    echo "    Config: $APP_DIR/config.toml"
}

restart_daemon() {
    echo "==> Restarting teal daemon..."

    # Stop if running via systemd
    sudo systemctl stop teal 2>/dev/null || true

    # Kill any running teald
    sudo pkill teald 2>/dev/null || true
    sleep 1

    # Start in background with debug logging
    echo "==> Starting teald with debug logging..."
    sudo RUST_LOG=debug teald &
    sleep 2

    echo "==> Daemon started (PID: $(pgrep teald))"
}

test_commands() {
    echo ""
    echo "==> Testing teal commands..."
    echo ""

    echo "--- teal list ---"
    teal list

    echo ""
    echo "--- Registering test-app ---"
    teal register /var/apps/test-app/config.toml || true

    echo ""
    echo "--- teal list (after register) ---"
    teal list

    echo ""
    echo "--- Starting test-app ---"
    teal start test-app || true

    echo ""
    echo "--- teal list (after start) ---"
    teal list

    echo ""
    echo "--- Testing health endpoint ---"
    sleep 2
    curl -s http://localhost:3001/ || echo "(curl failed - might need nc installed)"
}

case $ACTION in
    rebuild)
        build_teal
        restart_daemon
        ;;
    test-app)
        create_test_app
        ;;
    full)
        build_teal
        create_test_app
        restart_daemon
        test_commands
        ;;
    *)
        echo "Usage: $0 [rebuild|test-app|full]"
        echo "  rebuild  - Build and reinstall teal, restart daemon"
        echo "  test-app - Create test application only"
        echo "  full     - Do everything (default)"
        exit 1
        ;;
esac

echo ""
echo "==> Done!"
echo ""
echo "Useful commands:"
echo "  teal list                    # List all apps"
echo "  teal start test-app          # Start the test app"
echo "  teal stop test-app           # Stop the test app"
echo "  teal redeploy test-app       # Blue/green deployment"
echo "  teal logs test-app -f        # Follow logs"
echo "  sudo journalctl -u teal -f   # Follow daemon logs"
