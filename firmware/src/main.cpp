#include <Arduino.h>
#include <string.h>
#include <time.h>

#if defined(ESP32)
#include <WiFi.h>
#include <esp_idf_version.h>
#include <esp_task_wdt.h>
#else
#include <ESP8266WiFi.h>
#endif

#include "config.h"
#include "feedback/feedback.h"
#include "network/api_client.h"
#include "network/captive_portal.h"
#include "readers/card_reader.h"
#include "readers/rc522_reader.h"
#include "storage/allowlist_cache.h"
#include "storage/config_store.h"
#include "storage/event_queue.h"

namespace {

DeviceConfig g_config;
String g_caPem;
bool g_portalMode = false;

FeedbackController g_feedback;
CaptivePortal g_portal;
ApiClient g_api;
AllowlistCache g_allowlist;
EventQueue g_queue;
ICardReader *g_reader = nullptr;

// Non-blocking timers
uint32_t g_lastWifiAttemptMs = 0;
uint32_t g_lastHeartbeatMs = 0;
uint32_t g_lastAllowlistSyncMs = 0;
uint32_t g_lastBatchFlushMs = 0;
bool g_ntpConfigured = false;
bool g_initialSyncDone = false;

// Per-card debounce state
String g_lastCardUid;
uint32_t g_lastCardSeenMs = 0;

void enableHardwareWatchdog() {
#if defined(ESP32)
#if ESP_IDF_VERSION >= ESP_IDF_VERSION_VAL(5, 0, 0)
    esp_task_wdt_config_t wdtCfg = {
        .timeout_ms = EGGMAN_WATCHDOG_SECS * 1000U,
        .idle_core_mask = 0,
        .trigger_panic = true,
    };
    esp_task_wdt_init(&wdtCfg);
#else
    esp_task_wdt_init(EGGMAN_WATCHDOG_SECS, true);
#endif
    esp_task_wdt_add(nullptr);
#else
    ESP.wdtEnable(WDTO_8S);
#endif
}

void feedWatchdog() {
#if defined(ESP32)
    esp_task_wdt_reset();
#else
    ESP.wdtFeed();
#endif
}

uint64_t currentEpochSecs() {
    time_t now = time(nullptr);
    if (now > 1700000000L) {
        return static_cast<uint64_t>(now);
    }
    return 0;
}

bool isConfigButtonHeldOnBoot(int8_t btnPin) {
    if (btnPin < 0) return false;
    pinMode(btnPin, INPUT_PULLUP);
    uint32_t start = millis();
    while (millis() - start < EGGMAN_BOOT_PORTAL_HOLD_MS) {
        if (digitalRead(btnPin) != LOW) {
            return false;
        }
        delay(25);
    }
    return true;
}

void ensureWifiConnected() {
    if (WiFi.status() == WL_CONNECTED) {
        if (!g_ntpConfigured) {
            configTime(0, 0, "pool.ntp.org", "time.nist.gov");
            g_ntpConfigured = true;
        }
        return;
    }

    uint32_t now = millis();
    if (g_lastWifiAttemptMs == 0 || (now - g_lastWifiAttemptMs) >= EGGMAN_WIFI_RETRY_MS) {
        g_lastWifiAttemptMs = now;
        WiFi.mode(WIFI_STA);
        WiFi.begin(g_config.wifi_ssid, g_config.wifi_pass);
    }
}

bool isDebounced(const String &uid) {
    uint32_t cooldownMs = static_cast<uint32_t>(g_config.debounce_secs) * 1000UL;
    if (cooldownMs == 0 || g_lastCardUid.length() == 0) {
        return false;
    }
    return (uid == g_lastCardUid) && ((millis() - g_lastCardSeenMs) < cooldownMs);
}

void handleCardTap(const String &uid) {
    if (isDebounced(uid)) {
        return;
    }
    g_lastCardUid = uid;
    g_lastCardSeenMs = millis();

    uint64_t epoch = currentEpochSecs();

    if (WiFi.status() == WL_CONNECTED) {
        ScanApiResult res;
        if (g_api.sendScan(uid, epoch, res)) {
            if (res.enrollCaptured) {
                g_feedback.setEnrollModeActive(false);
                g_feedback.trigger(FeedbackPattern::EnrollCaptured);
            } else if (res.debounced) {
                // Ignore without altering LED state
            } else if (res.granted) {
                g_feedback.trigger(FeedbackPattern::Grant, res.relayMs);
            } else {
                g_feedback.trigger(FeedbackPattern::Deny);
            }
            return;
        }
    }

    // Offline failover: verify against locally cached HMAC allowlist and queue event
    bool allowed = g_allowlist.isAllowed(uid);
    g_queue.push(uid, epoch, allowed);

    if (allowed) {
        uint32_t relayMs = (strcmp(g_config.reader_role, "door") == 0) ? 3000U : 0U;
        g_feedback.trigger(FeedbackPattern::OfflineGrant, relayMs);
    } else {
        g_feedback.trigger(FeedbackPattern::Deny);
    }
}

}  // namespace

void setup() {
    Serial.begin(115200);

    if (!ConfigStore::mountFilesystem()) {
        Serial.println("[Eggman] LittleFS mount failed");
    }

    bool hasCfg = ConfigStore::loadConfig(g_config);
    ConfigStore::loadCaCert(g_caPem);

    g_feedback.begin(g_config);

    bool forcePortal = isConfigButtonHeldOnBoot(g_config.pin_config_btn);
    if (!hasCfg || !ConfigStore::isProvisioned(g_config) || forcePortal) {
        g_portalMode = true;
        g_feedback.setPortalModeActive(true);
        g_portal.begin(g_config, g_caPem);
        Serial.println("[Eggman] Captive portal started");
        enableHardwareWatchdog();
        return;
    }

    g_queue.init();
    g_api.configure(g_config, g_caPem);

    g_reader = new Rc522Reader(
        static_cast<uint8_t>(g_config.pin_rc522_ss),
        static_cast<uint8_t>(g_config.pin_rc522_rst)
    );
    if (g_reader->init()) {
        Serial.print("[Eggman] Reader ready: ");
        Serial.println(g_reader->driverName());
    } else {
        Serial.println("[Eggman] Reader init failed (check SPI wiring)");
    }

    ensureWifiConnected();
    enableHardwareWatchdog();
}

void loop() {
    feedWatchdog();
    g_feedback.update();

    if (g_portalMode) {
        g_portal.loop();
        return;
    }

    ensureWifiConnected();

    // 1. Poll RFID reader
    if (g_reader != nullptr) {
        String uid;
        if (g_reader->pollUid(uid)) {
            handleCardTap(uid);
        }
    }

    uint32_t now = millis();

    // 2. Online sync tasks
    if (WiFi.status() == WL_CONNECTED) {
        if (!g_initialSyncDone) {
            g_initialSyncDone = true;
            g_api.syncAllowlist(g_allowlist);
            g_lastAllowlistSyncMs = now;
        }

        // Periodic heartbeat + remote command execution
        if ((now - g_lastHeartbeatMs) >= EGGMAN_HEARTBEAT_INTERVAL_MS) {
            g_lastHeartbeatMs = now;
            HeartbeatApiResult hb;
            if (g_api.sendHeartbeat(hb)) {
                g_config.debounce_secs = hb.debounceSecs;
                g_feedback.setEnrollModeActive(hb.enrollModeActive);
                if (hb.pendingRelayMs > 0) {
                    g_feedback.trigger(FeedbackPattern::Grant, hb.pendingRelayMs);
                }
                if (hb.syncAllowlistRequested) {
                    g_api.syncAllowlist(g_allowlist);
                    g_lastAllowlistSyncMs = now;
                }
            }
        }

        // Flush queued offline scan events
        if (g_queue.count() > 0 && (now - g_lastBatchFlushMs) >= EGGMAN_BATCH_FLUSH_INTERVAL_MS) {
            g_lastBatchFlushMs = now;
            QueuedScanRecord batch[EGGMAN_QUEUE_BATCH_SIZE];
            size_t n = g_queue.peekBatch(batch, EGGMAN_QUEUE_BATCH_SIZE);
            if (n > 0 && g_api.sendBatch(batch, n)) {
                g_queue.popCount(n);
            }
        }

        // Periodic allowlist refresh
        if ((now - g_lastAllowlistSyncMs) >= EGGMAN_ALLOWLIST_SYNC_MS) {
            g_lastAllowlistSyncMs = now;
            g_api.syncAllowlist(g_allowlist);
        }
    }
}
