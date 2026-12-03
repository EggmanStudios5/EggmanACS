#include "network/captive_portal.h"

#include <Arduino.h>
#include <DNSServer.h>
#include <stdio.h>

#if defined(ESP32)
#include <WebServer.h>
#include <WiFi.h>
using PortalWebServer = WebServer;
#else
#include <ESP8266WebServer.h>
#include <ESP8266WiFi.h>
using PortalWebServer = ESP8266WebServer;
#endif

#include "storage/config_store.h"

namespace {
DNSServer g_dnsServer;
PortalWebServer g_webServer(80);

String htmlEscape(const char *s) {
    if (s == nullptr) return "";
    String out;
    for (size_t i = 0; s[i] != '\0'; ++i) {
        char c = s[i];
        if (c == '&') out += "&amp;";
        else if (c == '<') out += "&lt;";
        else if (c == '>') out += "&gt;";
        else if (c == '"') out += "&quot;";
        else out += c;
    }
    return out;
}
}  // namespace

void CaptivePortal::begin(const DeviceConfig &currentCfg, const String &currentCaPem) {
    cfg_ = currentCfg;
    caPem_ = currentCaPem;
    savedRebootPending_ = false;

    uint8_t mac[6];
    WiFi.macAddress(mac);
    char apName[40];
    snprintf(apName, sizeof(apName), "%s%02X%02X", EGGMAN_AP_PREFIX, mac[4], mac[5]);

    WiFi.mode(WIFI_AP);
    WiFi.softAP(apName);
    IPAddress apIp = WiFi.softAPIP();

    g_dnsServer.start(53, "*", apIp);

    g_webServer.on("/", HTTP_GET, [this]() { handleRoot(); });
    g_webServer.on("/save", HTTP_POST, [this]() { handleSave(); });
    g_webServer.onNotFound([this]() { handleNotFound(); });
    g_webServer.begin();
}

void CaptivePortal::loop() {
    g_dnsServer.processNextRequest();
    g_webServer.handleClient();

    if (savedRebootPending_ && static_cast<int32_t>(millis() - rebootAtMs_) >= 0) {
        ESP.restart();
    }
}

void CaptivePortal::handleRoot() {
    g_webServer.send(200, "text/html; charset=utf-8", buildHtmlPage());
}

void CaptivePortal::handleNotFound() {
    g_webServer.sendHeader("Location", "http://192.168.4.1/", true);
    g_webServer.send(302, "text/plain", "");
}

void CaptivePortal::handleSave() {
    if (g_webServer.hasArg("wifi_ssid")) {
        safeCopyStr(cfg_.wifi_ssid, sizeof(cfg_.wifi_ssid), g_webServer.arg("wifi_ssid").c_str());
    }
    if (g_webServer.hasArg("wifi_pass") && g_webServer.arg("wifi_pass").length() > 0) {
        safeCopyStr(cfg_.wifi_pass, sizeof(cfg_.wifi_pass), g_webServer.arg("wifi_pass").c_str());
    }
    if (g_webServer.hasArg("server_url")) {
        String url = g_webServer.arg("server_url");
        url.trim();
        while (url.endsWith("/")) {
            url.remove(url.length() - 1);
        }
        safeCopyStr(cfg_.server_url, sizeof(cfg_.server_url), url.c_str());
    }
    if (g_webServer.hasArg("device_token") && g_webServer.arg("device_token").length() > 0) {
        String tok = g_webServer.arg("device_token");
        tok.trim();
        safeCopyStr(cfg_.device_token, sizeof(cfg_.device_token), tok.c_str());
    }
    if (g_webServer.hasArg("reader_role")) {
        String role = g_webServer.arg("reader_role");
        if (role == "in" || role == "out" || role == "toggle" || role == "door") {
            safeCopyStr(cfg_.reader_role, sizeof(cfg_.reader_role), role.c_str());
        }
    }

    cfg_.tls_insecure = g_webServer.hasArg("tls_insecure");
    cfg_.relay_active_low = g_webServer.hasArg("relay_active_low");

    if (g_webServer.hasArg("pin_rc522_ss"))
        cfg_.pin_rc522_ss = static_cast<int8_t>(g_webServer.arg("pin_rc522_ss").toInt());
    if (g_webServer.hasArg("pin_rc522_rst"))
        cfg_.pin_rc522_rst = static_cast<int8_t>(g_webServer.arg("pin_rc522_rst").toInt());
    if (g_webServer.hasArg("pin_relay"))
        cfg_.pin_relay = static_cast<int8_t>(g_webServer.arg("pin_relay").toInt());
    if (g_webServer.hasArg("pin_led_green"))
        cfg_.pin_led_green = static_cast<int8_t>(g_webServer.arg("pin_led_green").toInt());
    if (g_webServer.hasArg("pin_led_red"))
        cfg_.pin_led_red = static_cast<int8_t>(g_webServer.arg("pin_led_red").toInt());
    if (g_webServer.hasArg("pin_buzzer"))
        cfg_.pin_buzzer = static_cast<int8_t>(g_webServer.arg("pin_buzzer").toInt());
    if (g_webServer.hasArg("debounce_secs")) {
        long deb = g_webServer.arg("debounce_secs").toInt();
        if (deb >= 0 && deb <= 300) {
            cfg_.debounce_secs = static_cast<uint16_t>(deb);
        }
    }
    if (g_webServer.hasArg("ca_pem")) {
        caPem_ = g_webServer.arg("ca_pem");
        ConfigStore::saveCaCert(caPem_);
    }

    bool ok = ConfigStore::saveConfig(cfg_);
    if (!ok) {
        g_webServer.send(500, "text/plain", "Failed to save configuration to LittleFS.");
        return;
    }

    g_webServer.send(
        200,
        "text/html; charset=utf-8",
        "<!doctype html><html><body style='font-family:sans-serif;padding:24px'>"
        "<h2>Configuration Saved</h2>"
        "<p>Device will reboot and connect in 2 seconds...</p>"
        "</body></html>"
    );
    savedRebootPending_ = true;
    rebootAtMs_ = millis() + 1800;
}

String CaptivePortal::buildHtmlPage() const {
    String h;
    h.reserve(3500);
    h += "<!doctype html><html><head><meta name='viewport' content='width=device-width,initial-scale=1'>";
    h += "<title>Eggman Access Reader Setup</title>";
    h += "<style>body{font-family:system-ui,sans-serif;max-width:540px;margin:20px auto;padding:0 16px;background:#0f172a;color:#e2e8f0}";
    h += "h1{font-size:1.3rem}label{display:block;margin-top:12px;font-size:.85rem;color:#94a3b8}";
    h += "input,select,textarea{width:100%;box-sizing:border-box;padding:9px;margin-top:4px;border-radius:8px;border:1px solid #334155;background:#1e293b;color:#f8fafc}";
    h += ".row{display:grid;grid-template-columns:1fr 1fr;gap:10px}.chk{display:flex;align-items:center;gap:8px;margin-top:12px}";
    h += ".chk input{width:auto}button{margin-top:18px;width:100%;padding:12px;border:0;border-radius:10px;background:#2563eb;color:#fff;font-weight:700;cursor:pointer}</style></head><body>";
    h += "<h1>Eggman Access — Reader Setup</h1>";
    h += "<form method='POST' action='/save'>";

    h += "<label>Wi-Fi SSID</label><input name='wifi_ssid' required value='" + htmlEscape(cfg_.wifi_ssid) + "'>";
    h += "<label>Wi-Fi Password (leave blank to keep existing)</label><input type='password' name='wifi_pass'>";
    h += "<label>Server URL (e.g. https://access.example.org)</label><input name='server_url' required value='" + htmlEscape(cfg_.server_url) + "'>";
    h += "<label>Device Token (leave blank to keep existing)</label><input type='password' name='device_token'>";

    h += "<label>Reader Role</label><select name='reader_role'>";
    const char *roles[] = {"toggle", "in", "out", "door"};
    for (int i = 0; i < 4; ++i) {
        h += "<option value='";
        h += roles[i];
        h += "'";
        if (strcmp(cfg_.reader_role, roles[i]) == 0) h += " selected";
        h += ">";
        h += roles[i];
        h += "</option>";
    }
    h += "</select>";

    h += "<label>Custom CA Certificate PEM (optional, for LAN/self-signed TLS)</label>";
    h += "<textarea name='ca_pem' rows='4' placeholder='-----BEGIN CERTIFICATE-----...'>" + htmlEscape(caPem_.c_str()) + "</textarea>";

    h += "<label class='chk'><input type='checkbox' name='tls_insecure'";
    if (cfg_.tls_insecure) h += " checked";
    h += "> Allow insecure TLS (dev only)</label>";

    h += "<label class='chk'><input type='checkbox' name='relay_active_low'";
    if (cfg_.relay_active_low) h += " checked";
    h += "> Relay is Active-Low</label>";

    h += "<div class='row'>";
    h += "<div><label>RC522 SS Pin</label><input type='number' name='pin_rc522_ss' value='" + String(cfg_.pin_rc522_ss) + "'></div>";
    h += "<div><label>RC522 RST Pin</label><input type='number' name='pin_rc522_rst' value='" + String(cfg_.pin_rc522_rst) + "'></div>";
    h += "<div><label>Relay Pin</label><input type='number' name='pin_relay' value='" + String(cfg_.pin_relay) + "'></div>";
    h += "<div><label>Buzzer Pin</label><input type='number' name='pin_buzzer' value='" + String(cfg_.pin_buzzer) + "'></div>";
    h += "<div><label>Green LED Pin</label><input type='number' name='pin_led_green' value='" + String(cfg_.pin_led_green) + "'></div>";
    h += "<div><label>Red LED Pin</label><input type='number' name='pin_led_red' value='" + String(cfg_.pin_led_red) + "'></div>";
    h += "</div>";

    h += "<label>Debounce Cooldown (seconds)</label><input type='number' min='0' max='300' name='debounce_secs' value='" + String(cfg_.debounce_secs) + "'>";
    h += "<button type='submit'>Save &amp; Reboot</button></form></body></html>";
    return h;
}
