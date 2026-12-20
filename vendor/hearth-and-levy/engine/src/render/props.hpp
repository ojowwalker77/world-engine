// Small rigid things that lie in the world: stones of a fireplace, logs, whatever someone dropped. Every
// mesh is drawn once with all of its copies, and rays meet them like everything else.
#pragma once
#include "actors/model.hpp"
#include "render/structures.hpp"

namespace iso {

class Props {
 public:
  Props(Device& device, Frames& frames);

  // Puts copies of a mesh where the matrices say, in place of those that were there before. The mesh is
  // known by its model and its number within it.
  void place(std::pair<uint32_t, uint32_t> key, const SkinnedMesh& mesh, std::span<const Matrix> places);
  void draw(Commands& commands, const Buffer& view);

  struct Thing {
    const RayBody* body;
    Matrix place;
  };
  // What rays have to meet. `version` goes up whenever it changes.
  std::vector<Thing> things() const;
  uint32_t version = 0;

 private:
  struct Kind {
    Buffer vertices, indices, transforms;
    uint32_t index_count = 0;
    std::vector<Matrix> places;
    RayBody body;
  };
  Device& device_;
  Frames& frames_;
  Program program_;
  std::map<std::pair<uint32_t, uint32_t>, Kind> kinds_;
};

// Metres along a ray to the nearest triangle of a mesh, or infinity.
double distanceTo(const SkinnedMesh& mesh, const Matrix& place, Vec3 origin, Vec3 direction);

}  // namespace iso
