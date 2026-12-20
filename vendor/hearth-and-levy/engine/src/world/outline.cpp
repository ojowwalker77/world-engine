#include "world/outline.hpp"

#include <array>
#include <bit>
#include <unordered_map>

namespace iso {

using gpu::RayTriangle;

namespace {

constexpr double alpha_cutoff = 0.43;
constexpr int finest = 6;          // 4096 smaller triangles
constexpr double texels_per_bit = 2.5;  // along an edge

struct Corners {
  std::array<double, 2> uv[3];
};

// --- The order of smaller triangles -----------------------------------------
//
// Hardware counts them along a curve that never leaves the triangle. This finds the middle of one.

uint32_t evenBits(uint32_t x) {
  x &= 0x55555555;
  x = (x | x >> 1) & 0x33333333;
  x = (x | x >> 2) & 0x0f0f0f0f;
  x = (x | x >> 4) & 0x00ff00ff;
  return (x | x >> 8) & 0x0000ffff;
}

uint32_t running(uint32_t x) {
  x ^= x >> 1;
  x ^= x >> 2;
  x ^= x >> 4;
  return x ^ x >> 8;
}

// The shares of the second and third corner in the middle of smaller triangle `index`.
std::array<double, 2> middleOf(uint32_t index, int level) {
  const uint32_t b0 = evenBits(index), b1 = evenBits(index >> 1);
  const uint32_t fx = running(b0), fy = running(b0 & ~b1), t = fy ^ b1;
  const uint32_t mask = (1u << level) - 1;
  uint32_t u = ((fx & ~t) | (b0 & ~t) | (~b0 & ~fx & t)) & mask;
  uint32_t v = (fy ^ b0) & mask;
  const uint32_t w = ((~fx & ~t) | (b0 & ~t) | (~b0 & fx & t)) & mask;
  const bool upright = level == 0 || ((u ^ v ^ w) & 1);
  const double size = 1.0 / (1 << level), third = size / 3;
  if (!upright) return {(u + 1) * size - third, (v + 1) * size - third};
  return {u * size + third, v * size + third};
}

// --- Texels -----------------------------------------------------------------

class Reader {
 public:
  explicit Reader(const Picture& picture) : picture_(picture) {}

  const uint8_t* at(double u, double v) const {
    const auto place = [](double value, uint32_t size) { return uint32_t((value - std::floor(value)) * size) % size; };
    return &picture_.texels[(size_t(place(v, picture_.height)) * picture_.width + place(u, picture_.width)) * 4];
  }
  bool isCut(double u, double v) const { return at(u, v)[3] < 255 * alpha_cutoff; }
  double width() const { return picture_.width; }
  double height() const { return picture_.height; }

 private:
  const Picture& picture_;
};

std::array<double, 2> placeIn(const Corners& corners, double second, double third) {
  const double first = 1 - second - third;
  std::array<double, 2> uv;
  for (size_t i = 0; i < 2; i++) uv[i] = corners.uv[0][i] * first + corners.uv[1][i] * second + corners.uv[2][i] * third;
  return uv;
}

double lengthInTexels(const Corners& corners, const Reader& reader) {
  double most = 0;
  for (int i = 0; i < 3; i++) {
    const auto &a = corners.uv[i], &b = corners.uv[(i + 1) % 3];
    most = std::max(most, std::hypot((a[0] - b[0]) * reader.width(), (a[1] - b[1]) * reader.height()));
  }
  return most;
}

const std::array<float, 256>& linear() {
  static const auto table = [] {
    std::array<float, 256> values;
    for (int i = 0; i < 256; i++) {
      const double x = i / 255.0;
      values[size_t(i)] = float(x <= 0.04045 ? x / 12.92 : std::pow((x + 0.055) / 1.055, 2.4));
    }
    return values;
  }();
  return table;
}

// The mean colour of what is left of a triangle, from points spread evenly over it.
Vec3 meanColour(const Corners& corners, const Reader& reader, double texels) {
  const int samples = std::clamp(int(texels * texels / 8), 4, 64);
  Vec3 sum;
  int count = 0;
  for (int i = 0; i < samples; i++) {
    double s = std::fmod((i + 0.5) * 0.7548776662, 1), t = std::fmod((i + 0.5) * 0.569840291, 1);
    if (s + t > 1) {
      s = 1 - s;
      t = 1 - t;
    }
    const auto [u, v] = placeIn(corners, s, t);
    const uint8_t* texel = reader.at(u, v);
    if (texel[3] < 255 * alpha_cutoff) continue;
    sum = sum + Vec3{linear()[texel[0]], linear()[texel[1]], linear()[texel[2]]};
    count++;
  }
  return count ? sum * (1.0 / count) : Vec3{0.1, 0.1, 0.1};
}

// A direction on two numbers of 16 bits: the sphere unfolded onto a square.
uint32_t packDirection(Vec3 n) {
  const double sum = std::abs(n.x) + std::abs(n.y) + std::abs(n.z);
  double x = n.x / sum, y = n.y / sum;
  if (n.z < 0) {
    const double folded = (1 - std::abs(y)) * (x < 0 ? -1 : 1);
    y = (1 - std::abs(x)) * (y < 0 ? -1 : 1);
    x = folded;
  }
  const auto bits = [](double value) { return uint32_t(uint16_t(int16_t(roundUp(clamp(value, -1, 1) * 32767)))); };
  return bits(x) | bits(y) << 16;
}

// What triangles with the same corners in the picture have in common.
struct Pattern {
  int32_t cut;
  Vec3 colour;
};

Pattern describe(Outline& outline, const Corners& corners, const Reader& reader, bool may_be_cut) {
  const double texels = lengthInTexels(corners, reader);
  Pattern pattern{Outline::solid, meanColour(corners, reader, texels)};
  if (!may_be_cut) return pattern;
  const int level = std::clamp(int(std::ceil(std::log2(std::max(1.0, texels / texels_per_bit)))), 0, finest);
  const uint32_t count = 1u << (2 * level);
  std::vector<uint8_t> bits((count + 7) / 8);
  uint32_t filled = 0;
  for (uint32_t i = 0; i < count; i++) {
    const auto [second, third] = middleOf(i, level);
    const auto [u, v] = placeIn(corners, second, third);
    if (reader.isCut(u, v)) continue;
    bits[i / 8] |= uint8_t(1 << (i % 8));
    filled++;
  }
  if (filled == count) return pattern;
  if (filled == 0) {
    pattern.cut = Outline::open;
    return pattern;
  }
  pattern.cut = int32_t(outline.cuts.size());
  outline.cuts.push_back({uint32_t(outline.bits.size()), uint16_t(level)});
  outline.bits.insert(outline.bits.end(), bits.begin(), bits.end());
  return pattern;
}

using Key = std::array<int32_t, 6>;
struct KeyHash {
  size_t operator()(const Key& key) const {
    size_t hash = 14695981039346656037ull;
    for (const int32_t part : key) hash = (hash ^ uint32_t(part)) * 1099511628211ull;
    return hash;
  }
};

}  // namespace

Outline outlineOf(const std::vector<Part>& parts) {
  Outline outline;
  for (const Part& part : parts) {
    const auto base = uint32_t(outline.positions.size());
    outline.positions.insert(outline.positions.end(), part.positions.begin(), part.positions.end());
    const Reader reader(part.albedo);
    bool is_cut = false;
    for (size_t i = 3; i < part.albedo.texels.size() && !is_cut; i += 4)
      is_cut = part.albedo.texels[i] < 255 * alpha_cutoff;
    std::unordered_map<Key, Pattern, KeyHash> known;
    for (size_t t = 0; t + 2 < part.index.size(); t += 3) {
      const std::array<uint32_t, 3> corner{part.index[t], part.index[t + 1], part.index[t + 2]};
      Corners corners;
      Key key;
      Vec3 tint;
      std::array<Vec3, 3> p;
      for (size_t k = 0; k < 3; k++) {
        const Float2& uv = part.uvs[corner[k]];
        const Float3 &c = part.colours[corner[k]], &at = part.positions[corner[k]];
        corners.uv[k] = {uv.x, uv.y};
        key[k * 2] = int32_t(std::lround(double(uv.x) * 8192));
        key[k * 2 + 1] = int32_t(std::lround(double(uv.y) * 8192));
        tint = tint + Vec3{c.x, c.y, c.z} * (1.0 / 3);
        p[k] = {at.x, at.y, at.z};
      }
      auto found = known.find(key);
      if (found == known.end()) found = known.emplace(key, describe(outline, corners, reader, is_cut)).first;
      const auto& [cut, colour] = found->second;

      const Vec3 a = p[1] - p[0], b = p[2] - p[0];
      Vec3 normal{a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x};
      const double length = std::sqrt(dot(normal, normal));
      normal = length > 0 ? normal * (1 / length) : Vec3{0, 1, 0};
      const auto byte = [](double value) { return uint32_t(255 * std::sqrt(clamp(value)) + 0.5); };
      outline.triangles.push_back({byte(colour.x * tint.x) | byte(colour.y * tint.y) << 8 |
                                       byte(colour.z * tint.z) << 16 | (part.leaf ? 0u : 255u) << 24,
                                   packDirection(normal)});
      outline.cut_of.push_back(cut);
      for (const uint32_t k : corner) outline.index.push_back(base + k);
    }
  }
  return outline;
}

}  // namespace iso
