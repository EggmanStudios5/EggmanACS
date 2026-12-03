#pragma once

#include <MFRC522.h>
#include <stdint.h>

#include "readers/card_reader.h"

class Rc522Reader : public ICardReader {
public:
    Rc522Reader(uint8_t ssPin, uint8_t rstPin);

    bool init() override;
    bool pollUid(String &uidOut) override;
    const char *driverName() const override { return "RC522-SPI"; }

private:
    MFRC522 mfrc522_;
};
