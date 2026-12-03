#include <cassert>
#include <cstdio>
#include <cstring>

#include "config.h"
#include "crypto/hmac_sha256.h"

static void testRfc4231Vector1() {
    // RFC 4231 Test Case 1: Key = 20 bytes of 0x0b, Data = "Hi There"
    uint8_t key[20];
    memset(key, 0x0b, sizeof(key));
    const char *data = "Hi There";

    uint8_t out[eggman_crypto::SHA256_DIGEST_SIZE];
    eggman_crypto::hmacSha256(key, sizeof(key), reinterpret_cast<const uint8_t *>(data), strlen(data), out);

    char hex[65];
    eggman_crypto::hexEncodeLower(out, sizeof(out), hex, sizeof(hex));
    assert(strcmp(hex, "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7") == 0);
}

static void testLongKeyHmac() {
    // RFC 4231 Test Case 6: 131-byte key triggers SHA-256 key compression
    uint8_t key[131];
    memset(key, 0xaa, sizeof(key));
    const char *data = "Test Using Larger Than Block-Size Key - Hash Key First";

    uint8_t out[eggman_crypto::SHA256_DIGEST_SIZE];
    eggman_crypto::hmacSha256(key, sizeof(key), reinterpret_cast<const uint8_t *>(data), strlen(data), out);

    char hex[65];
    eggman_crypto::hexEncodeLower(out, sizeof(out), hex, sizeof(hex));
    assert(strcmp(hex, "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54") == 0);
}

static void testHexRoundtripAndConstantTime() {
    const char *sampleHex = "04a1b2c3deadbeef";
    uint8_t raw[16];
    size_t decodedLen = 0;
    assert(eggman_crypto::hexDecode(sampleHex, raw, sizeof(raw), decodedLen));
    assert(decodedLen == 8);

    char roundtrip[32];
    eggman_crypto::hexEncodeLower(raw, decodedLen, roundtrip, sizeof(roundtrip));
    assert(strcmp(roundtrip, sampleHex) == 0);

    uint8_t invalid[8];
    size_t invLen = 0;
    assert(!eggman_crypto::hexDecode("ABC", invalid, sizeof(invalid), invLen));
    assert(!eggman_crypto::hexDecode("ZZZZ", invalid, sizeof(invalid), invLen));

    uint8_t a[4] = {1, 2, 3, 4};
    uint8_t b[4] = {1, 2, 3, 4};
    uint8_t c[4] = {1, 2, 3, 5};
    assert(eggman_crypto::constantTimeEquals(a, b, 4));
    assert(!eggman_crypto::constantTimeEquals(a, c, 4));
}

static void testSafeCopyAndDefaults() {
    DeviceConfig cfg;
    initDefaultDeviceConfig(cfg);
    // Zero hardcoded credentials
    assert(cfg.wifi_ssid[0] == '\0');
    assert(cfg.wifi_pass[0] == '\0');
    assert(cfg.server_url[0] == '\0');
    assert(cfg.device_token[0] == '\0');

    char tiny[5];
    safeCopyStr(tiny, sizeof(tiny), "overflow_string");
    assert(strcmp(tiny, "over") == 0);
}

int main() {
    testRfc4231Vector1();
    testLongKeyHmac();
    testHexRoundtripAndConstantTime();
    testSafeCopyAndDefaults();
    std::printf("All firmware core C++17 tests passed.\n");
    return 0;
}
