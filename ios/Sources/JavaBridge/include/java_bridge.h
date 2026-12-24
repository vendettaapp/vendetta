#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Who hears what `vendetta.WebPages` wants from the app's web pages, as JSON, on any thread. Set it before starting.
void java_listen(void (*heard)(const char *message));

/// Starts Java and `vendetta.Host`, on a thread with a large stack, and only one at a time.
/// Returns null, or what went wrong, to be freed by the caller. It can be tried again then, and goes on where it stopped.
char *java_start(const char *const *options, int count, const char *folder);

/// Asks `vendetta.Host.call`, from any thread, once `java_start` returned null. The bytes are the answer, or JSON about a failure when `failed` is set.
/// Null means that Java itself broke. To be freed by the caller.
uint8_t *java_call(const char *request, const char *passes, size_t *length, bool *failed);

#ifdef __cplusplus
}
#endif
