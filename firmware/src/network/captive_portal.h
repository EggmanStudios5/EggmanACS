#pragma once

#include "config.h"

class CaptivePortal {
public:
    void begin(const DeviceConfig &currentCfg, const String &currentCaPem);
    void loop();
    bool savedAndShouldReboot() const { return savedRebootPending_; }

private:
    DeviceConfig cfg_{};
    String caPem_;
    bool savedRebootPending_ = false;
    uint32_t rebootAtMs_ = 0;

    void handleRoot();
    void handleSave();
    void handleNotFound();
    String buildHtmlPage() const;
};
