#include "storage/event_queue.h"

#include <LittleFS.h>
#include <string.h>

#include "config.h"

namespace {

constexpr uint32_t kQueueMagic = 0x45475131UL;  // "EGQ1"
constexpr const char *kQueuePath = "/events.ring";

struct QueueHeader {
    uint32_t magic;
    uint16_t head;
    uint16_t count;
};

size_t slotOffset(uint16_t index) {
    return sizeof(QueueHeader) + static_cast<size_t>(index) * sizeof(QueuedScanRecord);
}

bool readHeader(File &f, QueueHeader &hdr) {
    f.seek(0, SeekSet);
    if (f.read(reinterpret_cast<uint8_t *>(&hdr), sizeof(hdr)) != sizeof(hdr)) {
        return false;
    }
    return hdr.magic == kQueueMagic && hdr.head < EGGMAN_QUEUE_CAPACITY &&
           hdr.count <= EGGMAN_QUEUE_CAPACITY;
}

bool writeHeader(File &f, const QueueHeader &hdr) {
    f.seek(0, SeekSet);
    return f.write(reinterpret_cast<const uint8_t *>(&hdr), sizeof(hdr)) == sizeof(hdr);
}

}  // namespace

bool EventQueue::init() {
    if (LittleFS.exists(kQueuePath)) {
        File f = LittleFS.open(kQueuePath, "r+");
        if (f) {
            QueueHeader hdr;
            if (readHeader(f, hdr)) {
                f.close();
                return true;
            }
            f.close();
        }
    }

    File f = LittleFS.open(kQueuePath, "w+");
    if (!f) {
        return false;
    }
    QueueHeader hdr{kQueueMagic, 0, 0};
    bool ok = writeHeader(f, hdr);
    if (ok) {
        QueuedScanRecord empty;
        memset(&empty, 0, sizeof(empty));
        for (uint16_t i = 0; i < EGGMAN_QUEUE_CAPACITY; ++i) {
            if (f.write(reinterpret_cast<const uint8_t *>(&empty), sizeof(empty)) != sizeof(empty)) {
                ok = false;
                break;
            }
        }
    }
    f.close();
    return ok;
}

bool EventQueue::push(const String &uid, uint64_t epochSecs, bool offlineGranted) {
    File f = LittleFS.open(kQueuePath, "r+");
    if (!f) {
        if (!init()) {
            return false;
        }
        f = LittleFS.open(kQueuePath, "r+");
        if (!f) {
            return false;
        }
    }

    QueueHeader hdr;
    if (!readHeader(f, hdr)) {
        f.close();
        return false;
    }

    uint16_t writeIdx = static_cast<uint16_t>((hdr.head + hdr.count) % EGGMAN_QUEUE_CAPACITY);
    if (hdr.count == EGGMAN_QUEUE_CAPACITY) {
        // Ring buffer full: overwrite oldest slot and advance head
        hdr.head = static_cast<uint16_t>((hdr.head + 1) % EGGMAN_QUEUE_CAPACITY);
    } else {
        ++hdr.count;
    }

    QueuedScanRecord rec;
    memset(&rec, 0, sizeof(rec));
    safeCopyStr(rec.uid, sizeof(rec.uid), uid.c_str());
    rec.epoch_secs = epochSecs;
    rec.offline_granted = offlineGranted ? 1 : 0;

    f.seek(slotOffset(writeIdx), SeekSet);
    bool wroteRec = f.write(reinterpret_cast<const uint8_t *>(&rec), sizeof(rec)) == sizeof(rec);
    bool wroteHdr = writeHeader(f, hdr);
    f.close();
    return wroteRec && wroteHdr;
}

size_t EventQueue::peekBatch(QueuedScanRecord *outRecords, size_t maxRecords) {
    if (outRecords == nullptr || maxRecords == 0 || !LittleFS.exists(kQueuePath)) {
        return 0;
    }
    File f = LittleFS.open(kQueuePath, "r");
    if (!f) {
        return 0;
    }

    QueueHeader hdr;
    if (!readHeader(f, hdr) || hdr.count == 0) {
        f.close();
        return 0;
    }

    size_t toRead = hdr.count < maxRecords ? hdr.count : maxRecords;
    size_t readCount = 0;
    for (size_t i = 0; i < toRead; ++i) {
        uint16_t idx = static_cast<uint16_t>((hdr.head + i) % EGGMAN_QUEUE_CAPACITY);
        f.seek(slotOffset(idx), SeekSet);
        if (f.read(reinterpret_cast<uint8_t *>(&outRecords[readCount]), sizeof(QueuedScanRecord)) !=
            sizeof(QueuedScanRecord)) {
            break;
        }
        ++readCount;
    }
    f.close();
    return readCount;
}

bool EventQueue::popCount(size_t count) {
    if (count == 0) return true;
    File f = LittleFS.open(kQueuePath, "r+");
    if (!f) return false;

    QueueHeader hdr;
    if (!readHeader(f, hdr)) {
        f.close();
        return false;
    }

    size_t actual = count > hdr.count ? hdr.count : count;
    hdr.head = static_cast<uint16_t>((hdr.head + actual) % EGGMAN_QUEUE_CAPACITY);
    hdr.count = static_cast<uint16_t>(hdr.count - actual);
    bool ok = writeHeader(f, hdr);
    f.close();
    return ok;
}

uint16_t EventQueue::count() {
    if (!LittleFS.exists(kQueuePath)) {
        return 0;
    }
    File f = LittleFS.open(kQueuePath, "r");
    if (!f) {
        return 0;
    }
    QueueHeader hdr;
    bool ok = readHeader(f, hdr);
    f.close();
    return ok ? hdr.count : 0;
}
