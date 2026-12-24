/* What pacstrip.c takes from Linux and OpenSSL, for a build with neither (native/build.py): the SHA digests of a code
 * signature's pages, and on Windows a file mapped into memory. */
#pragma once
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#define SHA384_DIGEST_LENGTH 48

static uint32_t sha_be32(const uint8_t *p) { return (uint32_t)p[0] << 24 | p[1] << 16 | p[2] << 8 | p[3]; }
static uint64_t sha_be64(const uint8_t *p) { return (uint64_t)sha_be32(p) << 32 | sha_be32(p + 4); }
#define ROL32(x, n) ((x) << (n) | (x) >> (32 - (n)))
#define ROR32(x, n) ((x) >> (n) | (x) << (32 - (n)))
#define ROR64(x, n) ((x) >> (n) | (x) << (64 - (n)))

static void
sha1_block(void *state, const uint8_t *p)
{
	uint32_t *h = state, w[80], a = h[0], b = h[1], c = h[2], d = h[3], e = h[4];

	for (int i = 0; i < 80; i++)
		w[i] = i < 16 ? sha_be32(p + 4 * i) : ROL32(w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16], 1);
	for (int i = 0; i < 80; i++) {
		uint32_t f = i < 20 ? ((b & c) | (~b & d)) + 0x5a827999 : i < 40 ? (b ^ c ^ d) + 0x6ed9eba1 :
		    i < 60 ? ((b & c) | (b & d) | (c & d)) + 0x8f1bbcdc : (b ^ c ^ d) + 0xca62c1d6;
		uint32_t t = ROL32(a, 5) + f + e + w[i];

		e = d; d = c; c = ROL32(b, 30); b = a; a = t;
	}
	h[0] += a; h[1] += b; h[2] += c; h[3] += d; h[4] += e;
}

/* (SHA-256's constants are the first 32 bits of SHA-512's first 64) */
static const uint64_t sha_k[80] = {
	0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc, 0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b,
	0xab1c5ed5da6d8118, 0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2, 0x72be5d74f27b896f, 0x80deb1fe3b1696b1,
	0x9bdc06a725c71235, 0xc19bf174cf692694, 0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65, 0x2de92c6f592b0275,
	0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5, 0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4,
	0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70, 0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed,
	0x53380d139d95b3df, 0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b, 0xa2bfe8a14cf10364, 0xa81a664bbc423001,
	0xc24b8b70d0f89791, 0xc76c51a30654be30, 0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8, 0x19a4c116b8d2d0c8,
	0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8, 0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
	0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec, 0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915,
	0xc67178f2e372532b, 0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178, 0x06f067aa72176fba, 0x0a637dc5a2c898a6,
	0x113f9804bef90dae, 0x1b710b35131c471b, 0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c, 0x4cc5d4becb3e42b6,
	0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817 };

#define SHA2_BLOCK(name, word, rounds, load, size, K, S0, S1, s0, s1)						\
static void name(void *state, const uint8_t *p)									\
{														\
	word *h = state, w[rounds], v[8];									\
														\
	memcpy(v, h, sizeof(v));										\
	for (int i = 0; i < rounds; i++) {									\
		if (i < 16) w[i] = load(p + size * i);								\
		else { word x = w[i - 15], y = w[i - 2]; w[i] = w[i - 16] + (s0) + w[i - 7] + (s1); }		\
		word a = v[0], e = v[4];									\
		word t = v[7] + (S1) + ((e & v[5]) ^ (~e & v[6])) + K + w[i];					\
		word u = (S0) + ((a & v[1]) ^ (a & v[2]) ^ (v[1] & v[2]));					\
		memmove(v + 1, v, 7 * sizeof(word));								\
		v[4] += t;											\
		v[0] = t + u;											\
	}													\
	for (int i = 0; i < 8; i++) h[i] += v[i];								\
}
SHA2_BLOCK(sha256_block, uint32_t, 64, sha_be32, 4, (uint32_t)(sha_k[i] >> 32), ROR32(a, 2) ^ ROR32(a, 13) ^ ROR32(a, 22),
    ROR32(e, 6) ^ ROR32(e, 11) ^ ROR32(e, 25), ROR32(x, 7) ^ ROR32(x, 18) ^ x >> 3, ROR32(y, 17) ^ ROR32(y, 19) ^ y >> 10)
SHA2_BLOCK(sha512_block, uint64_t, 80, sha_be64, 8, sha_k[i], ROR64(a, 28) ^ ROR64(a, 34) ^ ROR64(a, 39),
    ROR64(e, 14) ^ ROR64(e, 18) ^ ROR64(e, 41), ROR64(x, 1) ^ ROR64(x, 8) ^ x >> 7, ROR64(y, 19) ^ ROR64(y, 61) ^ y >> 6)

static void
sha_run(void (*block)(void *, const uint8_t *), void *state, size_t bs, const uint8_t *p, size_t n)
{
	uint8_t last[256] = { 0 };
	size_t whole = n / bs * bs, left = n - whole, end = left + 1 + (bs == 128 ? 16 : 8) <= bs ? bs : 2 * bs;

	for (size_t i = 0; i < whole; i += bs)
		block(state, p + i);
	memcpy(last, p + whole, left);
	last[left] = 0x80;
	for (int i = 0; i < 8; i++)
		last[end - 1 - i] = (uint8_t)((uint64_t)n * 8 >> 8 * i);
	for (size_t i = 0; i < end; i += bs)
		block(state, last + i);
}

static void
SHA1(const uint8_t *p, size_t n, uint8_t *out)
{
	uint32_t h[5] = { 0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0 };

	sha_run(sha1_block, h, 64, p, n);
	for (int i = 0; i < 20; i++)
		out[i] = (uint8_t)(h[i / 4] >> (24 - 8 * (i % 4)));
}

static void
SHA256(const uint8_t *p, size_t n, uint8_t *out)
{
	uint32_t h[8] = { 0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19 };

	sha_run(sha256_block, h, 64, p, n);
	for (int i = 0; i < 32; i++)
		out[i] = (uint8_t)(h[i / 4] >> (24 - 8 * (i % 4)));
}

static void
SHA384(const uint8_t *p, size_t n, uint8_t *out)
{
	uint64_t h[8] = { 0xcbbb9d5dc1059ed8, 0x629a292a367cd507, 0x9159015a3070dd17, 0x152fecd8f70e5939, 0x67332667ffc00b31, 0x8eb44a8768581511,
	    0xdb0c2e0d64f98fa7, 0x47b5481dbefa4fa4 };

	sha_run(sha512_block, h, 128, p, n);
	for (int i = 0; i < 48; i++)
		out[i] = (uint8_t)(h[i / 8] >> (56 - 8 * (i % 8)));
}

#ifdef _WIN32
#include <windows.h>
#include <io.h>
#define PROT_READ 1
#define PROT_WRITE 2
#define MAP_SHARED 1
#define MAP_FAILED ((void *)-1)
#define MS_SYNC 0

static void *
mmap(void *at, size_t size, int prot, int flags, int fd, long long off)
{
	HANDLE f = (HANDLE)_get_osfhandle(fd), m = CreateFileMappingW(f, NULL, prot & PROT_WRITE ? PAGE_READWRITE : PAGE_READONLY, 0, 0, NULL);
	void *p = m ? MapViewOfFile(m, prot & PROT_WRITE ? FILE_MAP_ALL_ACCESS : FILE_MAP_READ, 0, 0, size) : NULL;

	(void)at; (void)flags; (void)off;
	if (m)
		CloseHandle(m);
	return p ? p : MAP_FAILED;
}
static int msync(void *p, size_t size, int how) { (void)how; return FlushViewOfFile(p, size) ? 0 : -1; }
static int munmap(void *p, size_t size) { (void)size; return UnmapViewOfFile(p) ? 0 : -1; }
#endif
