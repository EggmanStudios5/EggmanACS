#include "network/api_client.h"

#include <ArduinoJson.h>
#include <WiFiClient.h>
#include <WiFiClientSecure.h>
#include <stdio.h>
#include <time.h>

#if defined(ESP32)
#include <HTTPClient.h>
#else
#include <ESP8266HTTPClient.h>
#endif

namespace {

void configureSecureClient(WiFiClientSecure &sec, const DeviceConfig &cfg, const String &caPem) {
#if defined(ESP8266)
    sec.setBufferSizes(1024, 512);
    if (cfg.tls_insecure) {
        sec.setInsecure();
    } else if (caPem.length() > 0) {
        static BearSSL::X509List certList;
        certList = BearSSL::X509List(caPem.c_str());
        sec.setTrustAnchors(&certList);
    } else {
        sec.setInsecure();  // Fallback if no CA bundle loaded on ESP8266
    }
#else
    if (cfg.tls_insecure) {
        sec.setInsecure();
    } else if (caPem.length() > 0) {
        sec.setCACert(caPem.c_str());
    }
#endif
}

bool beginHttp(
    HTTPClient &http,
    WiFiClient &plainClient,
    WiFiClientSecure &secureClient,
    const DeviceConfig &cfg,
    const String &caPem,
    const char *path
) {
    String url = String(cfg.server_url) + String(path);
    http.setTimeout(EGGMAN_HTTP_TIMEOUT_MS);

    bool ok = false;
    if (url.startsWith("https://")) {
        configureSecureClient(secureClient, cfg, caPem);
        ok = http.begin(secureClient, url);
    } else {
        ok = http.begin(plainClient, url);
    }

    if (ok) {
        String auth = String("Bearer ") + String(cfg.device_token);
        http.addHeader("Authorization", auth);
        http.addHeader("Content-Type", "application/json");
        http.addHeader("X-Firmware-Version", EGGMAN_FW_VERSION);
    }
    return ok;
}

}  // namespace

void ApiClient::configure(const DeviceConfig &cfg, const String &caPem) {
    cfg_ = cfg;
    caPem_ = caPem;
}

void ApiClient::formatRfc3339Utc(uint64_t epochSecs, char *out, size_t outSize) {
    time_t t = static_cast<time_t>(epochSecs);
    struct tm tmUtc;
    gmtime_r(&t, &tmUtc);
    snprintf(
        out,
        outSize,
        "%04d-%02d-%02dT%02d:%02d:%02dZ",
        tmUtc.tm_year + 1900,
        tmUtc.tm_mon + 1,
        tmUtc.tm_mday,
        tmUtc.tm_hour,
        tmUtc.tm_min,
        tmUtc.tm_sec
    );
}

bool ApiClient::sendScan(const String &uid, uint64_t epochSecs, ScanApiResult &out) {
    out = ScanApiResult{false, false, false, false, 0};

    WiFiClient plain;
    WiFiClientSecure secure;
    HTTPClient http;
    if (!beginHttp(http, plain, secure, cfg_, caPem_, "/api/v1/device/scan")) {
        return false;
    }

    JsonDocument reqDoc;
    reqDoc["uid"] = uid;
    if (epochSecs > 1700000000ULL) {
        char ts[32];
        formatRfc3339Utc(epochSecs, ts, sizeof(ts));
        reqDoc["scanned_at"] = ts;
    }

    String body;
    serializeJson(reqDoc, body);
    int code = http.POST(body);
    if (code < 200 || code >= 300) {
        http.end();
        return false;
    }

    String respStr = http.getString();
    http.end();

    JsonDocument respDoc;
    if (deserializeJson(respDoc, respStr)) {
        return false;
    }

    out.networkOk = true;
    const char *decision = respDoc["decision"] | "deny";
    out.enrollCaptured = respDoc["enroll_captured"] | false;
    out.debounced = strcmp(decision, "debounced") == 0;
    out.granted = strcmp(decision, "grant") == 0;
    out.relayMs = respDoc["relay_ms"] | 0U;
    return true;
}

bool ApiClient::sendBatch(const QueuedScanRecord *records, size_t count) {
    if (records == nullptr || count == 0) {
        return true;
    }

    WiFiClient plain;
    WiFiClientSecure secure;
    HTTPClient http;
    if (!beginHttp(http, plain, secure, cfg_, caPem_, "/api/v1/device/scans/batch")) {
        return false;
    }

    JsonDocument reqDoc;
    JsonArray arr = reqDoc["scans"].to<JsonArray>();
    for (size_t i = 0; i < count; ++i) {
        JsonObject item = arr.add<JsonObject>();
        item["uid"] = records[i].uid;
        uint64_t tsVal = records[i].epoch_secs > 1700000000ULL ? records[i].epoch_secs : 1700000000ULL;
        char ts[32];
        formatRfc3339Utc(tsVal, ts, sizeof(ts));
        item["scanned_at"] = ts;
        item["offline_granted"] = records[i].offline_granted != 0;
    }

    String body;
    serializeJson(reqDoc, body);
    int code = http.POST(body);
    http.end();
    return code >= 200 && code < 300;
}

bool ApiClient::sendHeartbeat(HeartbeatApiResult &out) {
    out = HeartbeatApiResult{false, false, cfg_.debounce_secs, 0, false};

    WiFiClient plain;
    WiFiClientSecure secure;
    HTTPClient http;
    if (!beginHttp(http, plain, secure, cfg_, caPem_, "/api/v1/device/heartbeat")) {
        return false;
    }

    JsonDocument reqDoc;
    reqDoc["firmware_version"] = EGGMAN_FW_VERSION;
    String body;
    serializeJson(reqDoc, body);

    int code = http.POST(body);
    if (code < 200 || code >= 300) {
        http.end();
        return false;
    }

    String respStr = http.getString();
    http.end();

    JsonDocument respDoc;
    if (deserializeJson(respDoc, respStr)) {
        return false;
    }

    out.networkOk = true;
    out.enrollModeActive = respDoc["enroll_mode_active"] | false;
    out.debounceSecs = static_cast<uint16_t>(respDoc["debounce_secs"] | cfg_.debounce_secs);

    JsonArray cmds = respDoc["commands"].as<JsonArray>();
    if (!cmds.isNull()) {
        for (JsonObject cmd : cmds) {
            const char *ctype = cmd["command_type"] | "";
            if (strcmp(ctype, "relay_pulse") == 0) {
                uint32_t ms = cmd["payload"]["duration_ms"] | 3000U;
                if (ms > out.pendingRelayMs) {
                    out.pendingRelayMs = ms;
                }
            } else if (strcmp(ctype, "enroll_mode") == 0) {
                out.enrollModeActive = true;
            } else if (strcmp(ctype, "sync_allowlist") == 0) {
                out.syncAllowlistRequested = true;
            }
        }
    }
    return true;
}

bool ApiClient::syncAllowlist(AllowlistCache &cache) {
    WiFiClient plain;
    WiFiClientSecure secure;
    HTTPClient http;
    if (!beginHttp(http, plain, secure, cfg_, caPem_, "/api/v1/device/allowlist")) {
        return false;
    }

    int code = http.GET();
    if (code < 200 || code >= 300) {
        http.end();
        return false;
    }

    bool ok = cache.saveFromJson(http.getStream());
    http.end();
    return ok;
}
