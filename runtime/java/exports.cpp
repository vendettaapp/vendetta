// The static library looks up its functions by name at runtime. This exports the function that registers them.
extern "C" void loadfunctions();
extern "C" __attribute__((visibility("default"))) void OpenJDKInitialize() { loadfunctions(); }
