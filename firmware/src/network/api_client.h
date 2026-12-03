#pragma once

#include <Arduino.h>
#include <stddef.h>
#include <stdint.h>

#include "config.h"
#include "storage/allowlist_cache.h"
#include "storage/event_queue.h"

struct ScanApiResult {
    bool networkOk;
    bool granted;
    bool debounced;
    bool enrollCaptured;
    uint32_t relayMs;
};

struct HeartbeatApiResult {
    bool networkOk;
    bool enrollModeActive;
    uint16_t debounceSecs;
    uint32_t pendingRelayMs;
    bool syncAllowlistRequested;
};

class ApiClient {
public:
    void configure(const DeviceConfig &cfg, const String &caPem);

    bool sendScan(const String &uid, uint64_t epochSecs, ScanApiResult &out);
    bool sendBatch(const QueuedScanRecord *records, size_t count);
    bool sendHeartbeat(HeartbeatApiResult &out);
    bool syncAllowlist(AllowlistCache &cache);

private:
    DeviceConfig cfg_{};
    String caPem_;

    static void formatRfc3339Utc(uint64_t epochSecs, char *out, size_t outSize);
};
