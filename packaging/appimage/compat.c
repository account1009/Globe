// SPDX-License-Identifier: GPL-3.0-or-later
// Functions of glibc 2.43 that GLib uses, for systems with an older one. See bundle-libs.py.
#include <stddef.h>
#include <stdlib.h>

void free_sized(void* memory, size_t size)
{
    (void)size;
    free(memory);
}

void free_aligned_sized(void* memory, size_t alignment, size_t size)
{
    (void)alignment, (void)size;
    free(memory);
}
