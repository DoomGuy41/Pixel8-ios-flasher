/* The two decoders behind one name each, exported on Windows too (a DLL with one marked function exports only those that are marked). */
#include <stddef.h>
#include <stdint.h>
#include "lzfse.h"
#include "libzbitmap.h"
#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif
EXPORT size_t hk_lzfse(uint8_t *out, size_t room, const uint8_t *in, size_t n, void *scratch) { return lzfse_decode_buffer(out, room, in, n, scratch); }
EXPORT int hk_zbitmap(void *out, size_t room, const void *in, size_t n, size_t *got) { return zbm_decompress(out, room, in, n, got); }
