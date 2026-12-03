#include "crypto/hmac_sha256.h"

#include <string.h>

namespace eggman_crypto {

namespace {

constexpr uint32_t K[64] = {
    0x428a2f98U, 0x71374491U, 0xb5c0fbcfU, 0xe9b5dba5U, 0x3956c25bU, 0x59f111f1U, 0x923f82a4U,
    0xab1c5ed5U, 0xd807aa98U, 0x12835b01U, 0x243185beU, 0x550c7dc3U, 0x72be5d74U, 0x80deb1feU,
    0x9bdc06a7U, 0xc19bf174U, 0xe49b69c1U, 0xefbe4786U, 0x0fc19dc6U, 0x240ca1ccU, 0x2de92c6fU,
    0x4a7484aaU, 0x5cb0a9dcU, 0x76f988daU, 0x983e5152U, 0xa831c66dU, 0xb00327c8U, 0xbf597fc7U,
    0xc6e00bf3U, 0xd5a79147U, 0x06ca6351U, 0x14292967U, 0x27b70a85U, 0x2e1b2138U, 0x4d2c6dfcU,
    0x53380d13U, 0x650a7354U, 0x766a0abbU, 0x81c2c92eU, 0x92722c85U, 0xa2bfe8a1U, 0xa81a664bU,
    0xc24b8b70U, 0xc76c51a3U, 0xd192e819U, 0xd6990624U, 0xf40e3585U, 0x106aa070U, 0x19a4c116U,
    0x1e376c08U, 0x2748774cU, 0x34b0bcb5U, 0x391c0cb3U, 0x4ed8aa4aU, 0x5b9cca4fU, 0x682e6ff3U,
    0x748f82eeU, 0x78a5636fU, 0x84c87814U, 0x8cc70208U, 0x90befffaU, 0xa4506cebU, 0xbef9a3f7U,
    0xc67178f2U
};

inline uint32_t rotr(uint32_t x, uint32_t n) {
    return (x >> n) | (x << (32U - n));
}

struct Sha256Ctx {
    uint32_t state[8];
    uint64_t bitLen;
    uint8_t buffer[64];
    size_t bufferLen;
};

void sha256Transform(Sha256Ctx &ctx, const uint8_t block[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; ++i) {
        w[i] = (static_cast<uint32_t>(block[i * 4]) << 24) |
               (static_cast<uint32_t>(block[i * 4 + 1]) << 16) |
               (static_cast<uint32_t>(block[i * 4 + 2]) << 8) |
               static_cast<uint32_t>(block[i * 4 + 3]);
    }
    for (int i = 16; i < 64; ++i) {
        uint32_t s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }

    uint32_t a = ctx.state[0];
    uint32_t b = ctx.state[1];
    uint32_t c = ctx.state[2];
    uint32_t d = ctx.state[3];
    uint32_t e = ctx.state[4];
    uint32_t f = ctx.state[5];
    uint32_t g = ctx.state[6];
    uint32_t h = ctx.state[7];

    for (int i = 0; i < 64; ++i) {
        uint32_t s1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t temp1 = h + s1 + ch + K[i] + w[i];
        uint32_t s0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t temp2 = s0 + maj;

        h = g;
        g = f;
        f = e;
        e = d + temp1;
        d = c;
        c = b;
        b = a;
        a = temp1 + temp2;
    }

    ctx.state[0] += a;
    ctx.state[1] += b;
    ctx.state[2] += c;
    ctx.state[3] += d;
    ctx.state[4] += e;
    ctx.state[5] += f;
    ctx.state[6] += g;
    ctx.state[7] += h;
}

void sha256Init(Sha256Ctx &ctx) {
    ctx.state[0] = 0x6a09e667U;
    ctx.state[1] = 0xbb67ae85U;
    ctx.state[2] = 0x3c6ef372U;
    ctx.state[3] = 0xa54ff53aU;
    ctx.state[4] = 0x510e527fU;
    ctx.state[5] = 0x9b05688cU;
    ctx.state[6] = 0x1f83d9abU;
    ctx.state[7] = 0x5be0cd19U;
    ctx.bitLen = 0;
    ctx.bufferLen = 0;
}

void sha256Update(Sha256Ctx &ctx, const uint8_t *data, size_t len) {
    for (size_t i = 0; i < len; ++i) {
        ctx.buffer[ctx.bufferLen++] = data[i];
        if (ctx.bufferLen == 64) {
            sha256Transform(ctx, ctx.buffer);
            ctx.bitLen += 512;
            ctx.bufferLen = 0;
        }
    }
}

void sha256Final(Sha256Ctx &ctx, uint8_t out[SHA256_DIGEST_SIZE]) {
    ctx.bitLen += static_cast<uint64_t>(ctx.bufferLen) * 8ULL;

    size_t i = ctx.bufferLen;
    if (ctx.bufferLen < 56) {
        ctx.buffer[i++] = 0x80;
        while (i < 56) {
            ctx.buffer[i++] = 0x00;
        }
    } else {
        ctx.buffer[i++] = 0x80;
        while (i < 64) {
            ctx.buffer[i++] = 0x00;
        }
        sha256Transform(ctx, ctx.buffer);
        memset(ctx.buffer, 0, 56);
    }

    for (int b = 0; b < 8; ++b) {
        ctx.buffer[56 + b] = static_cast<uint8_t>((ctx.bitLen >> ((7 - b) * 8)) & 0xffU);
    }
    sha256Transform(ctx, ctx.buffer);

    for (int j = 0; j < 8; ++j) {
        out[j * 4] = static_cast<uint8_t>((ctx.state[j] >> 24) & 0xffU);
        out[j * 4 + 1] = static_cast<uint8_t>((ctx.state[j] >> 16) & 0xffU);
        out[j * 4 + 2] = static_cast<uint8_t>((ctx.state[j] >> 8) & 0xffU);
        out[j * 4 + 3] = static_cast<uint8_t>(ctx.state[j] & 0xffU);
    }
}

int hexCharValue(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

}  // namespace

void sha256(const uint8_t *data, size_t len, uint8_t out[SHA256_DIGEST_SIZE]) {
    Sha256Ctx ctx;
    sha256Init(ctx);
    if (data != nullptr && len > 0) {
        sha256Update(ctx, data, len);
    }
    sha256Final(ctx, out);
}

void hmacSha256(
    const uint8_t *key,
    size_t keyLen,
    const uint8_t *data,
    size_t dataLen,
    uint8_t out[SHA256_DIGEST_SIZE]
) {
    uint8_t keyBlock[64];
    memset(keyBlock, 0, sizeof(keyBlock));

    if (key != nullptr && keyLen > 64) {
        sha256(key, keyLen, keyBlock);
    } else if (key != nullptr && keyLen > 0) {
        memcpy(keyBlock, key, keyLen);
    }

    uint8_t ipad[64];
    uint8_t opad[64];
    for (size_t i = 0; i < 64; ++i) {
        ipad[i] = static_cast<uint8_t>(keyBlock[i] ^ 0x36U);
        opad[i] = static_cast<uint8_t>(keyBlock[i] ^ 0x5cU);
    }

    uint8_t innerDigest[SHA256_DIGEST_SIZE];
    Sha256Ctx inner;
    sha256Init(inner);
    sha256Update(inner, ipad, 64);
    if (data != nullptr && dataLen > 0) {
        sha256Update(inner, data, dataLen);
    }
    sha256Final(inner, innerDigest);

    Sha256Ctx outer;
    sha256Init(outer);
    sha256Update(outer, opad, 64);
    sha256Update(outer, innerDigest, SHA256_DIGEST_SIZE);
    sha256Final(outer, out);

    memset(keyBlock, 0, sizeof(keyBlock));
    memset(ipad, 0, sizeof(ipad));
    memset(opad, 0, sizeof(opad));
    memset(innerDigest, 0, sizeof(innerDigest));
}

bool hexDecode(const char *hexStr, uint8_t *outBuf, size_t maxOutLen, size_t &outLen) {
    outLen = 0;
    if (hexStr == nullptr || outBuf == nullptr) {
        return false;
    }
    size_t slen = strlen(hexStr);
    if (slen == 0 || (slen % 2) != 0 || (slen / 2) > maxOutLen) {
        return false;
    }
    for (size_t i = 0; i < slen; i += 2) {
        int hi = hexCharValue(hexStr[i]);
        int lo = hexCharValue(hexStr[i + 1]);
        if (hi < 0 || lo < 0) {
            return false;
        }
        outBuf[outLen++] = static_cast<uint8_t>((hi << 4) | lo);
    }
    return true;
}

void hexEncodeLower(const uint8_t *bytes, size_t len, char *outHex, size_t outHexSize) {
    if (outHex == nullptr || outHexSize == 0) {
        return;
    }
    static constexpr char kHex[] = "0123456789abcdef";
    size_t pos = 0;
    for (size_t i = 0; i < len && (pos + 2) < outHexSize; ++i) {
        outHex[pos++] = kHex[(bytes[i] >> 4) & 0x0fU];
        outHex[pos++] = kHex[bytes[i] & 0x0fU];
    }
    outHex[pos] = '\0';
}

bool constantTimeEquals(const uint8_t *a, const uint8_t *b, size_t len) {
    uint8_t diff = 0;
    for (size_t i = 0; i < len; ++i) {
        diff |= static_cast<uint8_t>(a[i] ^ b[i]);
    }
    return diff == 0;
}

}  // namespace eggman_crypto
