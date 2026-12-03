#include "feedback/feedback.h"

#include <Arduino.h>

void FeedbackController::begin(const DeviceConfig &cfg) {
    pinRelay_ = cfg.pin_relay;
    relayActiveLow_ = cfg.relay_active_low;
    pinGreen_ = cfg.pin_led_green;
    pinRed_ = cfg.pin_led_red;
    pinBuzzer_ = cfg.pin_buzzer;

    if (pinRelay_ >= 0) {
        pinMode(pinRelay_, OUTPUT);
        writeRelay(false);
    }
    if (pinGreen_ >= 0) {
        pinMode(pinGreen_, OUTPUT);
        writeGreen(false);
    }
    if (pinRed_ >= 0) {
        pinMode(pinRed_, OUTPUT);
        writeRed(false);
    }
    if (pinBuzzer_ >= 0) {
        pinMode(pinBuzzer_, OUTPUT);
        writeBuzzer(false);
    }
}

void FeedbackController::writeRelay(bool on) {
    if (pinRelay_ < 0) return;
    digitalWrite(pinRelay_, (on ^ relayActiveLow_) ? HIGH : LOW);
}

void FeedbackController::writeGreen(bool on) {
    if (pinGreen_ < 0) return;
    digitalWrite(pinGreen_, on ? HIGH : LOW);
}

void FeedbackController::writeRed(bool on) {
    if (pinRed_ < 0) return;
    digitalWrite(pinRed_, on ? HIGH : LOW);
}

void FeedbackController::writeBuzzer(bool on) {
    if (pinBuzzer_ < 0) return;
    digitalWrite(pinBuzzer_, on ? HIGH : LOW);
}

void FeedbackController::setEnrollModeActive(bool active) {
    enrollModeActive_ = active;
}

void FeedbackController::setPortalModeActive(bool active) {
    portalModeActive_ = active;
}

void FeedbackController::trigger(FeedbackPattern pattern, uint32_t relayPulseMs) {
    activePattern_ = pattern;
    patternStartMs_ = millis();

    if (relayPulseMs > 0) {
        uint32_t clamped = relayPulseMs > 30000U ? 30000U : relayPulseMs;
        relayUntilMs_ = millis() + clamped;
        writeRelay(true);
    }
}

void FeedbackController::update() {
    uint32_t now = millis();

    // Relay timer
    if (relayUntilMs_ != 0 && static_cast<int32_t>(now - relayUntilMs_) >= 0) {
        relayUntilMs_ = 0;
        writeRelay(false);
    }

    if (activePattern_ != FeedbackPattern::Idle) {
        uint32_t elapsed = now - patternStartMs_;

        switch (activePattern_) {
            case FeedbackPattern::Grant: {
                // Solid green 800ms + single crisp beep 180ms
                if (elapsed < 800) {
                    writeGreen(true);
                    writeRed(false);
                    writeBuzzer(elapsed < 180);
                } else {
                    activePattern_ = FeedbackPattern::Idle;
                }
                return;
            }
            case FeedbackPattern::OfflineGrant: {
                // Double green blink + double short beep
                if (elapsed < 900) {
                    bool on = (elapsed < 150) || (elapsed >= 300 && elapsed < 450);
                    writeGreen(on);
                    writeRed(false);
                    writeBuzzer(on);
                } else {
                    activePattern_ = FeedbackPattern::Idle;
                }
                return;
            }
            case FeedbackPattern::Deny: {
                // Triple rapid red blink + 2 harsh beeps
                if (elapsed < 900) {
                    bool blink = ((elapsed / 150) % 2) == 0;
                    bool beep = (elapsed < 220) || (elapsed >= 340 && elapsed < 560);
                    writeGreen(false);
                    writeRed(blink);
                    writeBuzzer(beep);
                } else {
                    activePattern_ = FeedbackPattern::Idle;
                }
                return;
            }
            case FeedbackPattern::EnrollCaptured: {
                // Alternating green+red celebration + 2 ascending chirps
                if (elapsed < 700) {
                    writeGreen(true);
                    writeRed(elapsed < 350);
                    writeBuzzer((elapsed < 120) || (elapsed >= 220 && elapsed < 360));
                } else {
                    activePattern_ = FeedbackPattern::Idle;
                }
                return;
            }
            default:
                activePattern_ = FeedbackPattern::Idle;
                break;
        }
    }

    // Background idle states
    writeBuzzer(false);
    if (portalModeActive_) {
        // Slow alternating amber/green-red pulse indicating captive portal active
        uint32_t phase = (now / 400) % 2;
        writeGreen(phase == 0);
        writeRed(phase == 1);
    } else if (enrollModeActive_) {
        // Fast alternating green/red pulse indicating waiting for enrollment tap
        uint32_t phase = (now / 160) % 2;
        writeGreen(phase == 0);
        writeRed(phase == 1);
    } else {
        writeGreen(false);
        writeRed(false);
    }
}
