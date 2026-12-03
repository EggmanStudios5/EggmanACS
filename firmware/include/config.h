#pragma once

#include <stddef.h>
#include <stdint.h>
#include <string.h>

#define EGGMAN_FW_VERSION "1.0.0"

// Timing & intervals (milliseconds)
#define EGGMAN_WIFI_RETRY_MS 10000UL
#define EGGMAN_HEARTBEAT_INTERVAL_MS 15000UL
#define EGGMAN_ALLOWLIST_SYNC_MS 300000UL
#define EGGMAN_BATCH_FLUSH_INTERVAL_MS 5000UL
#define EGGMAN_HTTP_TIMEOUT_MS 6000
#define EGGMAN_DEFAULT_DEBOUNCE_SECS 3U
#define EGGMAN_BOOT_PORTAL_HOLD_MS 2000UL
#define EGGMAN_WATCHDOG_SECS 15U

// Bounded storage & queue constants
#define EGGMAN_QUEUE_CAPACITY 256U
#define EGGMAN_QUEUE_BATCH_SIZE 25U
#define EGGMAN_MAX_ALLOWLIST_ENTRIES 4096U

// Captive portal constants
#define EGGMAN_AP_PREFIX "EggmanAccess-Setup-"

// Default conflict-free GPIO pin mappings (configurable via captive portal)
#if defined(ESP32)
#define DEFAULT_PIN_RC522_SS 5
#define DEFAULT_PIN_RC522_RST 22
#define DEFAULT_PIN_RELAY 26
#define DEFAULT_PIN_LED_GREEN 27
#define DEFAULT_PIN_LED_RED 14
#define DEFAULT_PIN_BUZZER 25
#define DEFAULT_PIN_CONFIG_BTN 0
#elif defined(ESP8266)
#define DEFAULT_PIN_RC522_SS 15   // D8
#define DEFAULT_PIN_RC522_RST 0   // D3
#define DEFAULT_PIN_RELAY 5       // D1
#define DEFAULT_PIN_LED_GREEN 4   // D2
#define DEFAULT_PIN_LED_RED 16    // D0
#define DEFAULT_PIN_BUZZER 2      // D4 (active low on built-in LED; safe for passive/active buzzer)
#define DEFAULT_PIN_CONFIG_BTN 0  // D3 (hold LOW on boot for setup portal)
#else
#define DEFAULT_PIN_RC522_SS 5
#define DEFAULT_PIN_RC522_RST 22
#define DEFAULT_PIN_RELAY 26
#define DEFAULT_PIN_LED_GREEN 27
#define DEFAULT_PIN_LED_RED 14
#define DEFAULT_PIN_BUZZER 25
#define DEFAULT_PIN_CONFIG_BTN 0
#endif

struct DeviceConfig {
    char wifi_ssid[64];
    char wifi_pass[64];
    char server_url[192];
    char device_token[128];
    char reader_role[16];  // "in", "out", "toggle", "door"
    bool tls_insecure;
    bool relay_active_low;
    int8_t pin_rc522_ss;
    int8_t pin_rc522_rst;
    int8_t pin_relay;
    int8_t pin_led_green;
    int8_t pin_led_red;
    int8_t pin_buzzer;
    int8_t pin_config_btn;
    uint16_t debounce_secs;
};

inline void initDefaultDeviceConfig(DeviceConfig &cfg) {
    memset(&cfg, 0, sizeof(cfg));
    // Zero hardcoded credentials: wifi_ssid, wifi_pass, server_url, device_token stay empty
    strncpy(cfg.reader_role, "toggle", sizeof(cfg.reader_role) - 1);
    cfg.tls_insecure = false;
    cfg.relay_active_low = false;
    cfg.pin_rc522_ss = DEFAULT_PIN_RC522_SS;
    cfg.pin_rc522_rst = DEFAULT_PIN_RC522_RST;
    cfg.pin_relay = DEFAULT_PIN_RELAY;
    cfg.pin_led_green = DEFAULT_PIN_LED_GREEN;
    cfg.pin_led_red = DEFAULT_PIN_LED_RED;
    cfg.pin_buzzer = DEFAULT_PIN_BUZZER;
    cfg.pin_config_btn = DEFAULT_PIN_CONFIG_BTN;
    cfg.debounce_secs = EGGMAN_DEFAULT_DEBOUNCE_SECS;
}

inline void safeCopyStr(char *dst, size_t dstSize, const char *src) {
    if (dst == nullptr || dstSize == 0) {
        return;
    }
    if (src == nullptr) {
        dst[0] = '\0';
        return;
    }
    size_t i = 0;
    while (i + 1 < dstSize && src[i] != '\0') {
        dst[i] = src[i];
        ++i;
    }
    dst[i] = '\0';
}
