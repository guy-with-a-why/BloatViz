#include <cstdint>

typedef int32_t (*rust_callback)(const char *out, const char *err);
int32_t register_callback(rust_callback callback);

int run_bloaty(int argc, char* argv[]);
