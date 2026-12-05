# Hardware Wiring & ESP32 / ESP8266 Firmware Guide

This guide covers wiring MFRC522 readers to **ESP32 (`esp32dev`)** and **ESP8266 (`d1_mini`)**, flashing the PlatformIO firmware, provisioning via the captive portal, and extending to PN532/Wiegand hardware.

---

## 1. Wiring Tables

> [!CAUTION]
> **The MFRC522 RFID reader is strictly a 3.3 V device.** Never connect its `3.3V` pin to a `5V` / `VIN` pin on an ESP32 or ESP8266 board — doing so will permanently destroy the RC522 chip.

Default GPIO assignments below match [`firmware/include/config.h`](../firmware/include/config.h). Every non-SPI pin (and `SS`/`RST`) can also be reassigned from the reader's captive portal without recompiling.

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

### Door Strike & Relay Safety Notes

- Use an **opto-isolated relay module** driven by a separate 12 V / 24 V lock power supply — never power an electric strike or maglock directly from the microcontroller's 3.3 V regulator.
- Check **Relay is Active-Low** in the captive portal if your relay board triggers on `LOW` (common on SRD-05VDC relay modules).
- Install a **flyback diode** (`1N4007` or `1N5819`, cathode to `+12V`) across DC strike/maglock coil terminals to prevent inductive spikes from resetting the ESP.
- Always plan physical **Request-to-Exit (REX)** hardware and fire/egress fail-safe behavior independently of network software.

---

## 2. Build & Flash Firmware (All OSs)

Install PlatformIO CLI (see [`install-linux.md`](install-linux.md), [`install-macos.md`](install-macos.md), or [`install-windows.md`](install-windows.md)), then run inside `firmware/`:

```bash
# Build both targets
pio run -e esp32dev
pio run -e d1_mini

# Flash ESP32 & open serial monitor (115200 baud)
pio run -e esp32dev -t upload && pio device monitor -b 115200

# Flash ESP8266 Wemos D1 Mini
pio run -e d1_mini -t upload && pio device monitor -b 115200
```

Run host-side C++17 unit tests for the HMAC-SHA256 allowlist crypto module (Linux/macOS):
```bash
cd firmware
g++ -std=c++17 -Wall -Wextra -Werror -Isrc -Iinclude \
  src/crypto/hmac_sha256.cpp test/test_firmware_core.cpp -o /tmp/test_firmware_core \
  && /tmp/test_firmware_core && rm -f /tmp/test_firmware_core
```

---

## 3. Captive Portal Provisioning (Zero Hardcoded Secrets)

1. In the Eggman Access web UI, go to **Zones & Devices -> Provision Reader**, assign the reader to a zone, and copy the one-time `device_token`.
2. Power on the freshly flashed ESP32/ESP8266 (or hold the **Config Button** `LOW` for 2 seconds during boot to reconfigure an existing reader).
3. Connect a phone or laptop to the Wi-Fi access point **`EggmanAccess-Setup-XXXX`** and browse to `http://192.168.4.1`.
4. Enter:
   - Wi-Fi SSID and Password
   - Server URL (e.g., `https://access.example.org` or `http://<server-lan-ip>:8000` for local testing)
   - Device Token (`egm_dev_...`)
   - Reader Role (`toggle`, `in`, `out`, or `door`)
   - Custom CA Certificate PEM (for LAN/self-signed HTTPS proxies)
   - GPIO pin assignments & debounce cooldown
5. Click **Save & Reboot**. Configuration persists to LittleFS (`/config.json` and `/ca.pem`).

---

## 4. Hardware LED & Buzzer Patterns

| State / Event | Visual (LEDs) | Audio (Buzzer) | Relay Action |
| :--- | :--- | :--- | :--- |
| **Grant (Online)** | Solid Green (`800 ms`) | Single crisp beep (`180 ms`) | Pulses for server-configured `relay_ms` |
| **Offline Grant** | Double Green blink | Double short beep | Pulses `3000 ms` when role is `door` |
| **Deny** | Triple rapid Red blink | Two harsh beeps | Remains locked |
| **Enrollment Waiting** | Fast alternating Green/Red pulse | Silent | Off |
| **Enrollment Captured** | Alternating celebration flash | Two ascending chirps | Off |
| **Captive Portal Active** | Slow alternating Green/Red pulse | Silent | Off |

---

## 5. Offline Failover & Extending Reader Drivers

- **Offline Allowlist Cache:** Every 5 minutes (and on connect/server command), the reader syncs HMAC-SHA256 digests from `/api/v1/device/allowlist` into `/allowlist.dat` on LittleFS and verifies offline taps in constant time.
- **Ring-Buffer Queue:** Scans taken while Wi-Fi or the server is unreachable are stored in a bounded 256-slot LittleFS ring buffer (`/events.ring`) and automatically flushed in batches to `/api/v1/device/scans/batch` when connectivity returns.
- **Adding PN532 / Wiegand:** Implement [`ICardReader`](../firmware/src/readers/card_reader.h) (`init()`, `pollUid(String &uidOut)`, `driverName()`) alongside [`Rc522Reader`](../firmware/src/readers/rc522_reader.h) and swap instantiation in [`firmware/src/main.cpp`](../firmware/src/main.cpp).
