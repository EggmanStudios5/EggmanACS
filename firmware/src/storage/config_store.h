#pragma once

#include <Arduino.h>

#include "config.h"

class ConfigStore {
public:
    static bool mountFilesystem();
    static bool loadConfig(DeviceConfig &cfg);
    static bool saveConfig(const DeviceConfig &cfg);
    static bool isProvisioned(const DeviceConfig &cfg);

    static bool loadCaCert(String &pemOut);
    static bool saveCaCert(const String &pem);
};
