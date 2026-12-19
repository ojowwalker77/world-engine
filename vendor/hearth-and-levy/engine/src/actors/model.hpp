// Reads skinned models from .glb files and poses their skeletons. Knows nothing of drawing.
#pragma once
#include <array>
#include <cstddef>
#include <map>
#include <memory>
#include <span>
#include <string>
#include <vector>

#include "base/maths.hpp"
#include "iso/iso.h"

namespace iso {

// Four columns. A point p goes to x * columns[0] + y * columns[1] + z * columns[2] + columns[3].
struct Matrix {
  std::array<float, 16> m{1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
  float operator[](size_t i) const { return m[i]; }
  float& operator[](size_t i) { return m[i]; }
  Vec3 place() const { return {m[12], m[13], m[14]}; }
};

Matrix operator*(const Matrix& a, const Matrix& b);
// From a translation and a rotation, which need not have length one.
Matrix compose(const Float3& translation, const Float4& rotation);

struct SkinnedVertex {
  Float3 position;
  std::array<int8_t, 4> normal{};
  std::array<uint16_t, 4> colour{};  // roughness in alpha
  Float2 hair;                       // across the card in hairs, then root to tip
  std::array<uint8_t, 4> joints{}, weights{};
};
static_assert(sizeof(SkinnedVertex) == 40);

struct SkinnedMesh {
  std::string name;
  std::vector<SkinnedVertex> vertices;
  std::vector<uint32_t> indices;
};

struct Clip {
  struct Track {
    int joint;
    bool is_rotation;
    std::vector<float> times, values;
  };
  double seconds = 0;
  std::vector<Track> tracks;
};

// A length and a width for every bone, all relative to the model.
struct Sizes {
  std::vector<float> length, width;
  double legs = 1, lift = 0;
};

struct Skeleton {
  std::vector<std::string> names;
  std::vector<int> parents;  // come before their children, so one pass poses everything
  std::vector<Float3> translation;
  std::vector<Float4> rotation;
  std::vector<Matrix> unbind;
  std::map<std::string, Clip, std::less<>> clips;

  int find(std::string_view name) const;  // or -1
  // Feet stay on the ground, because the hips rise and sink with the length of the legs.
  Sizes sizesFor(const iso_build& build) const;
};

struct Layer {
  const Clip* clip;
  double phase, weight;
};

// Blends clips into joints. `place` is the matrix that puts the model into the world.
std::vector<Matrix> poseJoints(const Skeleton& skeleton, std::span<const Layer> layers, const Matrix& place,
                               const Sizes& sizes);
// What the graphics card moves vertices with.
void skinJoints(const Skeleton& skeleton, std::span<const Matrix> world, const Sizes& sizes, std::span<Matrix> out);

struct Model {
  std::shared_ptr<const Skeleton> skeleton;
  std::vector<SkinnedMesh> meshes;
};

// Clothes share the skeleton of their wearer. Without one, the file has to bring its own, or its meshes
// are rigid.
Model readModel(std::span<const std::byte> glb, std::shared_ptr<const Skeleton> skeleton);

}  // namespace iso
