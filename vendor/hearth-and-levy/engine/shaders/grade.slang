// AgX by Troy Sobotka, polynomial fit by Benjamin Wrensch. Keeps sunlit leaves from turning neon.
float3 agx(float3 colour) {
  let inset = float3x3(
    0.842479062253094, 0.0423282422610123, 0.0423756549057051,
    0.0784335999999992, 0.878468636469772, 0.0784336,
    0.0792237451477643, 0.0791661274605434, 0.879142973793104
  );
  let outset = float3x3(
    1.19687900512017, -0.0528968517574562, -0.0529716355144438,
    -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
    -0.0990297440797205, -0.0989611768448433, 1.15107367264116
  );
  let x = clamp((log2(max(mul(colour, inset), float3(1e-10))) + 12.47393) / 16.5, float3(0.0), float3(1.0));
  let x2 = x * x;
  let x4 = x2 * x2;
  var y = 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
  // A little contrast and saturation.
  y = pow(max(y, float3(0.0)), float3(1.2));
  y = lerp(float3(luminance(y)), y, 1.08);
  return clamp(mul(y, outset), float3(0.0), float3(1.0));
}
