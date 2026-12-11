#ifndef TOWER_UTIL_H
#define TOWER_UTIL_H

#include <stddef.h>
#include <sys/types.h>
#include <time.h>

typedef struct {
    char  *data;
    size_t len;
    size_t cap;
} buf_t;

char *trim(char *s);

#endif
