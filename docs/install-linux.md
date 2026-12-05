# Installing Eggman Access on Linux

Supports Debian/Ubuntu, Arch Linux, Fedora/RHEL, and Raspberry Pi OS (x86_64 and ARM64).

---

## Option 1: Docker (Recommended)

### 1. Install Docker & Docker Compose Plugin

**Debian / Ubuntu / Raspberry Pi OS:**
```bash
sudo apt update
sudo apt install -y git docker.io docker-compose-v2
sudo systemctl enable --now docker
sudo usermod -aG docker "$USER"
# Log out and back in (or run `newgrp docker`) for group membership to take effect
```

**Arch Linux / Manjaro / EndeavourOS:**
```bash
sudo pacman -S --needed git docker docker-compose
sudo systemctl enable --now docker
sudo usermod -aG docker "$USER"
```

**Fedora / RHEL / Rocky:**
```bash
sudo dnf install -y git docker docker-compose-plugin
sudo systemctl enable --now docker
sudo usermod -aG docker "$USER"
```

### 2. Clone and Start

```bash
git clone https://github.com/EggmanStudios5/EggmanACS.git eggman-access
cd eggman-access
./scripts/install.sh --docker
```

Or run Docker Compose directly (defaults to port `8000`; override with `EGGMAN_PORT=8080`):
```bash
docker compose up -d --build
```

> [!TIP]
> If your distro does not have the `docker compose` plugin installed, `./scripts/install.sh --docker` automatically falls back to plain `docker build` + `docker run`.

Verify:
```bash
curl -fsS http://localhost:8000/api/v1/health
```
Open **`http://localhost:8000`** in your browser to create the initial admin account.

---

## Option 2: Build Single Binary from Source (Bare Metal)

### 1. Install Prerequisites (Git, C toolchain, Node.js >= 20, Rust)

**Debian / Ubuntu:**
```bash
sudo apt update
sudo apt install -y git curl build-essential pkg-config
# Node.js 22 LTS (NodeSource or distro package >= 20)
curl -fsSL https://deb.nodesource.com/setup_22.x | sudo -E bash -
sudo apt install -y nodejs
# Rust toolchain
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

**Arch Linux:**
```bash
sudo pacman -S --needed git base-devel nodejs npm rustup
rustup default stable
```

**Fedora:**
```bash
sudo dnf install -y git gcc gcc-c++ make nodejs npm rust cargo
```

### 2. Build & Run

```bash
git clone https://github.com/EggmanStudios5/EggmanACS.git eggman-access
cd eggman-access
./scripts/install.sh --source
```

Run directly (listens on `http://localhost:8080` by default):
```bash
cd backend
./target/release/eggman-access-backend
```

### 3. Optional: Run as a `systemd` Service

```bash
sudo useradd --system --home-dir /var/lib/eggman-access --create-home --shell /usr/sbin/nologin eggman
sudo install -m 0755 backend/target/release/eggman-access-backend /usr/local/bin/eggman-access
sudo install -d -m 0755 /etc/eggman-access
sudo cp backend/.env.example /etc/eggman-access/eggman-access.env
sudo cp deploy/eggman-access.service /etc/systemd/system/eggman-access.service
sudo systemctl daemon-reload
sudo systemctl enable --now eggman-access
sudo systemctl status eggman-access
```

---

## Flashing ESP32 / ESP8266 Readers on Linux

1. Install PlatformIO CLI:
   ```bash
   python3 -m pip install --user platformio
   # Or via pipx: pipx install platformio
   ```
2. Grant your user serial-port permissions (then log out and back in):
   - **Debian / Ubuntu / Fedora:** `sudo usermod -aG dialout "$USER"`
   - **Arch Linux:** `sudo usermod -aG uucp "$USER"`
3. Flash over USB:
   ```bash
   cd firmware
   pio run -e esp32dev -t upload && pio device monitor -b 115200
   ```
   See [`docs/hardware-and-firmware.md`](hardware-and-firmware.md) for wiring tables and captive-portal setup.

---

## Next Steps

- Enable HTTPS & WebSockets: [`docs/reverse-proxy-tls.md`](reverse-proxy-tls.md)
- Wire & flash RFID readers: [`docs/hardware-and-firmware.md`](hardware-and-firmware.md)
