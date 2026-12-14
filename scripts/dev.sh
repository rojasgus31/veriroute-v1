#!/usr/bin/env bash
# Start, stop and inspect the local gateway. Logs go to logs/gateway.log.
#   scripts/dev.sh start    build, stop any old gateway, start a new one in the background
#   scripts/dev.sh stop
#   scripts/dev.sh logs     follow the log (Ctrl-C to leave)
#   scripts/dev.sh status   health, providers and the last log lines
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p logs
PIDFILE=logs/gateway.pid
LOG=logs/gateway.log
URL=http://127.0.0.1:8080

stop() {
  if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
    kill "$(cat "$PIDFILE")"
    for _ in $(seq 1 50); do kill -0 "$(cat "$PIDFILE")" 2>/dev/null || break; sleep 0.1; done
  fi
  rm -f "$PIDFILE"
  # a gateway started some other way would still hold the port
  if lsof -nP -iTCP:8080 -sTCP:LISTEN >/dev/null 2>&1; then
    echo "Port 8080 is still in use by:"; lsof -nP -iTCP:8080 -sTCP:LISTEN; exit 1
  fi
}

case "${1:-status}" in
  start)
    cargo build -p app-gateway
    stop
    nohup target/debug/app-gateway >>"$LOG" 2>&1 &
    echo $! >"$PIDFILE"
    for _ in $(seq 1 50); do curl -fs "$URL/health" >/dev/null 2>&1 && break; sleep 0.2; done
    curl -fs "$URL/health" >/dev/null && echo "Gateway running (pid $(cat "$PIDFILE")). Logs: scripts/dev.sh logs" \
      || { echo "Gateway did not start. Last log lines:"; tail -20 "$LOG"; exit 1; }
    ;;
  stop) stop; echo "Stopped." ;;
  logs) tail -n 50 -f "$LOG" ;;
  status)
    curl -fs "$URL/health" || { echo "Gateway is not running."; exit 1; }
    echo
    curl -fs "$URL/v1/providers/leaderboard" | python3 -c '
import sys, json
for p in json.load(sys.stdin)["providers"]:
    key = "saved" if p["ready"] else "NOT saved"
    print("  %s: key %s, score %s, checks %s" % (p["name"], key, p["trust_score"], p["samples"]))
'
    echo "--- last log lines"; tail -15 "$LOG"
    ;;
  *) echo "usage: scripts/dev.sh start|stop|logs|status"; exit 1 ;;
esac
