#pragma once

#include <stdint.h>

#include "config.h"

enum class FeedbackPattern {
    Idle,
    Grant,
    OfflineGrant,
    Deny,
    EnrollMode,
    EnrollCaptured,
    PortalMode,
};

class FeedbackController {
public:
    void begin(const DeviceConfig &cfg);
    void update();

    void trigger(FeedbackPattern pattern, uint32_t relayPulseMs = 0);
    void setEnrollModeActive(bool active);
    void setPortalModeActive(bool active);

private:
    int8_t pinRelay_ = -1;
    bool relayActiveLow_ = false;
    int8_t pinGreen_ = -1;
    int8_t pinRed_ = -1;
    int8_t pinBuzzer_ = -1;

    FeedbackPattern activePattern_ = FeedbackPattern::Idle;
    uint32_t patternStartMs_ = 0;
    uint32_t relayUntilMs_ = 0;
    bool enrollModeActive_ = false;
    bool portalModeActive_ = false;

    void writeRelay(bool on);
    void writeGreen(bool on);
    void writeRed(bool on);
    void writeBuzzer(bool on);
};
