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
