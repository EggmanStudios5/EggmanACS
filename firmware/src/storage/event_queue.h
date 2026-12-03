#pragma once

#include <Arduino.h>
#include <stddef.h>
#include <stdint.h>

struct QueuedScanRecord {
    char uid[33];
    uint64_t epoch_secs;
    uint8_t offline_granted;
    uint8_t reserved[2];
};

class EventQueue {
public:
    bool init();
    bool push(const String &uid, uint64_t epochSecs, bool offlineGranted);
    size_t peekBatch(QueuedScanRecord *outRecords, size_t maxRecords);
    bool popCount(size_t count);
    uint16_t count();
};
