#include "runtime.h"

#include <string.h>

int rt_subject_valid(const char *s, int wild)
{
    if (!s || !*s)
        return 0;
    const char *tok = s;
    for (const char *p = s;; p++) {
        if (*p == '.' || *p == '\0') {
            size_t n = (size_t)(p - tok);
            if (n == 0)
                return 0;
            if (memchr(tok, '*', n) || memchr(tok, '>', n)) {
                if (!wild || n != 1)
                    return 0;
                if (*tok == '>' && *p != '\0')
                    return 0;
            }
            if (*p == '\0')
                return 1;
            tok = p + 1;
        } else if ((unsigned char)*p <= ' ' || (unsigned char)*p >= 0x7f) {
            return 0;
        }
    }
}

int rt_subject_match(const char *pat, const char *subj)
{
    const char *p = pat, *s = subj;
    for (;;) {
        const char *pe = strchr(p, '.');
        const char *se = strchr(s, '.');
        size_t pn = pe ? (size_t)(pe - p) : strlen(p);
        size_t sn = se ? (size_t)(se - s) : strlen(s);

        if (pn == 1 && *p == '>')
            return 1;
        if (!(pn == 1 && *p == '*') && (pn != sn || memcmp(p, s, pn) != 0))
            return 0;
        if (!pe && !se)
            return 1;
        if (!pe || !se)
            return 0;
        p = pe + 1;
        s = se + 1;
    }
}
