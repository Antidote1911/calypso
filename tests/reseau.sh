#!/usr/bin/env bash
# Lancer depuis la racine du projet. Les deux sessions D-Bus sont privées.
set -euo pipefail
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_BUILD_DIR="$PWD/target"
mkdir -p "$PWD/target/essais"
binary=$(cargo test --locked --no-run --message-format=json | python -c '
import json,sys
print(next(j["executable"] for j in map(json.loads,sys.stdin) if j.get("executable")))')
for protocol in ftp sftp; do
(
    export HOME
    HOME=$(mktemp -d "$PWD/target/essais/$protocol-XXXXXXXX")
    export XDG_RUNTIME_DIR="$HOME/session" XDG_CACHE_HOME="$HOME/cache" XDG_CONFIG_HOME="$HOME/.config"
    export XDG_DATA_HOME="$HOME/share" TMPDIR="$HOME" LC_ALL=C
    unset SSH_AUTH_SOCK CALYPSO_TEST_SFTP
    mkdir -m 700 "$XDG_RUNTIME_DIR" "$HOME/bin"
    if [[ $protocol == sftp ]]; then
        export CALYPSO_TEST_SFTP=1
        cat > "$HOME/bin/ssh" <<'SSH'
#!/bin/sh
exec /usr/bin/ssh -F /dev/null -o ControlPath=none -o ControlMaster=no \
    -o StrictHostKeyChecking=yes -o "UserKnownHostsFile=$HOME/known_hosts" \
    -o IdentityAgent=none -o IdentitiesOnly=yes -o IdentityFile=none "$@"
SSH
        chmod 700 "$HOME/bin/ssh"
        export PATH="$HOME/bin:$PATH"
    fi
    python tests/serveur.py "$protocol" > "$HOME/server.log" 2>&1 &
    server=$!
    trap 'kill "$server" 2>/dev/null || true' EXIT
    for attempt in {1..100}; do
        if [[ -s "$HOME/port" ]]; then break; fi
        sleep 0.1
    done
    if [[ ! -s "$HOME/port" ]]; then cat "$HOME/server.log"; exit 1; fi
    export CALYPSO_TEST_PORT
    CALYPSO_TEST_PORT=$(cat "$HOME/port")
    echo "Essai $protocol"
    timeout 90 dbus-run-session -- "$binary" network::tests::loopback --ignored --nocapture
)
done
