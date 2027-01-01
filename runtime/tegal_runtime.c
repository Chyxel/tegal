/*
 * Minimal native runtime for the initial Tegal code-generation subset.
 *
 * The Tegal compiler emits calls to these C-ABI helper functions for the
 * System.out.print/System.out.println builtins. Strings are null-terminated
 * UTF-8 byte sequences. Floating-point values use C printf "%g" formatting in
 * this initial subset; a full standard-library formatting contract is still
 * open (see docs/DECISIONS.md and ADR 0005).
 *
 * Every exported Tegal entry point calls tegal_runtime_init before running
 * Tegal code. On Windows this switches standard output to binary mode so that
 * println always writes a single '\n' byte and program output is identical on
 * every platform.
 */
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

void tegal_runtime_init(void) {
#ifdef _WIN32
    _setmode(_fileno(stdout), _O_BINARY);
#endif
}

/*
 * Phase 4 heap allocation boundary for `new`. The block is zero-initialized
 * and never implicitly freed or reference-counted; Phase 5 owns ownership,
 * borrowing, and deterministic destruction (ADR 0011). Allocation failure is
 * reported on stderr and terminates the process instead of returning null.
 */
void *tegal_alloc(int64_t size) {
    if (size <= 0) {
        fputs("tegal runtime error: invalid object size\n", stderr);
        exit(1);
    }
    void *memory = calloc(1, (size_t)size);
    if (memory == NULL) {
        fputs("tegal runtime error: out of memory\n", stderr);
        exit(1);
    }
    return memory;
}

/*
 * Deterministic deallocation boundary for explicit non-escaping `heap`
 * allocations. Escape analysis emits calls to this helper before every
 * `return` of a function whose entry block allocated the object and whose
 * reference never escapes (ADR 0016). Heap blocks that escape or come from
 * automatic heap placement are never freed, and there is still no GC,
 * reference counting, or user-defined destructor protocol.
 */
void tegal_free(void *reference) {
    free(reference);
}

/*
 * Explicit `shared`/`weak` ownership boundary (ADR 0021).
 *
 * Only bindings declared `shared` or `weak` in source use these helpers;
 * ordinary objects are never reference-counted. Counts are plain non-atomic
 * integers because this subset has no threads, and sharing a `shared` binding
 * across threads is rejected by the type checker. A shared allocation is a
 * single zero-initialized block laid out as
 *
 *     [int64 strong count][int64 weak count][payload...]
 *
 * where the payload starts with the same 8-byte runtime type-id header as a
 * regular heap object, so field layout and generated access code are
 * unchanged. The returned reference points at the payload; release helpers
 * recover the header by subtracting its size. The strong count starts at one.
 * When it reaches zero the payload is unreachable through `weak` upgrades but
 * its memory stays valid until the last weak handle is released, because weak
 * handles keep the whole block alive. Strong cycles are not collected and
 * leak (documented limitation).
 */
typedef struct TegalSharedBlock {
    int64_t strong;
    int64_t weak;
} TegalSharedBlock;

static TegalSharedBlock *tegal_shared_header(void *reference) {
    return ((TegalSharedBlock *)reference) - 1;
}

void *tegal_shared_new(int64_t size, int64_t type_id) {
    if (size < 8 || (uint64_t)size > (uint64_t)(SIZE_MAX - sizeof(TegalSharedBlock))) {
        fputs("tegal runtime error: invalid shared object size\n", stderr);
        exit(1);
    }
    TegalSharedBlock *block = calloc(1, sizeof(TegalSharedBlock) + (size_t)size);
    if (block == NULL) {
        fputs("tegal runtime error: out of memory\n", stderr);
        exit(1);
    }
    block->strong = 1;
    block->weak = 0;
    unsigned char *payload = (unsigned char *)(block + 1);
    memcpy(payload, &type_id, sizeof(type_id));
    return payload;
}

void *tegal_shared_retain(void *reference) {
    if (reference == NULL) {
        return NULL;
    }
    TegalSharedBlock *block = tegal_shared_header(reference);
    if (block->strong <= 0) {
        fputs("tegal runtime error: retain of released shared reference\n", stderr);
        exit(1);
    }
    block->strong += 1;
    return reference;
}

void tegal_shared_release(void *reference) {
    if (reference == NULL) {
        return;
    }
    TegalSharedBlock *block = tegal_shared_header(reference);
    if (block->strong <= 0) {
        fputs("tegal runtime error: release of released shared reference\n", stderr);
        exit(1);
    }
    block->strong -= 1;
    if (block->strong == 0 && block->weak == 0) {
        free(block);
    }
}

void *tegal_weak_new(void *reference) {
    if (reference == NULL) {
        return NULL;
    }
    TegalSharedBlock *block = tegal_shared_header(reference);
    if (block->strong <= 0) {
        fputs("tegal runtime error: weak reference to released shared object\n", stderr);
        exit(1);
    }
    block->weak += 1;
    return reference;
}

void tegal_weak_release(void *reference) {
    if (reference == NULL) {
        return;
    }
    TegalSharedBlock *block = tegal_shared_header(reference);
    if (block->weak <= 0) {
        fputs("tegal runtime error: release of released weak reference\n", stderr);
        exit(1);
    }
    block->weak -= 1;
    if (block->weak == 0 && block->strong == 0) {
        free(block);
    }
}

void *tegal_weak_upgrade(void *reference) {
    if (reference == NULL) {
        return NULL;
    }
    TegalSharedBlock *block = tegal_shared_header(reference);
    if (block->strong <= 0) {
        return NULL;
    }
    block->strong += 1;
    return reference;
}

/* Receiver null check emitted before field accesses and instance calls. */
void tegal_null_check(const void *reference) {
    if (reference == NULL) {
        fputs("tegal runtime error: null reference\n", stderr);
        exit(1);
    }
}

void tegal_print_newline(void) {
    fputc('\n', stdout);
}

void tegal_print_bool(int32_t value) {
    fputs(value ? "true" : "false", stdout);
}

void tegal_print_char(uint32_t value) {
    if (value <= 0x7Fu) {
        fputc((int)value, stdout);
    } else if (value <= 0x7FFu) {
        fputc((int)(0xC0u | (value >> 6)), stdout);
        fputc((int)(0x80u | (value & 0x3Fu)), stdout);
    } else if (value <= 0xFFFFu) {
        fputc((int)(0xE0u | (value >> 12)), stdout);
        fputc((int)(0x80u | ((value >> 6) & 0x3Fu)), stdout);
        fputc((int)(0x80u | (value & 0x3Fu)), stdout);
    } else if (value <= 0x10FFFFu) {
        fputc((int)(0xF0u | (value >> 18)), stdout);
        fputc((int)(0x80u | ((value >> 12) & 0x3Fu)), stdout);
        fputc((int)(0x80u | ((value >> 6) & 0x3Fu)), stdout);
        fputc((int)(0x80u | (value & 0x3Fu)), stdout);
    } else {
        fputc('?', stdout);
    }
}

void tegal_print_i64(int64_t value) {
    printf("%" PRId64, value);
}

void tegal_print_u64(uint64_t value) {
    printf("%" PRIu64, value);
}

void tegal_print_f32(float value) {
    printf("%g", (double)value);
}

void tegal_print_f64(double value) {
    printf("%g", value);
}

void tegal_print_str(const char *value) {
    fputs(value != NULL ? value : "null", stdout);
}
