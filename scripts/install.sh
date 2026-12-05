#!/usr/bin/env bash
set -euo pipefail

# Eggman Access installer for Linux and macOS
# Usage:
#   ./scripts/install.sh            # Auto-detect (Docker if available, else build from source)
#   ./scripts/install.sh --docker   # Build and launch via Docker / Docker Compose
#   ./scripts/install.sh --source   # Build frontend + Rust backend locally and print run command
#   ./scripts/install.sh --run      # Build from source (if needed) and start immediately

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MODE="auto"
PORT="${EGGMAN_PORT:-8000}"

usage() {
  cat <<EOF
Eggman Access Installer (Linux & macOS)

Usage:
  ./scripts/install.sh [OPTIONS]

Options:
  --docker        Install and start using Docker (Compose v2, docker-compose, or plain docker)
  --source        Build frontend and Rust single-binary server from source
  --run           Build from source and launch the server immediately
  --port PORT     Host port for Docker or local server (default: 8000 for Docker, 8080 for source)
  -h, --help      Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --docker) MODE="docker"; shift ;;
    --source) MODE="source"; shift ;;
    --run) MODE="run"; shift ;;
    --port)
      if [[ $# -lt 2 ]]; then
        echo "Error: --port requires a value" >&2
        exit 1
      fi
      PORT="$2"
      shift 2
      ;;
    -h|--help) usage; exit 0 ;;
    *)
      echo "Unknown option: $1" >&2
      usage
      exit 1
      ;;
  esac
done

have_cmd() {
  command -v "$1" >/dev/null 2>&1
}

install_docker() {
  if ! have_cmd docker; then
    echo "Error: Docker is not installed. See docs/install-linux.md or docs/install-macos.md." >&2
    exit 1
  fi

  cd "$ROOT_DIR"
  echo "[Eggman Access] Starting Docker deployment on port ${PORT}..."

  if docker compose version >/dev/null 2>&1; then
    EGGMAN_PORT="$PORT" docker compose up -d --build
  elif have_cmd docker-compose; then
    EGGMAN_PORT="$PORT" docker-compose up -d --build
  else
    echo "[Eggman Access] Docker Compose plugin not found; falling back to plain docker build & run."
    docker build -t eggman-access .
    docker volume create eggman_data >/dev/null
    docker rm -f eggman-access >/dev/null 2>&1 || true
    docker run -d \
      --name eggman-access \
      --restart unless-stopped \
      -p "${PORT}:8080" \
      -v eggman_data:/data \
      -e BIND_ADDR="0.0.0.0:8080" \
      -e DATABASE_URL="sqlite:/data/eggman-access.db" \
      -e RUST_LOG="info" \
      eggman-access
  fi

  echo ""
  echo "Eggman Access is starting on http://localhost:${PORT}"
  echo "Health check: curl -fsS http://localhost:${PORT}/api/v1/health"
}

build_source() {
  local missing=0
  if ! have_cmd node || ! have_cmd npm; then
    echo "Error: Node.js (>= 20) and npm are required. See docs/install-linux.md or docs/install-macos.md." >&2
    missing=1
  fi
  if ! have_cmd cargo; then
    echo "Error: Rust & Cargo are required (install via https://rustup.rs). See docs/." >&2
    missing=1
  fi
  if [[ "$missing" -ne 0 ]]; then
    exit 1
  fi

  echo "[1/3] Building static frontend (frontend/dist)..."
  cd "$ROOT_DIR/frontend"
  npm ci
  npm run build

  echo "[2/3] Building single-binary Rust server (with embedded frontend)..."
  cd "$ROOT_DIR/backend"
  cargo build --release

  echo "[3/3] Preparing data directory..."
  mkdir -p "$ROOT_DIR/backend/data"

  echo ""
  echo "Build complete: $ROOT_DIR/backend/target/release/eggman-access-backend"
}

if [[ "$MODE" == "auto" ]]; then
  if have_cmd docker; then
    MODE="docker"
  else
    MODE="source"
  fi
fi

case "$MODE" in
  docker)
    install_docker
    ;;
  source)
    build_source
    echo "Run the server with:"
    echo "  cd \"$ROOT_DIR/backend\" && ./target/release/eggman-access-backend"
    echo "Then open http://localhost:8080"
    ;;
  run)
    build_source
    cd "$ROOT_DIR/backend"
    local_port="${EGGMAN_PORT:-8080}"
    if [[ "$PORT" != "8000" ]]; then
      local_port="$PORT"
    fi
    echo "Launching Eggman Access on http://localhost:${local_port} ..."
    exec env BIND_ADDR="0.0.0.0:${local_port}" ./target/release/eggman-access-backend
    ;;
esac
