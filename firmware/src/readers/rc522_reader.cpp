#include "readers/rc522_reader.h"

#include <SPI.h>
#include <stdio.h>

Rc522Reader::Rc522Reader(uint8_t ssPin, uint8_t rstPin) : mfrc522_(ssPin, rstPin) {}

bool Rc522Reader::init() {
    SPI.begin();
    mfrc522_.PCD_Init();
    // Read RC522 VersionReg to verify SPI wiring
    byte ver = mfrc522_.PCD_ReadRegister(MFRC522::VersionReg);
    return ver != 0x00 && ver != 0xFF;
}

bool Rc522Reader::pollUid(String &uidOut) {
    if (!mfrc522_.PICC_IsNewCardPresent()) {
        return false;
    }
    if (!mfrc522_.PICC_ReadCardSerial()) {
        return false;
    }

    char buf[33];
    size_t pos = 0;
    for (byte i = 0; i < mfrc522_.uid.size && (pos + 2) < sizeof(buf); ++i) {
        snprintf(&buf[pos], sizeof(buf) - pos, "%02X", mfrc522_.uid.uidByte[i]);
        pos += 2;
    }
    buf[pos] = '\0';

    mfrc522_.PICC_HaltA();
    mfrc522_.PCD_StopCrypto1();

    if (pos < 4) {
        return false;
    }

    uidOut = String(buf);
    return true;
}
