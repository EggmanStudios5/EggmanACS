# Installing Eggman Access on macOS

Supports both **Apple Silicon (M1/M2/M3/M4)** and **Intel** Macs.

---

## Option 1: Docker (Recommended)

### 1. Install a Docker Runtime

Install **Docker Desktop**, **OrbStack**, or **Colima** via Homebrew:

```bash
# Option A: Docker Desktop
brew install --cask docker

# Option B: Lightweight alternative (OrbStack)
brew install --cask orbstack

# Option C: Open-source CLI runtime (Colima + Docker CLI + Compose)
brew install docker docker-compose colima
colima start
```

Open Docker Desktop (or OrbStack) once so the Docker daemon is running.

### 2. Clone and Start

```bash
git clone https://github.com/EggmanStudios5/EggmanACS.git eggman-access
cd eggman-access
./scripts/install.sh --docker
```

Or run Compose directly (defaults to port `8000`; override with `EGGMAN_PORT=8080`):
```bash
docker compose up -d --build
```

Verify:
```bash
curl -fsS http://localhost:8000/api/v1/health
```
Open **`http://localhost:8000`** in Safari/Chrome to complete first-run setup.

---

## Option 2: Build Single Binary from Source (Native macOS)

### 1. Install Prerequisites

```bash
# Xcode Command Line Tools (C compiler & linker)
xcode-select --install

# Node.js (>= 20) & Rust toolchain
brew install node rustup
rustup-init -y
source "$HOME/.cargo/env"
```

### 2. Build & Run

```bash
git clone https://github.com/EggmanStudios5/EggmanACS.git eggman-access
cd eggman-access
./scripts/install.sh --run
```

Or step-by-step:
```bash
cd frontend && npm ci && npm run build
cd ../backend && cargo test && cargo build --release
mkdir -p data
./target/release/eggman-access-backend
```

Open **`http://localhost:8080`** in your browser.

---

## Flashing ESP32 / ESP8266 Readers on macOS

1. Install PlatformIO CLI:
   ```bash
   brew install platformio
   ```
2. If your ESP board does not appear under `/dev/cu.usbserial-*` or `/dev/cu.SLAB_USBtoUART`:
   - Install the **Silicon Labs CP210x** or **WCH CH340/CH341** macOS driver depending on your board's USB-UART chip.
   - Use a data-capable USB cable (charge-only cables will not enumerate a serial port).
3. Flash and monitor:
   ```bash
   cd firmware
   pio run -e esp32dev -t upload && pio device monitor -b 115200
   ```
   See [`docs/hardware-and-firmware.md`](hardware-and-firmware.md) for ESP32/ESP8266 pinouts and captive-portal provisioning.

---

## Next Steps

- Enable HTTPS & WebSockets: [`docs/reverse-proxy-tls.md`](reverse-proxy-tls.md)
- Wire & flash RFID readers: [`docs/hardware-and-firmware.md`](hardware-and-firmware.md)
