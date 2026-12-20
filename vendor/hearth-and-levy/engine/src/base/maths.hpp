// The little maths that everything shares. Places in the world are doubles, so that nothing shakes far
// from the middle of the map. What goes to the graphics card is float.
#pragma once
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <numbers>

namespace iso {

inline constexpr double pi = std::numbers::pi;

struct Vec3 {
  double x = 0, y = 0, z = 0;
  constexpr double operator[](int axis) const { return axis == 0 ? x : axis == 1 ? y : z; }
  constexpr double& operator[](int axis) { return axis == 0 ? x : axis == 1 ? y : z; }
  friend constexpr Vec3 operator+(Vec3 a, Vec3 b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
  friend constexpr Vec3 operator-(Vec3 a, Vec3 b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
  friend constexpr Vec3 operator*(Vec3 a, double s) { return {a.x * s, a.y * s, a.z * s}; }
};

constexpr double dot(Vec3 a, Vec3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }

struct Float2 { float x = 0, y = 0; };
struct Float3 { float x = 0, y = 0, z = 0; };
struct Float4 { float x = 0, y = 0, z = 0, w = 0; };
struct Int2 { int32_t x = 0, y = 0; friend bool operator==(const Int2&, const Int2&) = default; };

inline Float4 pack(Vec3 v, double w = 0) { return {float(v.x), float(v.y), float(v.z), float(w)}; }

constexpr double clamp(double value, double low = 0, double high = 1) { return std::min(high, std::max(low, value)); }
constexpr double mix(double from, double to, double t) { return from + (to - from) * t; }
constexpr double smooth(double low, double high, double value) {
  const double t = clamp((value - low) / (high - low));
  return t * t * (3 - 2 * t);
}

// Rounds halves up, as JavaScript does. The camera relies on it.
inline double roundUp(double value) { return std::floor(value + 0.5); }

// The rest of a division that is never negative.
constexpr int wrap(int value, int size) { return ((value % size) + size) % size; }

template <typename T>
constexpr T alignUp(T value, T step) { return (value + step - 1) / step * step; }

}  // namespace iso
