# Eggman Access

**Eggman Access** is an open-source, self-hosted, modular RFID/NFC access control, attendance, and live occupancy platform built to run as a single Rust binary backed by SQLite with an embedded React UI and offline-first ESP32 / ESP8266 edge readers.

Deploy it for a school canteen, makerspace, office, gym, or club — and white-label every label, custom member field, zone mode, and capacity rule from the web UI without editing source code.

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

## Repository Layout

```text
eggman-access/
├── backend/                 # Rust (Axum, sqlx + SQLite, Argon2id, JWT, WebSockets, rust-embed)
├── frontend/                # Vite + React + TypeScript + Tailwind CSS (responsive, dark/light)
├── firmware/                # PlatformIO C++ firmware for ESP32 and ESP8266 + RC522
├── Dockerfile               # Multi-stage build (frontend + Rust binary into minimal Debian image)
├── docker-compose.yml       # Single-command self-hosted deployment with persistent /data volume
└── README.md                # Deployment, TLS proxy, hardware wiring, and security guide
```

---

## Quick Start (One-Command Docker Deployment)

### 1. Start the server

```bash
git clone <your-repo-url> eggman-access
cd eggman-access
docker compose up -d --build
```

Verify health:

```bash
curl -fsS http://localhost:8080/api/v1/health
```

Open `http://localhost:8080` in your browser. On first launch, the setup screen creates your initial `admin` account (or set `BOOTSTRAP_ADMIN_USER` / `BOOTSTRAP_ADMIN_PASS` in `docker-compose.yml` for headless initialization).

> [!IMPORTANT]
> Persistent data (`eggman-access.db` and auto-generated `.eggman_secrets.json`) is stored in the `eggman_data` Docker volume mounted at `/data`. You can also download a consistent SQLite backup directly from **Settings -> Backup** (`GET /api/v1/system/backup`).

### 2. Environment Variables

All settings have safe defaults in [`backend/src/config.rs`](backend/src/config.rs) and can be set in [`docker-compose.yml`](docker-compose.yml):

| Variable | Default | Description |
| :--- | :--- | :--- |
| `BIND_ADDR` | `0.0.0.0:8080` | HTTP listen address and port |
| `DATABASE_URL` | `sqlite:./data/eggman-access.db` (`sqlite:/data/eggman-access.db` in Docker) | SQLite database URI |
| `COOKIE_SECURE` | `false` | Set `"true"` when serving behind an HTTPS reverse proxy |
| `TRUST_PROXY` | `false` | Set `"true"` when behind Caddy/Nginx so `X-Forwarded-For` / `X-Real-IP` identify client IPs for rate limiting & audit logs |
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

### 3. Building from Source (Without Docker)

```bash
# 1. Build static frontend into frontend/dist (embedded by rust-embed at compile time)
cd frontend
npm ci
npm run build

# 2. Test and build Rust backend binary
cd ../backend
cargo test
cargo build --release

# 3. Run the single binary
mkdir -p data
./target/release/eggman-access-backend
```

---

## Reverse-Proxy TLS Setup (HTTPS + WebSockets)

Run Eggman Access behind a TLS-terminating reverse proxy so browser cookies (`HttpOnly; Secure`), admin logins, and ESP32/ESP8266 reader bearer tokens are encrypted in transit.

When terminating TLS on the same host, bind Docker to localhost only in [`docker-compose.yml`](docker-compose.yml):

```yaml
    ports:
      - "127.0.0.1:8080:8080"
    environment:
      COOKIE_SECURE: "true"
      TRUST_PROXY: "true"
```

### Option A: Caddy (Recommended — Automatic HTTPS & WebSockets)

Create `/etc/caddy/Caddyfile` for a public DNS domain with automatic Let's Encrypt certificates:

```caddyfile
access.example.org {
    reverse_proxy 127.0.0.1:8080
}
```

For an **isolated LAN deployment** without public DNS, use Caddy's internal PKI:

```caddyfile
access.lan {
    tls internal
    reverse_proxy 127.0.0.1:8080
}
```

Export Caddy's local root CA certificate and paste its PEM contents into the ESP reader's **Custom CA Certificate PEM** field during captive-portal setup so devices verify TLS strictly:

```bash
caddy trust  # Or copy /var/lib/caddy/.local/share/caddy/pki/authorities/local/root.crt
```

### Option B: Nginx (HTTPS + WebSocket Upgrade)

```nginx
server {
    listen 443 ssl http2;
    server_name access.example.org;

    ssl_certificate     /etc/letsencrypt/live/access.example.org/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/access.example.org/privkey.pem;
    ssl_protocols       TLSv1.2 TLSv1.3;

    client_max_body_size 4m;

    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_http_version 1.1;

        # WebSocket support (/api/v1/ws and /api/v1/kiosk/ws/{zone_id})
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_read_timeout 86400s;

        # Client IP & scheme forwarding (requires TRUST_PROXY=true)
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }
}
```

---

## Hardware Wiring Guide (ESP32 & ESP8266 + RC522)

> [!CAUTION]
> **The MFRC522 RFID reader is strictly a 3.3 V device.** Never connect its `3.3V` pin to a `5V` / `VIN` pin on an ESP32 or ESP8266 board — doing so will permanently damage the RC522 chip.

Default GPIO assignments below match [`firmware/include/config.h`](firmware/include/config.h). Every non-SPI pin (and `SS`/`RST`) can also be reassigned from the reader's captive portal without recompiling.

### ESP32 DevKit (`esp32dev` — VSPI)

| Component Pin | ESP32 GPIO | Notes |
| :--- | :--- | :--- |
| **RC522 `3.3V`** | `3V3` | 3.3 V power only |
| **RC522 `GND`** | `GND` | Common ground |
| **RC522 `SDA` (SS)** | `GPIO 5` | Default `DEFAULT_PIN_RC522_SS` |
| **RC522 `SCK`** | `GPIO 18` | Hardware VSPI SCK |
| **RC522 `MOSI`** | `GPIO 23` | Hardware VSPI MOSI |
| **RC522 `MISO`** | `GPIO 19` | Hardware VSPI MISO |
| **RC522 `RST`** | `GPIO 22` | Default `DEFAULT_PIN_RC522_RST` |
| **RC522 `IRQ`** | *Not connected* | Firmware polls non-blockingly |
| **Door Relay `IN`** | `GPIO 26` | Optional (`door` role); polarity configurable |
| **Green LED (+)** | `GPIO 27` | Wire in series with 220–330 ohm resistor to GND |
| **Red LED (+)** | `GPIO 14` | Wire in series with 220–330 ohm resistor to GND |
| **Active Buzzer (+)** | `GPIO 25` | 3.3 V active/piezo buzzer to GND |
| **Config Button** | `GPIO 0` | Built-in `BOOT` button (active LOW to GND) |

### ESP8266 Wemos D1 Mini (`d1_mini` — HSPI)

| Component Pin | ESP8266 GPIO (Silkscreen) | Notes |
| :--- | :--- | :--- |
| **RC522 `3.3V`** | `3V3` | 3.3 V power only |
| **RC522 `GND`** | `G` (`GND`) | Common ground |
| **RC522 `SDA` (SS)** | `GPIO 15` (`D8`) | Default `DEFAULT_PIN_RC522_SS` |
| **RC522 `SCK`** | `GPIO 14` (`D5`) | Hardware HSPI SCK |
| **RC522 `MOSI`** | `GPIO 13` (`D7`) | Hardware HSPI MOSI |
| **RC522 `MISO`** | `GPIO 12` (`D6`) | Hardware HSPI MISO |
| **RC522 `RST`** | `GPIO 0` (`D3`) | Default `DEFAULT_PIN_RC522_RST` |
| **RC522 `IRQ`** | *Not connected* | Firmware polls non-blockingly |
| **Door Relay `IN`** | `GPIO 5` (`D1`) | Default `DEFAULT_PIN_RELAY` |
| **Green LED (+)** | `GPIO 4` (`D2`) | Wire in series with 220–330 ohm resistor to GND |
| **Red LED (+)** | `GPIO 16` (`D0`) | Wire in series with 220–330 ohm resistor to GND |
| **Active Buzzer (+)** | `GPIO 2` (`D4`) | Note: onboard blue LED shares `D4` |
| **Config Button** | `GPIO 0` (`D3`) | Shares default `RST` pin; hold `D3` LOW for 2 s on boot to enter setup portal (or remap in portal) |

### Door Strike & Relay Wiring Notes

- Use an **opto-isolated relay module** driven by a separate 12 V / 24 V lock power supply — never power an electric strike or maglock directly from the microcontroller's 3.3 V regulator.
- Check **Relay is Active-Low** in the captive portal if your relay board triggers on `LOW` (most opto-isolated SRD-05VDC boards).
- Install a **flyback diode** (e.g., `1N4007` or `1N5819`, cathode to `+12V`) across DC strike/maglock coil terminals to prevent inductive voltage spikes from resetting the ESP.
- Always plan physical **Request-to-Exit (REX)** hardware and fire/egress fail-safe behavior independently of network software.

---

## Firmware Flashing, Provisioning & Diagnostics

### 1. Build & Flash (PlatformIO)

```bash
cd firmware

# Build both targets
pio run -e esp32dev
pio run -e d1_mini

# Flash & open serial monitor (115200 baud)
pio run -e esp32dev -t upload && pio device monitor -b 115200
```

Run host-side C++17 unit tests for the HMAC-SHA256 allowlist crypto module:

```bash
cd firmware
g++ -std=c++17 -Wall -Wextra -Werror -Isrc -Iinclude \
  src/crypto/hmac_sha256.cpp test/test_firmware_core.cpp -o /tmp/test_firmware_core \
  && /tmp/test_firmware_core && rm -f /tmp/test_firmware_core
```

### 2. Provision via Captive Portal (Zero Hardcoded Secrets)

1. In the Eggman Access web UI, open **Zones & Devices -> Provision Reader**, assign it to a zone, and copy the one-time `device_token`.
2. Power on the freshly flashed ESP32/ESP8266 (or hold the **Config Button** `LOW` for 2 seconds during boot on an already-configured device).
3. Connect a phone or laptop to the Wi-Fi network **`EggmanAccess-Setup-XXXX`** and browse to `http://192.168.4.1`.
4. Enter your Wi-Fi SSID/password, Server URL (`https://access.example.org`), Device Token, Reader Role (`toggle`, `in`, `out`, `door`), optional Custom CA Certificate PEM, GPIO pin numbers, and debounce cooldown, then click **Save & Reboot**.

### 3. Hardware LED & Buzzer Patterns

| State / Event | Visual (LEDs) | Audio (Buzzer) | Relay Action |
| :--- | :--- | :--- | :--- |
| **Grant (Online)** | Solid Green (`800 ms`) | Single crisp beep (`180 ms`) | Pulses for server-configured `relay_ms` |
| **Offline Grant** | Double Green blink | Double short beep | Pulses `3000 ms` when role is `door` |
| **Deny** | Triple rapid Red blink | Two harsh beeps | Remains locked |
| **Enrollment Waiting** | Fast alternating Green/Red pulse | Silent | Off |
| **Enrollment Captured** | Alternating celebration flash | Two ascending chirps | Off |
| **Captive Portal Active** | Slow alternating Green/Red pulse | Silent | Off |

### 4. Extending to PN532 / Wiegand Readers

All reader access flows through [`ICardReader`](firmware/src/readers/card_reader.h) (`init()`, `pollUid(String &uidOut)`, `driverName()`). Implement a new class alongside [`Rc522Reader`](firmware/src/readers/rc522_reader.h) and swap instantiation in [`firmware/src/main.cpp`](firmware/src/main.cpp) without changing offline caching, ring-buffer queuing, debounce logic, or API sync.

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

The MFRC522 (`13.56 MHz` ISO/IEC 14443A) reads each tag's hardware **UID** (4, 7, or 10 bytes) in plaintext during anti-collision.
- **No challenge-response authentication:** Any tag or phone emulating that same 4/7-byte number produces the exact same response.
- **Trivially clonable:** Writable "magic" Gen1a/Gen2 UID-changeable cards, Flipper Zero, Proxmark3, or Android HCE tools can clone a UID read from close range in seconds.
- **MIFARE Classic Crypto-1 is broken:** Even sector-authenticated MIFARE Classic cards can have their keys recovered offline with commodity hardware.

**Appropriate uses for UID-only RC522 readers:**
- School canteens, meal tracking, library/tool checkout, gym or makerspace occupancy counters, club check-ins, and internal attendance terminals where convenience and low tag cost outweigh physical clone threats.

**Do NOT rely solely on UID-only cards for:**
- High-value asset rooms, exterior building security without secondary controls (PIN/cameras/staff oversight), server/network closets, or regulated facilities.

### 2. What Eggman Access Hardens Around the Card

| Layer | Control Implemented |
| :--- | :--- |
| **Network Transport** | TLS (`https://`) between edge readers and server with custom CA PEM verification in firmware (`WiFiClientSecure`) |
| **Reader Identity** | Individual `egm_dev_*` bearer tokens stored HMAC-hashed in SQLite; one-click revocation/rotation per reader |
| **Web & API Auth** | Argon2id password hashing, HttpOnly `SameSite=Lax` JWT cookies, RBAC (`admin`, `operator`, `kiosk`), login & scan rate limits |
| **Card Privacy** | Public/kiosk endpoints never return UIDs or member names; stored UIDs are HMAC-SHA256 hashed with a server secret; **Anonymous Capacity Mode** avoids storing personal identities at all |
| **Offline Cache Privacy** | Synced `/allowlist.dat` on ESP flash stores only HMAC-SHA256 digests keyed by `offline_cache_secret`, not plaintext member lists |

### 3. Upgrading to Cryptographic NFC (Recommended for Physical Access Control)

Because the firmware uses the [`ICardReader`](firmware/src/readers/card_reader.h) abstraction, you can upgrade high-security doors without replacing Eggman Access's zone, schedule, attendance, or dashboard architecture:

1. **Swap RC522 for a PN532 (`ISO14443-4` APDU capable)** reader implementing `ICardReader`.
2. **Use cryptographic credentials instead of raw UIDs:**
   - **NTAG 424 DNA (SUN / SDM):** Generates a unique dynamic URL/CMAC counter on every tap validated server-side against replay/cloning.
   - **MIFARE DESFire EV2 / EV3:** Performs mutual **AES-128 challenge-response** before releasing a diversified credential token.
   - **FIDO2 / PIV smartcards:** Sign a server-issued nonce per tap over ISO-DEP APDUs.

| Feature | RC522 + UID-Only Tags | Cryptographic NFC (DESFire EV3 / NTAG 424 DNA) |
| :--- | :--- | :--- |
| Hardware cost per reader | ~\$2–\$4 | ~\$6–\$15 (PN532 + DESFire/NTAG424 tags) |
| Resistance to casual UID cloning | None (plaintext UID) | High (AES-128 mutual auth / dynamic CMAC) |
| Replay protection | None | Cryptographic counter / random nonce |
| Best fit | Attendance, canteen, occupancy, makerspace check-in | Exterior doors, labs, server rooms |

---

## License

Eggman Access is licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)** — see [`LICENSE`](LICENSE) for the full text.
