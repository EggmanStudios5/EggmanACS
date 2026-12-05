# Reverse-Proxy TLS Setup (HTTPS & WebSockets)

Run Eggman Access behind a TLS-terminating reverse proxy so browser session cookies (`HttpOnly; Secure`), logins, and ESP32/ESP8266 reader bearer tokens are always encrypted in transit.

---

## 1. Prepare Eggman Access for Reverse Proxying

Copy [`.env.example`](../.env.example) to `.env` (or edit [`docker-compose.yml`](../docker-compose.yml)) so cookies are marked `Secure`, proxy headers are trusted for rate limiting & audit logs, and Docker listens only on `127.0.0.1`:

```env
EGGMAN_BIND_HOST=127.0.0.1
EGGMAN_PORT=8000
COOKIE_SECURE=true
TRUST_PROXY=true
```

Restart the container:
```bash
docker compose up -d
```

---

## 2. Option A: Caddy (Recommended — Automatic HTTPS & WebSockets)

Copy [`deploy/Caddyfile.example`](../deploy/Caddyfile.example) to `/etc/caddy/Caddyfile`:

```caddyfile
access.example.org {
    reverse_proxy 127.0.0.1:8000
}
```

### Isolated LAN Deployment (No Public DNS)

Use Caddy's built-in internal CA:

```caddyfile
access.lan {
    tls internal
    reverse_proxy 127.0.0.1:8000
}
```

Export Caddy's local root CA certificate (typically `/var/lib/caddy/.local/share/caddy/pki/authorities/local/root.crt`) and paste its PEM text into the **Custom CA Certificate PEM** box in each ESP reader's captive portal so readers verify TLS strictly without turning on insecure mode.

---

## 3. Option B: Nginx (HTTPS + WebSocket Upgrade)

Copy [`deploy/nginx.conf.example`](../deploy/nginx.conf.example) into `/etc/nginx/sites-available/eggman-access`:

```nginx
server {
    listen 443 ssl http2;
    server_name access.example.org;

    ssl_certificate     /etc/letsencrypt/live/access.example.org/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/access.example.org/privkey.pem;
    ssl_protocols       TLSv1.2 TLSv1.3;

    client_max_body_size 4m;

    location / {
        proxy_pass http://127.0.0.1:8000;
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

Reload Nginx:
```bash
sudo nginx -t && sudo systemctl reload nginx
```
