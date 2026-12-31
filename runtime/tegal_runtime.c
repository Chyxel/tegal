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

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

void tegal_runtime_init(void) {
#ifdef _WIN32
    _setmode(_fileno(stdout), _O_BINARY);
#endif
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
