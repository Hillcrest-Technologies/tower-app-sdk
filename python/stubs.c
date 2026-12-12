/* SPDX-License-Identifier: Apache-2.0 */
/* The WASI calls wasi-libc still reaches from what MicroPython links
 * (stdio, the environment, exit, random), answered inside the module.
 *
 * WHY. A router gives an App no WASI: its App host refuses every import
 * but the host API's (mod_apps.c load_app), and `tower-app check` does the
 * same. Defining the import's symbol here makes the linker use this body
 * instead of importing it, so a Python App imports `tower` alone. None of
 * these is reached by anything an App does: print() goes to the log
 * (tower_py.c), there are no files and no arguments.
 * BOUNDARY: a wasi-libc call that is NOT listed here and is linked in
 * becomes a wasi_snapshot_preview1 import, which `tower-app build` refuses
 * with the import's name - the place to answer it is this file.
 */
#include <stdint.h>

#define WASI_ENOSYS 52
#define STUB(name, ...)                                                 \
    int32_t __imported_wasi_snapshot_preview1_##name(__VA_ARGS__)       \
    {                                                                   \
        return WASI_ENOSYS;                                             \
    }

STUB(args_get, int32_t a, int32_t b)
STUB(args_sizes_get, int32_t a, int32_t b)
STUB(environ_get, int32_t a, int32_t b)
STUB(environ_sizes_get, int32_t a, int32_t b)
STUB(fd_close, int32_t a)
STUB(fd_fdstat_get, int32_t a, int32_t b)
STUB(fd_seek, int32_t a, int64_t b, int32_t c, int32_t d)
STUB(random_get, int32_t a, int32_t b)

/* Whatever reaches stdout this way is dropped, and said to be written. */
int32_t __imported_wasi_snapshot_preview1_fd_write(int32_t fd, int32_t iov,
                                                   int32_t n, int32_t *out)
{
    (void)fd;
    (void)iov;
    (void)n;
    *out = 0;
    return 0;
}

_Noreturn void __imported_wasi_snapshot_preview1_proc_exit(int32_t code)
{
    (void)code;
    __builtin_trap();
}
