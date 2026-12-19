// Finds out which kind of small plant a species is, as `growBase` in grow.js does.
#include "plants/kinds.hpp"

namespace treegen {

Plant growPatch(const Recipe& recipe) {
  const std::string_view kind = plantKind(recipe.species);
  if (kind == "flower") return growFlower(recipe);
  if (kind == "grass") return growGrass(recipe);
  if (kind == "crop") return growCrop(recipe);
  return growFern(recipe);
}

}  // namespace treegen
