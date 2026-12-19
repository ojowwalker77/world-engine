// How things fail inside the library: by throwing. The C functions in api.cpp turn that into codes.
#pragma once
#include <format>
#include <stdexcept>
#include <string>

#include "iso/iso.h"

namespace iso {

struct Error : std::runtime_error {
  iso_result code;
  Error(iso_result code, const std::string& text) : std::runtime_error(text), code(code) {}
};

template <typename... Values>
[[noreturn]] void fail(iso_result code, std::format_string<Values...> text, Values&&... values) {
  throw Error(code, std::format(text, std::forward<Values>(values)...));
}

template <typename... Values>
void expect(bool holds, std::format_string<Values...> text, Values&&... values) {
  if (!holds) throw Error(ISO_ERROR_ARGUMENT, std::format(text, std::forward<Values>(values)...));
}

// Where messages go. Set once, when the engine is created.
struct Log {
  iso_log_function function = nullptr;
  void* user = nullptr;

  template <typename... Values>
  void operator()(iso_log_level level, std::format_string<Values...> text, Values&&... values) const {
    if (function) function(user, level, std::format(text, std::forward<Values>(values)...).c_str());
  }
};

}  // namespace iso
