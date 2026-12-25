/* dictz as a C library. Build: cargo build --release --manifest-path dictz-rs/capi/Cargo.toml
 *
 *   dictz *d = dictz_open(NULL);                       // the dictionaries of this user
 *   char *json = dictz_get(d, "/api/lookup?q=apple");  // see dictz/core/serve.py for the addresses
 *   puts(json); dictz_free(json);
 *   dictz_close(d);
 *
 * Text is UTF-8. A handle may be used from several threads (one call at a time
 * is answered). License: GPL-3.0-or-later. */
#ifndef DICTZ_H
#define DICTZ_H
#ifdef __cplusplus
extern "C" {
#endif

typedef struct dictz dictz;

/* Open the dictionary list of a data folder (NULL = the one dictz uses). NULL when it cannot be opened. */
dictz *dictz_open(const char *data_dir);
/* Add a dictionary file; its name in the list, or NULL. Free it with dictz_free. */
char *dictz_add(dictz *d, const char *file);
/* The JSON answer of "/api/lookup?q=…", "/api/suggest?q=…", "/api/search?q=…" or "/api/dicts"
 * (q percent-encoded); NULL for another address. Free it with dictz_free. */
char *dictz_get(dictz *d, const char *address);
void dictz_free(char *text);
void dictz_close(dictz *d);
/* "0.4.3"; not to be freed. */
const char *dictz_version(void);

#ifdef __cplusplus
}
#endif
#endif
