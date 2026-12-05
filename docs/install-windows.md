# Installing Eggman Access on Windows 10 / 11

You can run Eggman Access on Windows either inside **Docker Desktop (recommended)** or compiled natively as a **Windows `.exe` single binary** in PowerShell.

---

## Option 1: Docker Desktop (Recommended)

### 1. Install Git & Docker Desktop

Open **PowerShell** and run:

```powershell
winget install --id Git.Git -e
winget install --id Docker.DockerDesktop -e
```

Launch **Docker Desktop** from the Start menu and ensure the **WSL 2 backend** is enabled (default on Windows 10/11).

### 2. Clone and Start

```powershell
git clone https://github.com/EggmanStudios5/EggmanACS.git eggman-access
cd eggman-access
.\scripts\install.ps1 -Mode Docker -Port 8000
```

*(If PowerShell blocks script execution, run: `powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1 -Mode Docker` — or run `docker compose up -d --build` directly.)*

Verify health:
```powershell
Invoke-RestMethod http://localhost:8000/api/v1/health
```

Open **`http://localhost:8000`** in your browser to create your initial admin account.

---

## Option 2: Native Windows Single Binary (From Source)

### 1. Install Prerequisites

```powershell
winget install --id Git.Git -e
winget install --id OpenJS.NodeJS.LTS -e
winget install --id Rustlang.Rustup -e
```

> [!IMPORTANT]
> Rust on Windows requires the **Visual Studio C++ Build Tools** (`Desktop development with C++` workload). If not already installed, install them via:
> ```powershell
> winget install --id Microsoft.VisualStudio.2022.BuildTools -e
> ```
> Then open a **new** PowerShell window so `node`, `npm`, and `cargo` are on your `PATH`.

### 2. Build & Run

```powershell
git clone https://github.com/EggmanStudios5/EggmanACS.git eggman-access
cd eggman-access
.\scripts\install.ps1 -Mode Run -Port 8080
```

Or build manually step-by-step:
```powershell
cd frontend
npm ci
npm run build

cd ..\backend
cargo test
cargo build --release
New-Item -ItemType Directory -Force -Path .\data | Out-Null
.\target\release\eggman-access-backend.exe
```

Open **`http://localhost:8080`** in your browser.

---

## Flashing ESP32 / ESP8266 Readers on Windows

1. Install **Python 3** and **PlatformIO CLI** (or install the **PlatformIO IDE** extension in VS Code):
   ```powershell
   winget install --id Python.Python.3.12 -e
   py -m pip install -U platformio
   ```
2. Install the USB-to-Serial driver if your board does not show up under **Device Manager -> Ports (COM & LPT)**:
   - **CP2102 / CP2104** (most ESP32 DevKits): Silicon Labs CP210x Universal Windows Driver
   - **CH340 / CH341** (most Wemos D1 Mini ESP8266 boards): WCH CH341SER driver
3. Flash and open serial monitor:
   ```powershell
   cd firmware
   pio run -e esp32dev -t upload
   pio device monitor -b 115200
   ```
   *(If multiple COM ports are connected, pass `--upload-port COM3`.)*

---

## Next Steps

- Enable HTTPS & WebSockets: [`docs/reverse-proxy-tls.md`](reverse-proxy-tls.md)
- Wire & flash RFID readers: [`docs/hardware-and-firmware.md`](hardware-and-firmware.md)
