#pragma once

#include <stddef.h>
#include <stdint.h>

namespace eggman_crypto {

static constexpr size_t SHA256_DIGEST_SIZE = 32;

void sha256(const uint8_t *data, size_t len, uint8_t out[SHA256_DIGEST_SIZE]);

void hmacSha256(
    const uint8_t *key,
    size_t keyLen,
    const uint8_t *data,
    size_t dataLen,
    uint8_t out[SHA256_DIGEST_SIZE]
);

bool hexDecode(const char *hexStr, uint8_t *outBuf, size_t maxOutLen, size_t &outLen);

void hexEncodeLower(const uint8_t *bytes, size_t len, char *outHex, size_t outHexSize);

bool constantTimeEquals(const uint8_t *a, const uint8_t *b, size_t len);

}  // namespace eggman_crypto
