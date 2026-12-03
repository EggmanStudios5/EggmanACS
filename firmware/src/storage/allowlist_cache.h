#pragma once

#include <Arduino.h>
#include <stddef.h>
#include <stdint.h>

class AllowlistCache {
public:
    bool saveFromJson(Stream &jsonStream);
    bool isAllowed(const String &normalizedUid) const;
    uint32_t entryCount() const;
};
