/* manifest_shim.c - the router's app.toml parser, as tower-app calls it.
 *
 * WHY A SHIM AND NOT A PORT. `tower-app check` must refuse exactly what a
 * router refuses, so it links agent-c/src/runtime/apps_manifest.c itself -
 * the file edge-runtime's App host compiles - and calls app_manifest_load,
 * the router's own entry point (it reads the file the way the router does:
 * a regular file, whole, no NUL, at most APP_MANIFEST_MAX bytes). This
 * file only flattens the answer into a struct Rust can declare without
 * knowing app_manifest_t's layout, which apps.h is free to change - the
 * [[config]] and [[uses]] work extends it - and which a Rust copy of it
 * would silently go stale against.
 *
 * BOUNDARY. What a manifest MAY say is the parser's; whether app.wasm is
 * what it describes is the loader's (mod_apps.c load_app), which the
 * command line mirrors in Rust (cli/src/module.rs) because the loader needs
 * WAMR. That mirror is a copy, and module.rs says which checks it carries.
 */
#include "runtime/apps.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Keep in step with Summary in cli/src/manifest.rs. */
typedef struct {
    char name[APP_NAME_MAX + 1];
    char version[APP_VERSION_MAX + 1];
    int  api;
    int  memory_pages;
    int  tick_ms;
    int  nreads;
    int  nconfig;
    int  nwrites;
    int  nequipment;                 /* api 2 */
    int  nuses;                      /* api 2 */
    int  nnet;                       /* api 3: [[network]] */
    int  npub;                       /* api 3: [[publish]] */
    char pub_keys[APP_MAX_PUB][APP_PUB_KEY_MAX + 1];  /* their keys */
} tower_app_summary_t;

/* app.toml at path: 0 with out filled, or -1 with the router's sentence. */
int tower_app_manifest_load(const char *path, char *why, size_t whysz,
                            tower_app_summary_t *out)
{
    app_manifest_t *m = calloc(1, sizeof *m);
    int r;

    memset(out, 0, sizeof *out);
    if (!m) {
        snprintf(why, whysz, "no memory to read %s", path);
        return -1;
    }
    r = app_manifest_load(m, path, why, whysz);
    if (r == 0) {
        snprintf(out->name, sizeof out->name, "%s", m->name);
        snprintf(out->version, sizeof out->version, "%s", m->version);
        out->api = m->api;
        out->memory_pages = m->memory_pages;
        out->tick_ms = m->tick_ms;
        out->nreads = m->nreads;
        out->nconfig = m->nconfig;
        out->nwrites = m->nwrites;
        out->nequipment = m->nequipment;
        out->nuses = m->nuses;
        out->nnet = m->nnet;
        out->npub = m->npub;
        for (int i = 0; i < m->npub && i < APP_MAX_PUB; i++)
            snprintf(out->pub_keys[i], sizeof out->pub_keys[i], "%s",
                     m->pub[i].key);
    }
    free(m);
    return r;
}

/* Whether s is an App name, by the router's rule (app_name_valid). */
int tower_app_name_valid(const char *s)
{
    return app_name_valid(s);
}

/* Whether name is a tag the bus takes: "tag.<name>" a subject by the
 * runtime's own rule (subject.c rt_subject_valid: dot-separated tokens,
 * printable ASCII, no space, no wildcard) within RT_TAG_NAME_MAX. tower-app
 * run publishes its tags file's columns as these (MR !582 review #1). */
int tower_app_tag_name_valid(const char *name)
{
    char subj[RT_TAG_NAME_MAX + 8];
    if (!name || strlen(name) > RT_TAG_NAME_MAX)
        return 0;
    snprintf(subj, sizeof subj, "tag.%s", name);
    return rt_subject_valid(subj, 0);
}

int tower_app_api_version(void)
{
    return APP_API_VERSION;
}
