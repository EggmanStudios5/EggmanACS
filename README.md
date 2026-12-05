# Self-hosted RFID/NFC door access control, attendance tracking, and live room occupancy with ESP32 & ESP8266

Need to unlock doors, log attendance, or display live room capacity using inexpensive RC522/NFC card readers — without cloud subscriptions, proprietary panels, or reflashing firmware just to change Wi-Fi? **Eggman Access** is an open-source platform that runs as a single Rust binary (SQLite + web UI built in) paired with offline-first ESP32 / ESP8266 edge readers.

Deploy it for a makerspace, school canteen, office, gym, or club — and customize every label, custom member field, access schedule, and capacity threshold from the browser without editing source code.

---

## Install by Operating System

Choose your OS below for step-by-step prerequisites, Docker setup, native bare-metal builds, and USB-serial driver instructions:

| Platform | Recommended One-Command Install | Full Guide |
| :--- | :--- | :--- |
| **Linux** (Debian/Ubuntu, Arch, Fedora, RPi) | `./scripts/install.sh --docker` *(or `--source`)* | [`docs/install-linux.md`](docs/install-linux.md) |
| **macOS** (Apple Silicon & Intel) | `./scripts/install.sh --docker` *(or `--run`)* | [`docs/install-macos.md`](docs/install-macos.md) |
| **Windows 10 / 11** (PowerShell / Docker Desktop) | `.\scripts\install.ps1 -Mode Docker` *(or `-Mode Run`)* | [`docs/install-windows.md`](docs/install-windows.md) |
| **ESP32 / ESP8266 Readers** (RC522 + PlatformIO) | `cd firmware && pio run -e esp32dev -t upload` | [`docs/hardware-and-firmware.md`](docs/hardware-and-firmware.md) |

---

## Repository Structure

```text
eggman-access/
├── backend/                     # Rust server (Axum, sqlx + SQLite, Argon2id, JWT, WebSockets, rust-embed)
│   └── .env.example             # Bare-metal environment variable template
├── frontend/                    # Vite + React + TypeScript + Tailwind CSS UI (embedded into backend binary)
├── firmware/                    # PlatformIO C++ firmware for ESP32 (esp32dev) & ESP8266 (d1_mini) + RC522
├── scripts/                     # Cross-platform installation helpers
│   ├── install.sh               # Linux & macOS installer (Docker / plain docker fallback / build from source)
│   └── install.ps1              # Windows PowerShell installer (Docker / native .exe build from source)
├── deploy/                      # Production reverse-proxy & service templates
│   ├── Caddyfile.example        # Caddy automatic HTTPS & LAN internal TLS config
│   ├── nginx.conf.example       # Nginx HTTPS + WebSocket reverse-proxy config
│   └── eggman-access.service    # Linux systemd unit for bare-metal deployments
├── docs/                        # OS-specific install guides, wiring tables, and TLS proxy guides
│   ├── install-linux.md
│   ├── install-macos.md
│   ├── install-windows.md
│   ├── hardware-and-firmware.md
│   └── reverse-proxy-tls.md
├── .env.example                 # Docker Compose environment template (port, TLS proxy flags)
├── Dockerfile                   # Multi-stage build (frontend + Rust binary into minimal Debian image)
├── docker-compose.yml           # Single-command deployment with persistent /data volume (default port 8000)
├── LICENSE                      # GNU Affero General Public License v3.0 (AGPL-3.0-or-later)
└── README.md
```

---

## Quick Start (All Operating Systems)

### 1. Clone the repository

```bash
git clone https://github.com/EggmanStudios5/EggmanACS.git eggman-access
cd eggman-access
```

### 2. Install & Launch

#### Linux & macOS
```bash
# Docker (auto-detects `docker compose`, `docker-compose`, or plain `docker` fallback)
./scripts/install.sh --docker

# Or build & launch native single binary without Docker (requires Node >= 20 & Rust)
./scripts/install.sh --run
```

#### Windows (PowerShell)
```powershell
# Docker Desktop (WSL 2 backend)
.\scripts\install.ps1 -Mode Docker

# Or build & launch native Windows .exe without Docker (requires Node >= 20, Rustup & VS C++ Build Tools)
.\scripts\install.ps1 -Mode Run -Port 8080
```

#### Manual Docker Compose (Linux, macOS, Windows)
```bash
# Optional: copy .env.example to .env to change EGGMAN_PORT (default 8000) or enable TLS proxy flags
docker compose up -d --build
```

#### Manual Plain `docker` (if Compose plugin is not installed)
```bash
docker build -t eggman-access .
docker volume create eggman_data
docker run -d --name eggman-access --restart unless-stopped \
  -p 8000:8080 \
  -v eggman_data:/data \
  eggman-access
```

### 3. Verify & Complete First-Run Setup

- **Linux / macOS:** `curl -fsS http://localhost:8000/api/v1/health`
- **Windows (PowerShell):** `Invoke-RestMethod http://localhost:8000/api/v1/health`

Open **`http://localhost:8000`** (Docker default) or **`http://localhost:8080`** (bare-metal default) in your browser to create the initial `admin` account.

> [!IMPORTANT]
> Persistent data (`eggman-access.db` and auto-generated `.eggman_secrets.json`) is stored in the `eggman_data` Docker volume mounted at `/data` (or `./backend/data` when running bare-metal). Download consistent SQLite backups anytime from **Settings -> Backup** (`GET /api/v1/system/backup`).

---

## Core Capabilities

- **Single-Binary + SQLite:** Axum backend embeds the compiled React + TypeScript + Tailwind frontend (`rust-embed`) and stores all state in SQLite (no Postgres or Redis required).
- **Modular by Configuration:** Customize Organization Name, Logo, Accent Color, terminology (`Member` -> `Student`/`Employee`/`Visitor`, `Zone` -> `Canteen`/`Room`/`Gate`), and dynamic JSON custom fields for members without schema migrations.
- **Three Zone Modes:**
  - `occupancy`: Tracks live headcount via toggle or dedicated `in`/`out` readers with configurable capacity thresholds (`green`/`yellow`/`red`) and a zero-chrome hallway Kiosk View (`/kiosk/:zone_id`).
  - `attendance`: Records clock-in/clock-out pairs and computes daily/member duration reports with CSV export.
  - `access_control`: Evaluates group permissions + day-of-week/time windows and instructs door readers to pulse a strike/maglock relay (`GRANT` / `DENY`).
- **Offline-First Edge Firmware:** ESP32 and ESP8266 readers provision over a captive portal (`EggmanAccess-Setup-XXXX`), cache HMAC-SHA256 allowlist digests in LittleFS, queue scans in a bounded 256-slot ring buffer when offline, and auto-flush batches when connectivity returns.
- **Privacy & Retention:** Server-side HMAC-SHA256 UID hashing, optional **Anonymous Capacity Mode** (stores salted hashes without linking personal profiles), and configurable log auto-pruning.
- **Security & Integrations:** Argon2id passwords, HttpOnly JWT sessions with RBAC (`admin`, `operator`, `kiosk`), revocable per-device bearer tokens, login/scan rate limiting, mutation audit logs, and HMAC-SHA256 signed outgoing webhooks.

---

## Configuration & Environment Variables

Copy [`.env.example`](.env.example) to `.env` for Docker Compose, or [`backend/.env.example`](backend/.env.example) to `backend/.env` for bare-metal runs. All backend defaults live in [`backend/src/config.rs`](backend/src/config.rs):

| Variable | Default | Description |
| :--- | :--- | :--- |
| `EGGMAN_BIND_HOST` | `0.0.0.0` | Docker Compose host bind address (set `127.0.0.1` behind a local reverse proxy) |
| `EGGMAN_PORT` | `8000` | Docker Compose host port mapped to container port `8080` |
| `BIND_ADDR` | `0.0.0.0:8080` | HTTP listen address inside the server binary |
| `DATABASE_URL` | `sqlite:./data/eggman-access.db` (`sqlite:/data/eggman-access.db` in Docker) | SQLite database URI |
| `COOKIE_SECURE` | `false` | Set `"true"` when serving behind an HTTPS reverse proxy |
| `TRUST_PROXY` | `false` | Set `"true"` behind Caddy/Nginx so `X-Forwarded-For` / `X-Real-IP` identify client IPs |
| `JWT_TTL_SECS` | `28800` | Web session cookie lifetime in seconds (8 hours default) |
| `CORS_ORIGIN` | unset | Optional allowed origin if hosting frontend separately during development |
| `BOOTSTRAP_ADMIN_USER` | `admin` | Username used when `BOOTSTRAP_ADMIN_PASS` is provided on an empty DB |
| `BOOTSTRAP_ADMIN_PASS` | unset | Optional headless first-run admin password |
| `LOGIN_RATE_LIMIT_PER_MIN` | `10` | Per-IP login attempts allowed per minute |
| `SCAN_RATE_LIMIT_PER_MIN` | `120` | Per-device scan requests allowed per minute |
| `JWT_SECRET` | auto-generated | Optional >= 32-char secret overriding `.eggman_secrets.json` |
| `UID_HMAC_SECRET` | auto-generated | Optional >= 32-char secret overriding `.eggman_secrets.json` |
| `DEVICE_TOKEN_SECRET` | auto-generated | Optional >= 32-char secret overriding `.eggman_secrets.json` |
| `OFFLINE_CACHE_SECRET` | auto-generated | Optional >= 32-char secret overriding `.eggman_secrets.json` |
| `RUST_LOG` | `info` | Tracing log filter (`info`, `debug`, `tower_http=debug`) |

---

## Reverse-Proxy TLS Setup

For production deployments, terminate HTTPS with Caddy or Nginx using the ready-made templates in [`deploy/Caddyfile.example`](deploy/Caddyfile.example) and [`deploy/nginx.conf.example`](deploy/nginx.conf.example), and set `COOKIE_SECURE=true` and `TRUST_PROXY=true` in `.env`.

See [`docs/reverse-proxy-tls.md`](docs/reverse-proxy-tls.md) for complete Caddy (Let's Encrypt & LAN `tls internal` + CA export) and Nginx WebSocket configurations.

---

## Hardware Wiring & ESP32 / ESP8266 Firmware

> [!CAUTION]
> **The MFRC522 RFID reader is strictly a 3.3 V device.** Never connect its `3.3V` pin to a `5V` / `VIN` pin on an ESP32 or ESP8266 board.

Full pinout tables (ESP32 `esp32dev` & ESP8266 `d1_mini`), door strike relay safety notes, PlatformIO flashing commands, captive-portal setup (`EggmanAccess-Setup-XXXX`), and LED/buzzer pattern tables live in [`docs/hardware-and-firmware.md`](docs/hardware-and-firmware.md).

Quick flash:
```bash
cd firmware
pio run -e esp32dev -t upload && pio device monitor -b 115200
```

---

## Outgoing Webhooks & Signature Verification

Configured webhooks receive HTTP `POST` JSON envelopes for `scan.granted`, `scan.denied`, `zone.capacity_reached`, `device.offline`, and `webhook.test`.

Every delivery includes:
- `X-Eggman-Event`: Event name
- `X-Eggman-Timestamp`: Unix epoch seconds
- `X-Eggman-Signature`: `sha256=<lowercase_hex_hmac>`

Verify signatures in receivers by computing HMAC-SHA256 using your webhook secret over `<X-Eggman-Timestamp>.<raw_request_body>`:

```python
import hmac, hashlib

def verify_eggman_webhook(secret: str, timestamp: str, raw_body: bytes, header_sig: str) -> bool:
    message = f"{timestamp}.".encode("utf-8") + raw_body
    expected = "sha256=" + hmac.new(secret.encode("utf-8"), message, hashlib.sha256).hexdigest()
    return hmac.compare_digest(expected, header_sig)
```

---

## Security & Privacy Architecture Note (RC522 UIDs vs. Cryptographic NFC)

> [!WARNING]
> **Read this before deploying RC522 readers on sensitive physical doors.** Security depends on *both* the software stack and the card cryptography you choose.

### 1. What UID-Only RC522 / MIFARE Classic Cards Can and Cannot Protect

The MFRC522 (`13.56 MHz` ISO/IEC 14443A) reads each tag's hardware **UID** (4, 7, or 10 bytes) in plaintext during anti-collision:
- **No challenge-response authentication:** Any tag or phone emulating that same 4/7-byte number produces the exact same response.
- **Trivially clonable:** Writable "magic" Gen1a/Gen2 UID-changeable cards, Flipper Zero, Proxmark3, or Android HCE tools can clone a UID read from close range in seconds.
- **MIFARE Classic Crypto-1 is broken:** Even sector-authenticated MIFARE Classic cards can have their keys recovered offline with commodity hardware.

**Appropriate uses for UID-only RC522 readers:** School canteens, meal tracking, library/tool checkout, gym or makerspace occupancy counters, club check-ins, and internal attendance terminals.
**Do NOT rely solely on UID-only cards for:** High-value asset rooms, exterior building security without secondary controls, server closets, or regulated facilities.

### 2. What Eggman Access Hardens Around the Card

| Layer | Control Implemented |
| :--- | :--- |
| **Network Transport** | TLS (`https://`) between edge readers and server with custom CA PEM verification in firmware (`WiFiClientSecure`) |
| **Reader Identity** | Individual `egm_dev_*` bearer tokens stored HMAC-hashed in SQLite; one-click revocation/rotation per reader |
| **Web & API Auth** | Argon2id password hashing, HttpOnly `SameSite=Lax` JWT cookies, RBAC (`admin`, `operator`, `kiosk`), login & scan rate limits |
| **Card Privacy** | Public/kiosk endpoints never return UIDs or member names; stored UIDs are HMAC-SHA256 hashed with a server secret; **Anonymous Capacity Mode** avoids storing personal identities at all |
| **Offline Cache Privacy** | Synced `/allowlist.dat` on ESP flash stores only HMAC-SHA256 digests keyed by `offline_cache_secret`, not plaintext member lists |

### 3. Upgrading to Cryptographic NFC (Recommended for Physical Access Control)

Because the firmware uses the [`ICardReader`](firmware/src/readers/card_reader.h) abstraction, you can swap RC522 for a **PN532 (`ISO14443-4` APDU capable)** reader with **NTAG 424 DNA (SUN/CMAC)**, **MIFARE DESFire EV2/EV3 (AES-128 mutual auth)**, or **FIDO2/PIV** smartcards without replacing the rest of the platform.

| Feature | RC522 + UID-Only Tags | Cryptographic NFC (DESFire EV3 / NTAG 424 DNA) |
| :--- | :--- | :--- |
| Hardware cost per reader | ~\$2–\$4 | ~\$6–\$15 (PN532 + DESFire/NTAG424 tags) |
| Resistance to casual UID cloning | None (plaintext UID) | High (AES-128 mutual auth / dynamic CMAC) |
| Replay protection | None | Cryptographic counter / random nonce |
| Best fit | Attendance, canteen, occupancy, makerspace check-in | Exterior doors, labs, server rooms |

---

## License

Eggman Access is licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)** — see [`LICENSE`](LICENSE) for the full text.
