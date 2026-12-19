// Reads JSON, as far as model files need it.
#pragma once
#include <map>
#include <string>
#include <string_view>
#include <vector>

namespace iso {

class Json {
 public:
  static Json parse(std::string_view text);

  bool isNull() const { return kind_ == Kind::null; }
  double number(double otherwise = 0) const { return kind_ == Kind::number ? number_ : otherwise; }
  int index(int otherwise = -1) const { return int(number(otherwise)); }
  const std::string& text() const { return text_; }
  const std::vector<Json>& list() const { return list_; }
  // Missing members are null, and so are those of anything that is not an object.
  const Json& operator[](std::string_view name) const;
  const Json& operator[](size_t i) const;

 private:
  enum class Kind { null, truth, number, text, list, object };
  struct Reader;
  Kind kind_ = Kind::null;
  double number_ = 0;
  std::string text_;
  std::vector<Json> list_;
  std::map<std::string, Json, std::less<>> members_;
};

}  // namespace iso
