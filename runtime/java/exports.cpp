// The archive's functions are found by name at run time, and this registers them.
extern "C" void loadfunctions();
extern "C" __attribute__((visibility("default"))) void OpenJDKInitialize() { loadfunctions(); }
