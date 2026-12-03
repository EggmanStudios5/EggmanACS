#pragma once

#include <Arduino.h>

/**
 * Abstract RFID/NFC card reader interface.
 * Implement this interface to drop in PN532, Wiegand, or other reader drivers
 * without modifying main loop, caching, or networking logic.
 */
class ICardReader {
public:
    virtual ~ICardReader() = default;

    /** Initialize hardware peripheral. Returns true on success. */
    virtual bool init() = 0;

    /**
     * Non-blocking poll for a presented card.
     * When a card is read, sets uidOut to normalized uppercase hex (e.g. "04A1B2C3")
     * and returns true.
     */
    virtual bool pollUid(String &uidOut) = 0;

    virtual const char *driverName() const = 0;
};
