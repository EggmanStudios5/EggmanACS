#include "storage/allowlist_cache.h"

#include <ArduinoJson.h>
#include <LittleFS.h>
#include <string.h>

#include "config.h"
#include "crypto/hmac_sha256.h"

namespace {

constexpr uint32_t kAllowlistMagic = 0x4547414CUL;  // "EGAL"
constexpr const char *kAllowlistPath = "/allowlist.dat";
constexpr const char *kAllowlistTmpPath = "/allowlist.tmp";

struct AllowlistHeader {
    uint32_t magic;
    uint32_t keyLen;
    uint32_t entryCount;
    uint8_t keyBytes[64];
};

}  // namespace

bool AllowlistCache::saveFromJson(Stream &jsonStream) {
    JsonDocument doc;
    DeserializationError err = deserializeJson(doc, jsonStream);
    if (err) {
        return false;
    }

    const char *keyHex = doc["cache_key_hex"] | "";
    uint8_t keyBuf[64];
    memset(keyBuf, 0, sizeof(keyBuf));
    size_t keyLen = 0;
    if (!eggman_crypto::hexDecode(keyHex, keyBuf, sizeof(keyBuf), keyLen) || keyLen == 0) {
        return false;
    }

    JsonArray entries = doc["entries"].as<JsonArray>();
    if (entries.isNull()) {
        return false;
    }

    File f = LittleFS.open(kAllowlistTmpPath, "w");
    if (!f) {
        return false;
    }

    AllowlistHeader hdr;
    memset(&hdr, 0, sizeof(hdr));
    hdr.magic = kAllowlistMagic;
    hdr.keyLen = static_cast<uint32_t>(keyLen);
    memcpy(hdr.keyBytes, keyBuf, keyLen);

    // Reserve header bytes at offset 0
    if (f.write(reinterpret_cast<const uint8_t *>(&hdr), sizeof(hdr)) != sizeof(hdr)) {
        f.close();
        LittleFS.remove(kAllowlistTmpPath);
        return false;
    }

    uint32_t count = 0;
    for (JsonVariant v : entries) {
        if (count >= EGGMAN_MAX_ALLOWLIST_ENTRIES) {
            break;
        }
        const char *entryHex = v.as<const char *>();
        uint8_t digest[eggman_crypto::SHA256_DIGEST_SIZE];
        size_t decodedLen = 0;
        if (entryHex != nullptr &&
            eggman_crypto::hexDecode(entryHex, digest, sizeof(digest), decodedLen) &&
            decodedLen == eggman_crypto::SHA256_DIGEST_SIZE) {
            if (f.write(digest, sizeof(digest)) != sizeof(digest)) {
                f.close();
                LittleFS.remove(kAllowlistTmpPath);
                return false;
            }
            ++count;
        }
    }

    hdr.entryCount = count;
    f.seek(0, SeekSet);
    f.write(reinterpret_cast<const uint8_t *>(&hdr), sizeof(hdr));
    f.close();

    if (LittleFS.exists(kAllowlistPath)) {
        LittleFS.remove(kAllowlistPath);
    }
    return LittleFS.rename(kAllowlistTmpPath, kAllowlistPath);
}

bool AllowlistCache::isAllowed(const String &normalizedUid) const {
    if (normalizedUid.length() < 4 || !LittleFS.exists(kAllowlistPath)) {
        return false;
    }

    File f = LittleFS.open(kAllowlistPath, "r");
    if (!f) {
        return false;
    }

    AllowlistHeader hdr;
    if (f.read(reinterpret_cast<uint8_t *>(&hdr), sizeof(hdr)) != sizeof(hdr)) {
        f.close();
        return false;
    }
    if (hdr.magic != kAllowlistMagic || hdr.keyLen == 0 || hdr.keyLen > sizeof(hdr.keyBytes)) {
        f.close();
        return false;
    }

    uint8_t target[eggman_crypto::SHA256_DIGEST_SIZE];
    eggman_crypto::hmacSha256(
        hdr.keyBytes,
        hdr.keyLen,
        reinterpret_cast<const uint8_t *>(normalizedUid.c_str()),
        normalizedUid.length(),
        target
    );

    uint8_t candidate[eggman_crypto::SHA256_DIGEST_SIZE];
    bool found = false;
    for (uint32_t i = 0; i < hdr.entryCount; ++i) {
        if (f.read(candidate, sizeof(candidate)) != sizeof(candidate)) {
            break;
        }
        if (eggman_crypto::constantTimeEquals(target, candidate, sizeof(target))) {
            found = true;
            break;
        }
    }

    f.close();
    return found;
}

uint32_t AllowlistCache::entryCount() const {
    if (!LittleFS.exists(kAllowlistPath)) {
        return 0;
    }
    File f = LittleFS.open(kAllowlistPath, "r");
    if (!f) {
        return 0;
    }
    AllowlistHeader hdr;
    size_t n = f.read(reinterpret_cast<uint8_t *>(&hdr), sizeof(hdr));
    f.close();
    if (n != sizeof(hdr) || hdr.magic != kAllowlistMagic) {
        return 0;
    }
    return hdr.entryCount;
}
