#include "storage/config_store.h"

#include <ArduinoJson.h>
#include <LittleFS.h>

namespace {
constexpr const char *kConfigPath = "/config.json";
constexpr const char *kCaPath = "/ca.pem";
}  // namespace

bool ConfigStore::mountFilesystem() {
#if defined(ESP32)
    return LittleFS.begin(true);
#else
    if (LittleFS.begin()) {
        return true;
    }
    return LittleFS.format() && LittleFS.begin();
#endif
}

bool ConfigStore::loadConfig(DeviceConfig &cfg) {
    initDefaultDeviceConfig(cfg);
    if (!LittleFS.exists(kConfigPath)) {
        return false;
    }

    File f = LittleFS.open(kConfigPath, "r");
    if (!f) {
        return false;
    }

    JsonDocument doc;
    DeserializationError err = deserializeJson(doc, f);
    f.close();
    if (err) {
        return false;
    }

    safeCopyStr(cfg.wifi_ssid, sizeof(cfg.wifi_ssid), doc["wifi_ssid"] | "");
    safeCopyStr(cfg.wifi_pass, sizeof(cfg.wifi_pass), doc["wifi_pass"] | "");
    safeCopyStr(cfg.server_url, sizeof(cfg.server_url), doc["server_url"] | "");
    safeCopyStr(cfg.device_token, sizeof(cfg.device_token), doc["device_token"] | "");
    safeCopyStr(cfg.reader_role, sizeof(cfg.reader_role), doc["reader_role"] | "toggle");

    cfg.tls_insecure = doc["tls_insecure"] | false;
    cfg.relay_active_low = doc["relay_active_low"] | false;
    cfg.pin_rc522_ss = static_cast<int8_t>(doc["pin_rc522_ss"] | DEFAULT_PIN_RC522_SS);
    cfg.pin_rc522_rst = static_cast<int8_t>(doc["pin_rc522_rst"] | DEFAULT_PIN_RC522_RST);
    cfg.pin_relay = static_cast<int8_t>(doc["pin_relay"] | DEFAULT_PIN_RELAY);
    cfg.pin_led_green = static_cast<int8_t>(doc["pin_led_green"] | DEFAULT_PIN_LED_GREEN);
    cfg.pin_led_red = static_cast<int8_t>(doc["pin_led_red"] | DEFAULT_PIN_LED_RED);
    cfg.pin_buzzer = static_cast<int8_t>(doc["pin_buzzer"] | DEFAULT_PIN_BUZZER);
    cfg.pin_config_btn = static_cast<int8_t>(doc["pin_config_btn"] | DEFAULT_PIN_CONFIG_BTN);
    cfg.debounce_secs = static_cast<uint16_t>(doc["debounce_secs"] | EGGMAN_DEFAULT_DEBOUNCE_SECS);
    return true;
}

bool ConfigStore::saveConfig(const DeviceConfig &cfg) {
    JsonDocument doc;
    doc["wifi_ssid"] = cfg.wifi_ssid;
    doc["wifi_pass"] = cfg.wifi_pass;
    doc["server_url"] = cfg.server_url;
    doc["device_token"] = cfg.device_token;
    doc["reader_role"] = cfg.reader_role;
    doc["tls_insecure"] = cfg.tls_insecure;
    doc["relay_active_low"] = cfg.relay_active_low;
    doc["pin_rc522_ss"] = cfg.pin_rc522_ss;
    doc["pin_rc522_rst"] = cfg.pin_rc522_rst;
    doc["pin_relay"] = cfg.pin_relay;
    doc["pin_led_green"] = cfg.pin_led_green;
    doc["pin_led_red"] = cfg.pin_led_red;
    doc["pin_buzzer"] = cfg.pin_buzzer;
    doc["pin_config_btn"] = cfg.pin_config_btn;
    doc["debounce_secs"] = cfg.debounce_secs;

    File f = LittleFS.open(kConfigPath, "w");
    if (!f) {
        return false;
    }
    size_t written = serializeJson(doc, f);
    f.close();
    return written > 0;
}

bool ConfigStore::isProvisioned(const DeviceConfig &cfg) {
    return cfg.wifi_ssid[0] != '\0' && cfg.server_url[0] != '\0' && cfg.device_token[0] != '\0';
}

bool ConfigStore::loadCaCert(String &pemOut) {
    pemOut = "";
    if (!LittleFS.exists(kCaPath)) {
        return false;
    }
    File f = LittleFS.open(kCaPath, "r");
    if (!f) {
        return false;
    }
    pemOut = f.readString();
    f.close();
    pemOut.trim();
    return pemOut.length() > 0;
}

bool ConfigStore::saveCaCert(const String &pem) {
    String trimmed = pem;
    trimmed.trim();
    if (trimmed.length() == 0) {
        if (LittleFS.exists(kCaPath)) {
            LittleFS.remove(kCaPath);
        }
        return true;
    }
    File f = LittleFS.open(kCaPath, "w");
    if (!f) {
        return false;
    }
    size_t written = f.print(trimmed);
    f.close();
    return written > 0;
}
