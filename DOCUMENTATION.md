# Teal - Blue/Green Deployment Manager Specification

**Version:** 1.0.0 **Language:** Rust **Primary Target:** Java Spring Applications (Extensible) **Primary Proxy:** Nginx (Extensible)

## 1\. Overview

`teal` is a process manager and deployment tool written in Rust designed to facilitate zero-downtime blue/green deployments. It functions similarly to `pm2` but with specialized logic for managing "color" states (Blue/Green), reverse proxy configurations (Nginx), deployment artifacts, and real-time health monitoring.

It consists of two parts:

1.  **The Teal Daemon (`teald`):** A background service (managed by systemd) that supervises application processes, handles health checks, manages log streams, and dispatches error notifications.

2.  **The Teal CLI (`teal`):** A command-line interface to interact with the daemon, configure apps, and trigger deployments.


## 2\. Architecture & Directory Structure

`teal` manages applications in a strict directory structure to ensure predictability.

### 2.1 Storage Layout

The App directory is configured during setup. `teal` verifies permissions before proceeding.

    /my-spring-app
        config.toml        # App-specific configuration
        /original          # The "Source of Truth" (Git/CI deposits artifacts here)
        /blue              # Deployment Slot A
        /green             # Deployment Slot B
        /history           # Metadata about previous deployments
        /logs              # Standard output/error logs (managed by Teal)




### 2.2 State Management

`teal` maintains a local SQLite database to track:

-   **App Registry** (Name, Config Path)

-   **Runtime State** (Current Color, Active PID, Assigned Port)

-   **History** (Deployment timestamps, versions, outcomes)


### 2.3 The Teal Daemon (Supervisor)

The daemon runs as a systemd service (`teal.service`), typically as root (to bind ports/manage nginx), but spawns apps as specific users.

-   **Detached Process Management:**

    -   `teald` spawns applications as **detached processes** (new session leaders).

    -   **Persistence:** If `teald` stops or restarts, the child applications **remain running**.

    -   **Adoption:** On startup, `teald` reads the active PIDs from the SQLite database. It verifies if the PIDs are still alive (via signal 0 or `/proc`) and resumes monitoring them.

-   **User Context:** Before spawning, the daemon drops privileges to the `run_as_user` defined in the app config.

-   **I/O Redirection:** Standard Output and Error are redirected **directly to files** at the OS level (e.g., `> out.log 2> err.log`). This ensures logs continue flowing even if the daemon is offline.

-   **Restart Policy:** The daemon periodically polls the PID. If a tracked PID vanishes, it checks the `restart_policy` and attempts to respawn the app.

-   **Error Reporting:** Listens for process crashes or health check failures. If a failure occurs, it triggers notifications (e.g., Discord Webhook) defined in the global config.

-   **IPC:** The CLI communicates with the Daemon via a Unix Domain Socket to issue commands.


## 3\. Core Concepts

### 3.1 The "Runner"

A trait defining how to start, stop, and monitor an application.

-   **JavaRunner (Default):** Understands JAR files, `java -jar`, and JVM flags.

-   **ShellRunner:** Runs arbitrary shell scripts.

-   **DockerRunner (Future):** Manages containers.


### 3.2 The "Proxy"

A trait defining how to route traffic.

-   **NginxProxy (Default):**

    -   Maintains an `include` directive in the main `nginx.conf`.

    -   Generates upstream config files pointing to `localhost:{PORT}`.

    -   Executes `nginx -s reload`.


## 4\. CLI Command Interface

### 4.1 `teal new`

Starts an interactive setup wizard. **Inputs:**

1.  **App Name:** (e.g., `inventory-service`)

2.  **Source Path:** Location of the artifact.

3.  **Start Command:** `java -jar app.jar --server.port={PORT}`

4.  **Run As User:** (Defaults to current CLI user, e.g., `ubuntu`).

5.  **Health Check Endpoint:** (Default: `/`) It should be able to determine it from it just working.


**Action:**

-   Creates directory structure.

-   Generates `config.toml`.

-   Registers app with the Daemon.


### 4.2 `teal list`

Displays a status table fetched from the Daemon.

| **App Name** | **Active Color** | **Port** | **PID** | **Status** | **Restarts** | **Uptime** | | inventory | Blue | 8081 | 1234 | HEALTHY | 0 | 2d 4h | | billing | Green | 8082 | 5678 | CRASHED | 3 | 5m |

### 4.3 `teal redeploy <app_name>`

Triggers the Blue/Green logic in the Daemon.

1.  **Identify State:** App is `Blue`.

2.  **Prepare:** Clean `Green`.

3.  **Clone:** Copy `original` -> `Green`.

4.  **Launch:** Daemon drops privileges to `run_as_user` and spawns detached process in `Green` on new port (e.g., 8083).

5.  **Verify:** Daemon polls Health Check URL.

6.  **Switch:**

    -   Update Nginx upstream config.

    -   Reload Nginx.

7.  **Cleanup:** Daemon sends `SIGTERM` to `Blue` PID.


### 4.4 `teal logs <app_name>`

Stream logs for a specific application.

-   Flags: `--lines 50`, `--follow`.

-   Reads from the active log file managed by `logrotate`.

-   Does not rely on daemon pipes.


### 4.5 `teal install`

A setup script (requires `sudo`) that:

1.  Installs the `teal` binary to `/usr/local/bin`.

2.  Sets up the `teal.service` systemd unit.

3.  Configures `sudoers` to allow the `teal` user to run `nginx -s reload` without a password.

4.  **Log Rotation:** Generates a `/etc/logrotate.d/teal` configuration file to rotate logs in app directories (daily, compress, keep 7).

5.  Creates the global configuration file `/etc/teal/global.toml`.


### 4.6 `teal config`

Interface for reading and writing global settings in `/etc/teal/global.toml`.

-   **`teal config list`**: Displays all global configuration keys and values.

-   **`teal config get <key>`**: Returns the value of a specific key (e.g., `teal config get notifications.enabled`).

-   **`teal config set <key> <value>`**: Updates a setting (requires `sudo`).

    -   Example: `sudo teal config set notifications.discord.enabled false`


### 4.7 `teal edit <app_name>`

Opens the specified application's `config.toml` in the system default editor (e.g., `$EDITOR`, `nano`, or `vi`).

-   **Action:**

    1.  Opens file for editing.

    2.  **Validation:** Upon save and exit, `teal` parses the TOML. If invalid, it prompts the user to re-edit or discard changes.

    3.  **Reload:** If valid, `teal` sends a `reload_config` signal to the Daemon.

        -   **Immediate Effect:** Changes to `restart_policy`, `report_errors`, or `health_check_timeout` are applied immediately to the monitoring logic.

        -   **Deferred Effect:** Changes to `start_command` or `paths` take effect on the next deployment.


## 5\. Configuration

### 5.1 Global Configuration (`/etc/teal/global.toml`)

Manages system-wide settings and notification channels.

    [daemon]
    socket_path = "/var/run/teal.sock"
    log_level = "info"
    
    [notifications]
    enabled = true
    # Support for multiple providers
    [[notifications.discord]]
    webhook_url = "[https://discord.com/api/webhooks/](https://discord.com/api/webhooks/)..."
    events = ["crash", "deployment_failure"]




### 5.2 App Configuration (`config.toml`)

Located in the application root.

    [app]
    name = "inventory-service"
    type = "java"
    run_as_user = "ubuntu" # User to drop privileges to
    
    [deployment]
    start_command = "java -jar target/app.jar --server.port={PORT}"
    health_check_url = "http://localhost:{PORT}/actuator/health"
    health_check_timeout_seconds = 60
    stop_signal = "SIGTERM"
    
    [resilience]
    restart_policy = "on-failure" # "always", "on-failure", "no"
    max_retries = 5
    restart_delay_ms = 3000
    report_errors = true # Send global notifications for this app
    
    [logs]
    dir = "./logs"
    stdout_file = "app.out.log"
    stderr_file = "app.err.log"
    # Note: Rotation handled by system logrotate, not teal directly
    
    [proxy]
    type = "nginx"
    domain = "inventory.api.com"
    
    [paths]
    original = "./original"
    blue = "./blue"
    green = "./green"




## 6\. Implementation Phases

### Phase 1: Core & Supervisor

-   `teald` daemon process implementation.

-   **Detached Process Spawning** and PID Adoption logic.

-   `teal install` script for systemd, sudoers, and **logrotate**.

-   Basic Nginx reloading.


### Phase 2: Resilience & Notifications

-   **Error Monitoring:** Real-time crash detection (via PID polling).

-   **Notification System:** Discord webhook integration for crashes/failures.

-   **Restart Policies:** Implementing `on-failure` logic.

-   Interactive `teal new` wizard.

-   `teal config` and `teal edit` implementation.

-   SQLite integration.


### Phase 3: Extensions

-   Docker support.

-   Rollback commands.

-   Remote artifact fetching.

