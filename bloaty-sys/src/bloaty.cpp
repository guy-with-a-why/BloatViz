#include <string>
#include <iostream>
#include <ostream>
#include <sstream>

#include "bloaty.h"
#include "bloaty.pb.h"

typedef int32_t (*rust_callback)(const char *out, const char *err);
rust_callback cb;

int32_t register_callback(rust_callback callback) {
    cb = callback;
    return 0;
}

int run_bloaty(int argc, char* argv[]) {
    // Return value of 4 is callback lock failed
    // Return value of 5 is callback string is null

    std::ostringstream out_string_stream;
    std::ostringstream err_string_stream;

    bloaty::Options options;
    bloaty::OutputOptions output_options;
    std::string error;
    if (!bloaty::ParseOptions(false, &argc, &argv, &options, &output_options,
                        &error)) {
        if (!error.empty()) {
            err_string_stream << "bloaty: " << error.c_str() << std::endl;
            std::string out = out_string_stream.str();
            std::string err = err_string_stream.str();
            int32_t r = cb(out.c_str(), err.c_str());
            if (r != 0) {
                return r + 3;
            }
            return 1;
        } else {
            std::string out = out_string_stream.str();
            std::string err = err_string_stream.str();
            int32_t r = cb(out.c_str(), err.c_str());
            if (r != 0) {
                return r + 3;
            }
            return 2; // --help or similar.
        }
    }

    bloaty::RollupOutput output;
    bloaty::MmapInputFileFactory mmap_factory;
    if (!bloaty::BloatyMain(options, mmap_factory, &output, &error)) {
        if (!error.empty()) {
            err_string_stream << "bloaty: " << error.c_str() << std::endl;
        }
        std::string out = out_string_stream.str();
        std::string err = err_string_stream.str();
        int32_t r = cb(out.c_str(), err.c_str());
        if (r != 0) {
            return r + 3;
        }
        return 3;
    }

    if (!options.dump_raw_map()) {
        output.Print(output_options, &out_string_stream);
    }

    std::string out = out_string_stream.str();
    std::string err = err_string_stream.str();
    int32_t r = cb(out.c_str(), err.c_str());
    if (r != 0) {
        return r + 3;
    }
    return 0;
}
