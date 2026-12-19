#include "actors/model.hpp"

#include <cstring>

#include "base/error.hpp"
#include "base/json.hpp"

namespace iso {

Matrix operator*(const Matrix& a, const Matrix& b) {
  Matrix out;
  for (int column = 0; column < 16; column += 4)
    for (int row = 0; row < 4; row++) {
      double sum = 0;
      for (int k = 0; k < 4; k++) sum += double(a[k * 4 + row]) * b[column + k];
      out[column + row] = float(sum);
    }
  return out;
}

Matrix compose(const Float3& translation, const Float4& rotation) {
  const double x = rotation.x, y = rotation.y, z = rotation.z, w = rotation.w;
  const double s = 2 / (x * x + y * y + z * z + w * w);
  return {{float(1 - s * (y * y + z * z)), float(s * (x * y + z * w)), float(s * (x * z - y * w)), 0,
           float(s * (x * y - z * w)), float(1 - s * (x * x + z * z)), float(s * (y * z + x * w)), 0,
           float(s * (x * z + y * w)), float(s * (y * z - x * w)), float(1 - s * (x * x + y * y)), 0,
           translation.x, translation.y, translation.z, 1}};
}

// --- Files ------------------------------------------------------------------

namespace {

class File {
 public:
  explicit File(std::span<const std::byte> bytes) : bytes_(bytes) {
    const auto word = [&](size_t at) {
      uint32_t value = 0;
      if (at + 4 <= bytes.size()) std::memcpy(&value, bytes.data() + at, 4);
      return value;
    };
    const uint32_t json_bytes = word(12);
    if (word(0) != 0x46546c67 || 28 + size_t(json_bytes) > bytes.size())
      fail(ISO_ERROR_ARGUMENT, "This is not a .glb file");
    json = Json::parse({reinterpret_cast<const char*>(bytes.data()) + 20, json_bytes});
    binary_ = 28 + json_bytes;
  }

  // All numbers of a list, whatever they are stored as.
  template <typename T>
  std::vector<T> read(const Json& number) const {
    const Json& accessor = json["accessors"][size_t(number.index())];
    const Json& view = json["bufferViews"][size_t(accessor["bufferView"].index())];
    const std::string& type = accessor["type"].text();
    const size_t width = type == "SCALAR" ? 1 : type == "MAT4" ? 16 : size_t(type.back() - '0');
    const size_t count = size_t(accessor["count"].number()) * width;
    const size_t start = binary_ + size_t(view["byteOffset"].number()) + size_t(accessor["byteOffset"].number());
    const int kind = accessor["componentType"].index();
    std::vector<T> out(count);
    const auto copy = [&]<typename From>(From) {
      if (start + count * sizeof(From) > bytes_.size()) fail(ISO_ERROR_ARGUMENT, "The .glb file is cut off");
      for (size_t i = 0; i < count; i++) {
        From value;
        std::memcpy(&value, bytes_.data() + start + i * sizeof(From), sizeof(From));
        out[i] = T(value);
      }
    };
    switch (kind) {
      case 5121: copy(uint8_t{}); break;
      case 5123: copy(uint16_t{}); break;
      case 5125: copy(uint32_t{}); break;
      case 5126: copy(float{}); break;
      default: fail(ISO_ERROR_ARGUMENT, "The .glb file holds numbers of an unknown kind");
    }
    return out;
  }
  bool isFloat(const Json& number) const {
    return json["accessors"][size_t(number.index())]["componentType"].index() == 5126;
  }

  Json json;

 private:
  std::span<const std::byte> bytes_;
  size_t binary_ = 0;
};

// `joint_of` maps the joints of the file to those of the skeleton. It is empty for rigid meshes.
SkinnedMesh readMesh(const File& file, const Json& primitive, const std::vector<int>& joint_of) {
  const Json& attributes = primitive["attributes"];
  const auto positions = file.read<float>(attributes["POSITION"]);
  const auto normals = file.read<float>(attributes["NORMAL"]);
  const auto colours = file.read<float>(attributes["COLOR_0"]);
  const auto joints = joint_of.empty() ? std::vector<uint32_t>() : file.read<uint32_t>(attributes["JOINTS_0"]);
  const auto weights = joint_of.empty() ? std::vector<float>() : file.read<float>(attributes["WEIGHTS_0"]);
  const auto places =
      attributes["TEXCOORD_0"].isNull() ? std::vector<float>() : file.read<float>(attributes["TEXCOORD_0"]);
  const double colour_scale = file.isFloat(attributes["COLOR_0"]) ? 65535 : 1;
  SkinnedMesh mesh;
  mesh.vertices.resize(positions.size() / 3);
  for (size_t i = 0; i < mesh.vertices.size(); i++) {
    SkinnedVertex& vertex = mesh.vertices[i];
    vertex.position = {positions[i * 3], positions[i * 3 + 1], positions[i * 3 + 2]};
    for (size_t k = 0; k < 3; k++) vertex.normal[k] = int8_t(roundUp(double(normals[i * 3 + k]) * 127));
    for (size_t k = 0; k < 4; k++) {
      vertex.colour[k] = uint16_t(colours[i * 4 + k] * colour_scale);
      if (joint_of.empty()) continue;
      vertex.joints[k] = uint8_t(joint_of.at(joints[i * 4 + k]));
      vertex.weights[k] = uint8_t(roundUp(double(weights[i * 4 + k]) * 255));
    }
    if (!places.empty()) vertex.hair = {places[i * 2], 1 - places[i * 2 + 1]};
  }
  mesh.indices = file.read<uint32_t>(primitive["indices"]);
  return mesh;
}

Clip readClip(const File& file, const Json& animation, const Skeleton& skeleton) {
  Clip clip;
  for (const Json& channel : animation["channels"].list()) {
    const Json& target = channel["target"];
    if (target["path"].text() == "scale") continue;
    const Json& sampler = animation["samplers"][size_t(channel["sampler"].index())];
    Clip::Track track;
    track.joint = skeleton.find(file.json["nodes"][size_t(target["node"].index())]["name"].text());
    if (track.joint < 0) continue;
    track.is_rotation = target["path"].text() == "rotation";
    track.times = file.read<float>(sampler["input"]);
    track.values = file.read<float>(sampler["output"]);
    // q and -q represent the same orientation. Keep adjacent keys in the same hemisphere
    // so linear sampling takes the short arc and never passes through a zero quaternion.
    if (track.is_rotation)
      for (size_t i = 4; i < track.values.size(); i += 4) {
        double likeness = 0;
        for (size_t k = 0; k < 4; k++) likeness += double(track.values[i - 4 + k]) * track.values[i + k];
        if (likeness < 0)
          for (size_t k = 0; k < 4; k++) track.values[i + k] = -track.values[i + k];
      }
    clip.seconds = std::max(clip.seconds, double(track.times.back()));
    clip.tracks.push_back(std::move(track));
  }
  return clip;
}

std::shared_ptr<const Skeleton> readSkeleton(const File& file) {
  const Json& skin = file.json["skins"][size_t(0)];
  const auto& joints = skin["joints"].list();
  const auto nodeOf = [&](size_t joint) -> const Json& { return file.json["nodes"][size_t(joints[joint].index())]; };
  std::vector<int> parents(joints.size(), -1);
  for (size_t parent = 0; parent < joints.size(); parent++)
    for (const Json& child : nodeOf(parent)["children"].list())
      for (size_t i = 0; i < joints.size(); i++)
        if (joints[i].index() == child.index()) parents[i] = int(parent);
  std::vector<int> order, place(joints.size(), -1);
  while (order.size() < joints.size()) {
    const size_t before = order.size();
    for (size_t i = 0; i < joints.size(); i++)
      if (place[i] < 0 && (parents[i] < 0 || place[size_t(parents[i])] >= 0)) {
        place[i] = int(order.size());
        order.push_back(int(i));
      }
    if (order.size() == before) fail(ISO_ERROR_ARGUMENT, "The joints of the model form a circle");
  }
  const auto unbind = file.read<float>(skin["inverseBindMatrices"]);
  auto skeleton = std::make_shared<Skeleton>();
  for (const int joint : order) {
    const Json& node = nodeOf(size_t(joint));
    const Json &t = node["translation"], &r = node["rotation"];
    const auto part = [](const Json& list, size_t i, double otherwise) { return float(list[i].number(otherwise)); };
    skeleton->names.push_back(node["name"].text());
    skeleton->parents.push_back(parents[size_t(joint)] < 0 ? -1 : place[size_t(parents[size_t(joint)])]);
    skeleton->translation.push_back({part(t, 0, 0), part(t, 1, 0), part(t, 2, 0)});
    skeleton->rotation.push_back({part(r, 0, 0), part(r, 1, 0), part(r, 2, 0), part(r, 3, 1)});
    std::copy_n(&unbind[size_t(joint) * 16], 16, skeleton->unbind.emplace_back().m.begin());
  }
  for (const Json& animation : file.json["animations"].list())
    skeleton->clips.insert_or_assign(animation["name"].text(), readClip(file, animation, *skeleton));
  return skeleton;
}

}  // namespace

Model readModel(std::span<const std::byte> glb, std::shared_ptr<const Skeleton> skeleton) {
  const File file(glb);
  const Json& skin = file.json["skins"][size_t(0)];
  Model model;
  std::vector<int> joint_of;
  if (!skin.isNull()) {
    model.skeleton = skeleton ? std::move(skeleton) : readSkeleton(file);
    for (const Json& joint : skin["joints"].list())
      joint_of.push_back(model.skeleton->find(file.json["nodes"][size_t(joint.index())]["name"].text()));
  }
  for (const Json& node : file.json["nodes"].list()) {
    if (node["mesh"].isNull()) continue;
    const Json& mesh = file.json["meshes"][size_t(node["mesh"].index())];
    model.meshes.push_back(readMesh(file, mesh["primitives"][size_t(0)], joint_of));
    model.meshes.back().name = node["name"].text();
  }
  return model;
}

// --- Skeleton ---------------------------------------------------------------

int Skeleton::find(std::string_view name) const {
  const auto found = std::ranges::find(names, name);
  return found == names.end() ? -1 : int(found - names.begin());
}

Sizes Skeleton::sizesFor(const iso_build& build) const {
  struct Kind {
    std::vector<std::string_view> names;
    float length, width;
  };
  const Kind kinds[] = {
      {{"hips", "spine", "chest"}, build.torso, build.girth},
      {{"shoulder"}, build.shoulders, build.torso},
      {{"upperarm", "forearm"}, build.arms, build.limbs},
      {{"hand", "fingers", "tips"}, build.arms, build.arms},
      {{"neck"}, build.torso, build.limbs},
      {{"head"}, build.head, build.head},
      {{"thigh", "shin"}, build.legs, build.limbs},
      {{"foot", "toe"}, build.legs, build.legs},
  };
  Sizes sizes;
  for (const std::string& name : names) {
    const Kind* found = nullptr;
    for (const Kind& kind : kinds)
      if (!found && std::ranges::any_of(kind.names, [&](auto start) { return name.starts_with(start); })) found = &kind;
    sizes.length.push_back(found ? found->length : 1);
    sizes.width.push_back(found ? found->width : 1);
  }
  const int thigh = find("thigh.L");
  sizes.legs = build.legs;
  // Thighs hang from the hips, which belong to the torso.
  sizes.lift = (double(build.legs) - build.torso) * (thigh < 0 ? 0 : translation[size_t(thigh)].y);
  return sizes;
}

// Moves the values of one joint toward what a track says at a time.
static void mixTrack(float* target, const Clip::Track& track, double time, double share) {
  const auto& [joint, is_rotation, times, values] = track;
  size_t low = 0, high = times.size() - 1;
  while (high - low > 1) {
    const size_t middle = (low + high) / 2;
    (times[middle] <= time ? low : high) = middle;
  }
  const double between = high > low ? clamp((time - times[low]) / (double(times[high]) - times[low])) : 0;
  const size_t width = is_rotation ? 4 : 3;
  float sampled[4] = {};
  double likeness = 0;
  for (size_t k = 0; k < width; k++) {
    sampled[k] = float(values[low * width + k] * (1 - between) + values[high * width + k] * between);
    likeness += double(target[k]) * sampled[k];
  }
  // A rotation and its negative mean the same, so the nearer one is taken.
  const double sign = is_rotation && likeness < 0 ? -1 : 1;
  for (size_t k = 0; k < width; k++) target[k] = float(target[k] + (sampled[k] * sign - target[k]) * share);
}

std::vector<Matrix> poseJoints(const Skeleton& skeleton, std::span<const Layer> layers, const Matrix& place,
                               const Sizes& sizes) {
  auto translation = skeleton.translation;
  auto rotation = skeleton.rotation;
  double total = 0;
  for (const auto& [clip, phase, weight] : layers) {
    if (weight < 0.001) continue;
    total += weight;
    // The first layer replaces the rest pose, later ones are mixed in by their share.
    for (const Clip::Track& track : clip->tracks)
      mixTrack(track.is_rotation ? &rotation[size_t(track.joint)].x : &translation[size_t(track.joint)].x, track,
               (phase - std::floor(phase)) * clip->seconds, weight / total);
  }
  std::vector<Matrix> world(skeleton.names.size());
  for (size_t i = 0; i < world.size(); i++) {
    const int parent = skeleton.parents[i];
    // A joint sits where the bone before it ends. The root stands as high as the legs are long.
    const double wide = parent < 0 ? 1 : sizes.width[size_t(parent)];
    const double length = parent < 0 ? sizes.legs : sizes.length[size_t(parent)];
    Float3& t = translation[i];
    t = {float(t.x * wide), float(t.y * length + (parent < 0 ? sizes.lift : 0)), float(t.z * wide)};
    world[i] = (parent < 0 ? place : world[size_t(parent)]) * compose(t, rotation[i]);
  }
  return world;
}

void skinJoints(const Skeleton& skeleton, std::span<const Matrix> world, const Sizes& sizes, std::span<Matrix> out) {
  for (size_t i = 0; i < world.size() && i < out.size(); i++) {
    // Makes the bone longer and wider. Children were placed before this, so they do not inherit it.
    Matrix bone = world[i];
    for (size_t k = 0; k < 3; k++) {
      bone[k] *= sizes.width[i];
      bone[4 + k] *= sizes.length[i];
      bone[8 + k] *= sizes.width[i];
    }
    out[i] = bone * skeleton.unbind[i];
  }
}

}  // namespace iso
