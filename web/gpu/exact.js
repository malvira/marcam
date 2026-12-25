// The playback's stock drawn exact (Mar: "there cant be visual artifacts as that defeats the
// point of the sim"): each pixel's ray meets the bar minus the tool's swept volumes, worked out
// in the fragment shader (WebGL2, in three.js's own material: lit and depth-tested as the rest
// of the scene). No mesh, so no grid to show at any zoom: op boundaries and normals are the
// tools' own.
//
// The engine (simExact, see crates/marcam-core/src/exact.rs: the same algorithm, its
// reference) sends the pieces (a tool moved straight with its axis held, or turning with A),
// and a bounding volume hierarchy over their tools' stretches. A ray: from where it enters the
// bar, while its point is in a piece played before the playback's place (the hierarchy's
// nodes hold the first segment under them: the place is a cutoff), on to where that piece's
// volume ends along it (the furthest of those). Where it stops is the surface, the bar's own
// or the exit of the piece that cut it there: that tool's normal, its operation's colour.

import { overcut } from "../colors.js";
import { CpuTail, snapView, tailOpts } from "./exacttail.js";

const W = 2048; // data textures' width (texels)

/** The part's hierarchy's skip links (exPartSkip): for each node (8 floats: its box's low corner and
 *  first child or triangle, its high corner and triangle count, 0 for two children at first and
 *  first + 1), the node after its subtree in the walk's order, its second child's subtree before its
 *  first's (as the stack the walks had took them); -1 after the last. One texel a node, in x. */
export function partSkips(nodes) {
  const n = Math.floor(nodes.length / 8);
  const out = new Float32Array(Math.max(1, n) * 4).fill(-1);
  // (from the root down: a node's children's skips from its own)
  const stack = n > 0 ? [0] : [];
  while (stack.length) {
    const i = stack.pop();
    const first = nodes[8 * i + 3];
    // (a leaf; or no part, its one node all zeros: its children are always after it)
    if (nodes[8 * i + 7] !== 0 || !(first > i) || first + 1 >= n) continue;
    out[4 * (first + 1)] = first;
    out[4 * first] = out[4 * i];
    stack.push(first, first + 1);
  }
  return out;
}

/** A typed array's floats into an RGBA float texture `W` wide (`per` texels an item). */
function dataTexture(THREE, floats) {
  const texels = Math.max(1, Math.ceil(floats.length / 4));
  const h = Math.max(1, Math.ceil(texels / W));
  const data = new Float32Array(W * h * 4);
  data.set(floats);
  const t = new THREE.DataTexture(data, W, h, THREE.RGBAFormat, THREE.FloatType);
  t.minFilter = t.magFilter = THREE.NearestFilter;
  t.generateMipmaps = false;
  t.needsUpdate = true;
  return t;
}

const floats = (x) => {
  if (x instanceof Float32Array) return x;
  if (x instanceof Uint8Array) return new Float32Array(x.buffer, x.byteOffset, x.byteLength / 4);
  const b = Uint8Array.from(atob(x), (c) => c.charCodeAt(0));
  return new Float32Array(b.buffer);
};

// The ray cast (GLSL ES 3.0). Mirrors marcam::exact (span, span_at, Scene::cast).
export const CAST = /* glsl */ `
uniform highp sampler2D exPieces;
uniform highp sampler2D exNodes;
uniform highp sampler2D exPrims;
uniform highp sampler2D exOps;
// (the cells of the bar known empty: each the first segment one pose of whose tool holds all of it)
uniform highp sampler3D exGrid;
uniform vec3 exGridLo;
uniform float exGridH;
uniform int exGridOn;
uniform vec4 exTools[32];
// (the stock before any cut: inside every plane (n . p <= w) and, its radius above 0, a cylinder)
uniform vec4 exPlanes[32];
uniform int exPlaneCount;
uniform vec4 exRound;
uniform vec3 exRoundAxis;
uniform vec3 exMid;
// (what the turning pieces of a setup before are turned and moved by; the first: nothing)
uniform mat4 exFrames[8];
// (a vise's block: material left only where the part is under it)
uniform int exLeftUnder;
uniform float exCut;
uniform float exOpCount;
uniform mat4 exMVP;
uniform mat4 exMV;
uniform vec3 exCam;
uniform vec4 exViewport;
uniform int exMaxSteps;
// (the most work a ray may do in one draw, in poses of a tool tried and nodes of a tree looked at;
// 0: no end. A draw takes as long as its slowest rays, and one past the driver's two seconds resets
// the GPU: a ray that would do more stops at the start of the step it was in, its pixel marked (w 3)
// and its march kept (exStopped), and is resumed from there by later draws (exResume))
uniform float exWorkMax;
// (1: each ray resumed from where it stopped, mid-walk: its t, normal and the piece it is on
// (exResumeNrm: n, t), its step and the walk's state (exResumeState: piece, step, 4 + its colour
// piece in the colour pass, else moved + 2 seeded), and where the walk was (exResumePos: the next
// node, the leaf's pieces from lk to lend). The march goes on exactly as one never stopped would)
uniform int exResume;
uniform highp sampler2D exResumeNrm;
uniform highp sampler2D exResumeState;
uniform highp sampler2D exResumePos;
bool exStopped = false;
vec4 exStateC;
// (counted without a branch where the work is done, poses in exHolds and exStretch; looked at only in
// the main loop, a node and a piece at a time: each check is code the driver compiles, a second
// more of it at load with one in every loop)
float exWork = 0.0;
float exWorkEnd = 1e30;
bool exOver = false;
// (1: loop bounds the compiler cannot know, so it does not unroll them)
uniform int exLoop;
// (material left: the stock coloured by its distance to the part, as left3d measures it)
uniform int exLeftMode;
uniform int exNoFill;
// (the material-left colour bar's extents, mm: the ramp from lo to hi)
uniform float exLeftLo;
uniform float exLeftHi;
uniform float exLeftR;
// (the overcut, mm: stock this far inside the part drawn fuchsia; colors.js overcut.mm)
uniform float exOvercut;
uniform highp sampler2D exPartNodes;
uniform highp sampler2D exPartTris;
// (each node's skip link, x: the node after its subtree in the walk's order, -1 the end: the
// part's walks with no stack, the same nodes in the same order; an array indexed by a variable
// took FXC seconds at load)
uniform highp sampler2D exPartSkip;
uniform vec2 exPartX;
uniform float exPartSign;
uniform int exPartCount;
// (the view moving: the samples of the frame before, splatted into this one; a pixel that has
// one, not on an edge, not this frame's share to cast afresh, takes it)
uniform vec3 exRayF;
uniform vec3 exRayX;
uniform vec3 exRayY;
uniform float exNear;
// (1: an orthographic view, its rays parallel, each from its own point across the view)
uniform float exOrtho;
uniform int exReuse;
// (the view the same: the near plane's cap moved with the camera, its points valid now)
uniform int exIdentity;
// (the pixels, x0 y0 to x1 y1, left empty: what a copy is cast again in)
uniform vec4 exSkip;
uniform int exFrame;
uniform highp sampler2D exReuseColor;
uniform highp sampler2D exReuseDepth;
uniform highp sampler2D exReusePos;
// (the box of what the moves played since the samples were cast cut: a sample in it cast again)
uniform vec3 exDirtyLo;
uniform vec3 exDirtyHi;
#ifdef EX_BAKE
uniform highp sampler2D exBakeOrg;
uniform highp sampler2D exBakeDir;
uniform float exBakeReach;
// (1: the look for the operation that cut at the ray's end, a walk of the tree as long as the one that found the
// end, only for a ray that ends inside the part by more than the overcut's tolerance: the one thing the bake
// wants the operation for, whether such a cut was intended. The ray is then kept as one stopped, and its look
// made by the next resumed draw: see the end of exactCast)
uniform int exBakeLate;
#endif
bool exReused;
// (the hit point in the stock's own frame, w 1: kept with each sample, so a sample moved into
// the next frame is moved by the very point it saw, never re-derived from a pixel's centre)
vec4 exPosV;
layout(location = 1) out highp vec4 exPosOut;
// (and its normal, in the stock's frame, with its colour before lighting packed in w: a moved
// sample lit again for the view it is in, not kept as lit for the one it was cast in)
vec4 exNrmV;
layout(location = 2) out highp vec4 exNrmOut;
vec3 exReuseCol;

vec3 exNormalView;
vec3 exColor;
vec3 exViewPos;
float exDepth;
float exSteps;

// (for tests: the operation seen, 0 the bar's own; the ray's t from the camera)
float exOp;
float exT;

const float EX_INF = 1e30;
// (how much more a later operation must take off a surface to colour it, mm)
const float EX_COLOUR = 0.003;

vec4 exFetch(highp sampler2D s, int i) {
  return texelFetch(s, ivec2(i - (i / ${W}) * ${W}, i / ${W}), 0);
}
// The ray's t where it is first in a cell not known empty (t1 at most): Grid::skip in exact.rs.
float exThrough(vec3 o, vec3 d, float t, float t1) {
  ivec3 n = textureSize(exGrid, 0);
  int most = n.x + n.y + n.z;
  for (int i = 0; i < 1024; i++) {
    if (i >= most || t >= t1) break;
    // (just past the point: on a face between two cells, the one it goes into)
    float e = t + 2e-5 + 2e-7 * abs(t);
    vec3 q = (o + d * e - exGridLo) / exGridH;
    ivec3 c = ivec3(floor(q));
    if (any(lessThan(c, ivec3(0))) || any(greaterThanEqual(c, n))) return t;
    if (texelFetch(exGrid, c, 0).x >= exCut) return t;
    vec3 side = exGridLo + (vec3(c) + step(vec3(0.0), d)) * exGridH;
    vec3 ad = max(abs(d), vec3(1e-12));
    vec3 out3 = abs(side - o - d * e) / ad;
    t = e + min(out3.x, min(out3.y, out3.z));
  }
  return t;
}
float exPrim(int k) {
  vec4 v = exFetch(exPrims, k / 4);
  int c = k - (k / 4) * 4;
  return c == 0 ? v.x : c == 1 ? v.y : c == 2 ? v.z : v.w;
}

// (the quadric's six numbers as two vectors, qa = q[0..2], qb = q[3..5], and its lines as four:
// no array indexed by a variable, which FXC keeps in indexable memory and is slow to compile over)
float exQuadAt(vec3 qa, vec3 qb, float t, float s) {
  return qa.x * t * t + 2.0 * qa.y * t * s + qa.z * s * s + 2.0 * qb.x * t + 2.0 * qb.y * s + qb.z;
}

int exRoots(float a, float b, float c, out float r0, out float r1) {
  r0 = 0.0;
  r1 = 0.0;
  float sc = max(abs(a), max(abs(b), abs(c)));
  if (sc == 0.0) return 0;
  if (abs(a) <= 1e-7 * sc) {
    if (abs(b) > 1e-7 * sc) { r0 = -c / b; return 1; }
    return 0;
  }
  float disc = b * b - 4.0 * a * c;
  if (disc < 0.0) {
    if (disc > -1e-5 * b * b) { r0 = -b / (2.0 * a); return 1; }
    return 0;
  }
  float q = -0.5 * (b + (b >= 0.0 ? 1.0 : -1.0) * sqrt(disc));
  if (q != 0.0) { r0 = q / a; r1 = c / q; return 2; }
  return 1;
}

bool exLineOk(vec3 l, float t, float s) {
  float v = l.x * t + l.y * s + l.z;
  float m = max(abs(l.x), max(abs(l.y), abs(l.z))) * 2e-6 + 1e-7;
  return !(v < -m);
}
bool exOk(vec3 qa, vec3 qb, vec3 L0, vec3 L1, vec3 L2, vec3 L3, int nl, float t, float s, int skipA, int skipB, bool quadOn, float scale) {
  if (!(skipA == 1 || skipB == 1) && !exLineOk(L0, t, s)) return false;
  if (!(skipA == 2 || skipB == 2) && !exLineOk(L1, t, s)) return false;
  if (nl > 2) {
    if (!(skipA == 3 || skipB == 3) && !exLineOk(L2, t, s)) return false;
    if (!(skipA == 4 || skipB == 4) && !exLineOk(L3, t, s)) return false;
  }
  return quadOn || exQuadAt(qa, qb, t, s) <= 1e-5 * scale;
}

struct ExExt { bool ok; float t0; float t1; float s1; int tag1; };

void exTake(inout ExExt e, float t, float s, int tag) {
  if (!e.ok) { e.ok = true; e.t0 = t; e.t1 = t; e.s1 = s; e.tag1 = tag; return; }
  if (t < e.t0) e.t0 = t;
  if (t > e.t1) { e.t1 = t; e.s1 = s; e.tag1 = tag; }
}

// The extremes in t of { F <= 0, every line l.x t + l.y s + l.z >= 0 } (extent in exact.rs).
// One loop over the candidates (the quadric's own extremes, each line's crossings with it, the
// corners): each call site is inlined by the GPU's compiler, so there is one of each.
ExExt exExtent(vec3 qa, vec3 qb, vec3 L0, vec3 L1, vec3 L2, vec3 L3, int nl) {
  ExExt e;
  e.ok = false; e.t0 = 0.0; e.t1 = 0.0; e.s1 = 0.0; e.tag1 = 0;
  float scale = max(1e-30, max(max(abs(qa.x), abs(qa.y)), max(max(abs(qa.z), abs(qb.x)), max(abs(qb.y), abs(qb.z)))));
  float a = qa.x, b = qa.y, c = qa.z, d = qb.x, ee = qb.y, f = qb.z;
  // c 0: the quadric's extremes (dF/ds = 0); 1..4: line c-1; 5..10: the corners. Each candidate's
  // points looked at in the same loop, one a turn (it: 2 ci + k), so that the test of a point and its
  // taking are each in one place for FXC (two loops, one inside the other, had them twice: 2.2 s
  // of the cast's compile). The same points in the same order as ever.
  float ct0 = 0.0, ct1 = 0.0, cs0 = 0.0, cs1 = 0.0;
  int cn = 0, tag = 0, skipA = 0, skipB = 0;
  bool quadOn = true;
  for (int it = 0; it < 22 * exLoop; it++) {
    int ci = it >> 1, k = it & 1;
    if (k == 0) {
      cn = 0;
      tag = 0;
      skipA = 0;
      skipB = 0;
      quadOn = true;
      if (ci <= 4) {
        vec3 l;
        bool none = false;
        if (ci == 0) {
          none = b == 0.0 && c == 0.0;
          l = vec3(b, c, ee);
        } else {
          none = ci > nl;
          l = ci == 1 ? L0 : ci == 2 ? L1 : ci == 3 ? L2 : L3;
          tag = ci - 1 < 2 ? 0 : ci;
          skipA = ci;
        }
        bool byT = abs(l.y) >= abs(l.x);
        if (!none && !(byT && l.y == 0.0)) {
          float m = byT ? -l.x / l.y : -l.y / l.x;
          float nn = byT ? -l.z / l.y : -l.z / l.x;
          float A2 = byT ? a + 2.0 * b * m + c * m * m : a * m * m + 2.0 * b * m + c;
          float B1 = byT ? 2.0 * (b * nn + c * m * nn + d + ee * m) : 2.0 * (a * m * nn + b * nn + d * m + ee);
          float C0 = byT ? c * nn * nn + 2.0 * ee * nn + f : a * nn * nn + 2.0 * d * nn + f;
          float r0, r1;
          cn = exRoots(A2, B1, C0, r0, r1);
          ct0 = byT ? r0 : m * r0 + nn;
          cs0 = byT ? m * r0 + nn : r0;
          ct1 = byT ? r1 : m * r1 + nn;
          cs1 = byT ? m * r1 + nn : r1;
        }
      } else {
        int pk = ci - 5;
        int i = pk < 3 ? 0 : pk < 5 ? 1 : 2;
        int j = pk < 3 ? pk + 1 : pk < 5 ? pk - 1 : 3;
        if (j < nl) {
          vec3 l1 = i == 0 ? L0 : i == 1 ? L1 : L2, l2 = j == 1 ? L1 : j == 2 ? L2 : L3;
          float det = l1.x * l2.y - l1.y * l2.x;
          if (!(abs(det) < 1e-6 * (abs(l1.x) + abs(l1.y)) * (abs(l2.x) + abs(l2.y)))) {
            ct0 = (-l1.z * l2.y + l1.y * l2.z) / det;
            cs0 = (-l1.x * l2.z + l1.z * l2.x) / det;
            cn = 1;
            tag = i >= 2 ? i + 1 : j + 1;
            skipA = i + 1;
            skipB = j + 1;
            quadOn = false;
          }
        }
      }
    }
    if (k >= cn) continue;
    float t = k == 0 ? ct0 : ct1, s = k == 0 ? cs0 : cs1;
    if (exOk(qa, qb, L0, L1, L2, L3, nl, t, s, skipA, skipB, quadOn, scale)) exTake(e, t, s, tag);
  }
  return e;
}

struct ExSpan { bool ok; float t0; float t1; vec3 n1; };

// A tool's ball's radius (0: none), and its cone: where its (extended) point is along the axis, where
// it starts and where it reaches the radius (Solid in exact.rs).
float exBallR(vec4 tool) {
  return tool.w > 0.0 ? tool.w : tool.y > 0.5 ? tool.x : 0.0;
}
vec3 exConeAt(vec4 tool) {
  if (tool.w > 0.0) {
    float sn = tool.z / sqrt(1.0 + tool.z * tool.z);
    float apex = tool.w * (1.0 - 1.0 / sn);
    return vec3(apex, tool.w * (1.0 - sn), apex + tool.x / tool.z);
  }
  return vec3(0.0, 0.0, tool.x / tool.z);
}

// Where the ray o + t d meets the volume of the tool (radius, ball, cone, a tapered ball's tip)
// from tip P along A, len long, moved straight by V.
ExSpan exSpanStraight(vec3 P, vec3 V, vec3 A, float len, vec4 tool, vec3 o, vec3 d) {
  ExSpan sp;
  sp.ok = false; sp.t0 = 0.0; sp.t1 = 0.0; sp.n1 = vec3(0.0);
  vec3 mid = P + 0.5 * V;
  float tc = dot(mid - o, d);
  vec3 o2 = o + d * tc;
  vec3 w = o2 - P;
  float wz = dot(w, A), dz = dot(d, A), vz = dot(V, A);
  vec3 wp = w - A * wz, dp = d - A * dz, vp = V - A * vz;
  float r = tool.x;
  float br = exBallR(tool);
  float cone = tool.z;
  vec3 cn = cone > 0.0 ? exConeAt(tool) : vec3(0.0);
  float lo = EX_INF, hi = -EX_INF;
  bool hiReal = false;
  vec3 n1 = vec3(0.0);
  vec3 S0 = vec3(0.0, 1.0, 0.0), S1 = vec3(0.0, -1.0, 1.0);
  for (int part = 0; part < 3 * exLoop; part++) {
    // 0 cylinder, 1 ball, 2 cone
    int kind = 0;
    float zlo = 0.0, zhi = len;
    bool floorReal = true;
    int pk = part;
    if (br > 0.0) {
      if (part == 0) kind = 1;
      pk = part - 1;
    }
    if (kind == 0) {
      if (cone > 0.0) {
        if (pk == 0) { kind = 2; zlo = cn.y; zhi = min(cn.z, max(len, 0.0)); if (zhi < zlo) break; }
        else { if (pk > 1 || len <= cn.z) break; zlo = cn.z; floorReal = false; }
      } else if (br > 0.0) {
        if (pk > 0 || len <= br) break;
        zlo = br;
        floorReal = false;
      } else if (pk > 0) break;
    }
    vec3 qa, qb, L2, L3;
    int nl = 4;
    if (kind == 0) {
      qa = vec3(dot(dp, dp), -dot(dp, vp), dot(vp, vp));
      qb = vec3(dot(dp, wp), -dot(vp, wp), dot(wp, wp) - r * r);
      L2 = vec3(dz, -vz, wz - zlo);
      L3 = vec3(-dz, vz, zhi - wz);
    } else if (kind == 1) {
      vec3 wc = w - A * br;
      qa = vec3(1.0, -dot(d, V), dot(V, V));
      qb = vec3(dot(d, wc), -dot(V, wc), dot(wc, wc) - br * br);
      nl = 2;
      L2 = vec3(0.0); L3 = vec3(0.0);
    } else {
      float k2 = cone * cone;
      float cz = wz - cn.x;
      qa = vec3(dot(dp, dp) - k2 * dz * dz, -dot(dp, vp) + k2 * dz * vz, dot(vp, vp) - k2 * vz * vz);
      qb = vec3(dot(dp, wp) - k2 * dz * cz, -dot(vp, wp) + k2 * vz * cz, dot(wp, wp) - k2 * cz * cz);
      L2 = vec3(dz, -vz, wz - zlo);
      L3 = vec3(-dz, vz, zhi - wz);
    }
    ExExt e = exExtent(qa, qb, S0, S1, L2, L3, nl);
    if (!e.ok) continue;
    lo = min(lo, e.t0);
    vec3 qp = w + d * e.t1 - V * e.s1;
    float z = dot(qp, A);
    vec3 n;
    bool real = true;
    // (on an edge of the profile, a flat's rim: a sloping move sweeps it along a surface of its own)
    vec3 rimN = vec3(0.0);
    if (e.tag1 >= 3 && (kind == 2 || (kind == 0 && floorReal))) {
      vec3 pr = qp - A * z;
      float pl = length(pr);
      if (pl > 0.0 && abs(pl - (kind == 2 ? cone * (z - cn.x) : r)) <= 5e-5 * (1.0 + r)) {
        vec3 m = cross(V, cross(A, pr / pl));
        float ml = length(m);
        if (ml > 1e-6 * length(V) && ml > 0.0) rimN = m * ((dot(m, e.tag1 == 3 ? pr / pl - A : pr) < 0.0 ? -1.0 : 1.0) / ml);
      }
    }
    if (rimN != vec3(0.0) && (kind == 0 ? e.tag1 == 3 : e.tag1 == 4)) n = rimN;
    else if (kind == 1) n = normalize(qp - A * br);
    else if (e.tag1 == 0 && kind == 0) n = normalize(qp - A * z);
    else if (e.tag1 == 0 && kind == 2) n = normalize(normalize(qp - A * z) - A * cone);
    else if (e.tag1 == 3) { n = -A; real = kind == 0 && floorReal; }
    else if (e.tag1 == 4) n = A;
    else n = normalize(qp - A * z);
    float eps = 1e-6 * (1.0 + abs(e.t1));
    if (e.t1 > hi + eps || (e.t1 >= hi - eps && real && !hiReal)) {
      if (e.t1 > hi) hi = e.t1;
      n1 = n;
      hiReal = real;
    }
  }
  if (lo <= hi) { sp.ok = true; sp.t0 = lo + tc; sp.t1 = hi + tc; sp.n1 = n1; }
  return sp;
}

float exSdBox(vec2 p, vec2 c, vec2 h) {
  vec2 q = abs(p - c) - h;
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0);
}

// (an edge of a polygon, a to b: the distance to it taken into d, inside cleared where p is
// outside it)
void exSdEdge(vec2 p, vec2 a, vec2 b, inout float d, inout bool inside) {
  vec2 e = b - a, w = p - a;
  float h = clamp(dot(w, e) / dot(e, e), 0.0, 1.0);
  d = min(d, length(w - e * h));
  if (e.x * w.y - e.y * w.x < 0.0) inside = false;
}
// (its n corners (3 to 6) as six vectors, the edges in order: no array indexed by a variable)
float exSdPoly(vec2 p, vec2 v0, vec2 v1, vec2 v2, vec2 v3, vec2 v4, vec2 v5, int n) {
  float d = EX_INF;
  bool inside = true;
  exSdEdge(p, v0, v1, d, inside);
  exSdEdge(p, v1, v2, d, inside);
  exSdEdge(p, v2, n > 3 ? v3 : v0, d, inside);
  if (n > 3) exSdEdge(p, v3, n > 4 ? v4 : v0, d, inside);
  if (n > 4) exSdEdge(p, v4, n > 5 ? v5 : v0, d, inside);
  if (n > 5) exSdEdge(p, v5, v0, d, inside);
  return inside ? -d : d;
}

// A point's signed distance to the tool at tip along a, len long (its profile's, in the plane
// through its axis).
float exSdTool(vec4 tool, vec3 tip, vec3 a, float len, vec3 x) {
  vec3 q = x - tip;
  float z = dot(q, a);
  float r = length(q - a * z);
  float R = tool.x;
  // (the profile: a disc (a ball's), and a polygon of n corners or a box; each measured in one place,
  // the GPU's compiler inlining every call)
  float disc = EX_INF;
  vec2 v0 = vec2(0.0), v1 = vec2(0.0), v2 = vec2(0.0), v3 = vec2(0.0), v4 = vec2(0.0), v5 = vec2(0.0);
  int n = 0;
  vec2 bc = vec2(0.0, 0.5 * len), bh = vec2(R, 0.5 * len);
  if (tool.w > 0.0) {
    disc = length(vec2(r, z - tool.w)) - tool.w;
    vec3 c = exConeAt(tool);
    if (len <= c.y) return disc;
    float w0 = tool.z * (c.y - c.x), top = min(c.z, len), w1 = tool.z * (top - c.x);
    v0 = vec2(-w0, c.y); v1 = vec2(w0, c.y); v2 = vec2(w1, top);
    if (len > c.z) {
      v3 = vec2(R, len); v4 = vec2(-R, len); v5 = vec2(-w1, top);
      n = 6;
    } else {
      v3 = vec2(-w1, top);
      n = 4;
    }
  } else if (tool.y > 0.5) {
    disc = length(vec2(r, z - R)) - R;
    if (len <= R) return disc;
    bc = vec2(0.0, 0.5 * (R + len));
    bh = vec2(R, 0.5 * (len - R));
  } else if (tool.z > 0.0) {
    float zc = R / tool.z;
    if (len <= zc) {
      float w = tool.z * len;
      v1 = vec2(w, len); v2 = vec2(-w, len);
      n = 3;
    } else {
      v1 = vec2(R, zc); v2 = vec2(R, len); v3 = vec2(-R, len); v4 = vec2(-R, zc);
      n = 5;
    }
  }
  return min(disc, n > 0 ? exSdPoly(vec2(r, z), v0, v1, v2, v3, v4, v5, n) : exSdBox(vec2(r, z), bc, bh));
}

// Whether a s² + b s + c <= 0 somewhere in [lo, hi].
bool exQuadLe(float a, float b, float c, float lo, float hi) {
  if (lo > hi) return false;
  float ql = (a * lo + b) * lo + c, qh = (a * hi + b) * hi + c;
  if (ql <= 0.0 || qh <= 0.0) return true;
  if (a > 0.0) {
    float v = -b / (2.0 * a);
    return v > lo && v < hi && (a * v + b) * v + c <= 0.0;
  }
  return false;
}

// The s in [lo, hi] where zlo <= z0 - s dz <= zhi.
vec2 exZRange(float z0, float dz, float zlo, float zhi, float lo, float hi) {
  if (abs(dz) < 1e-12) return z0 >= zlo && z0 <= zhi ? vec2(lo, hi) : vec2(1.0, 0.0);
  float a = (z0 - zlo) / dz, b = (z0 - zhi) / dz;
  return vec2(max(lo, min(a, b)), min(hi, max(a, b)));
}

// Whether x is in the straight piece's swept volume, eps inside (holds_straight in exact.rs).
bool exHoldsStraight(vec3 P, vec3 V, vec3 A, float len, vec4 tool, vec3 x, float eps) {
  vec3 q0 = x - P;
  float z0 = dot(q0, A), vz = dot(V, A);
  vec3 q0p = q0 - A * z0, vp = V - A * vz;
  float R = tool.x, r = R - eps;
  float ca = dot(vp, vp), cb = -2.0 * dot(q0p, vp), cc = dot(q0p, q0p) - r * r;
  float br = exBallR(tool);
  vec3 w = q0 - A * br;
  float k = tool.z, k2 = k * k;
  vec3 cn = k > 0.0 ? exConeAt(tool) : vec3(0.0);
  float shift = k > 0.0 ? eps * sqrt(1.0 + k2) / k : 0.0;
  float zs = z0 - cn.x - shift;
  // (in it where one of its parts holds x: 0 the ball; 1 the cone, else the side; 2 the side above
  // the cone; each tested in one place, the GPU's compiler inlining every call)
  for (int s = 0; s < 3; s++) {
    bool on = false, ranged = true;
    float qa = ca, qb = cb, qc = cc, zlo = 0.0, zhi = len - eps;
    if (s == 0) {
      on = br > 0.0;
      ranged = false;
      qa = dot(V, V); qb = -2.0 * dot(w, V); qc = dot(w, w) - (br - eps) * (br - eps);
    } else if (k > 0.0) {
      if (s == 1) {
        on = true;
        qa = ca - k2 * vz * vz; qb = cb + 2.0 * k2 * zs * vz; qc = dot(q0p, q0p) - k2 * zs * zs;
        zlo = max(cn.x + shift, cn.y); zhi = min(cn.z, len);
      } else {
        on = len > cn.z;
        zlo = cn.z;
      }
    } else if (s == 1) {
      on = tool.y > 0.5 ? len > br : true;
      zlo = tool.y > 0.5 ? br : eps;
    }
    if (!on) continue;
    vec2 zr = ranged ? exZRange(z0, vz, zlo, zhi, 0.0, 1.0) : vec2(0.0, 1.0);
    if (exQuadLe(qa, qb, qc, zr.x, zr.y)) return true;
  }
  return false;
}

// A turning piece's tool at f: its tip and axis (the machine's tip m0 + f dm turned back by A).
void exPose(vec4 T0, vec4 T1, vec4 T2, float frame, float f, out vec3 tip, out vec3 axis) {
  vec3 m = T0.xyz + T1.xyz * f;
  float ang = -(T2.x + T2.y * f);
  float sn = sin(ang), cs = cos(ang);
  tip = vec3(m.x, cs * m.y - sn * m.z, sn * m.y + cs * m.z);
  axis = vec3(0.0, -sn, cs);
  if (frame > 0.5) {
    mat4 F = exFrames[int(frame)];
    tip = (F * vec4(tip, 1.0)).xyz;
    axis = mat3(F) * axis;
  }
}

// The jth of n poses from the middle out (middle_out in exact.rs).
int exMidOut(int j, int n) {
  int m = (n - 1) / 2;
  int pairs = min(m, n - 1 - m);
  if (j == 0) return m;
  if (j <= 2 * pairs) return j - (j / 2) * 2 == 1 ? m + (j + 1) / 2 : m - j / 2;
  return n - 1 - m > m ? m + (j - pairs) : m - (j - pairs);
}

// Whether x is in the piece's volume (holds in exact.rs, early): a pose it is held at (0 for a
// straight piece), or -1. A turning piece: its poses' distances to x from the middle out, the
// first within eps of holding it the answer (the nearest is no further); none: none further than
// half a pose's step (out), then the deepest place round the nearest, a golden search. One loop,
// the tool's distance worked out in one place (the GPU's compiler inlines every call).
float exHolds(int pi, vec3 x, float eps) {
  vec4 T0 = exFetch(exPieces, 4 * pi);
  vec4 T1 = exFetch(exPieces, 4 * pi + 1);
  vec4 T2 = exFetch(exPieces, 4 * pi + 2);
  vec4 T3 = exFetch(exPieces, 4 * pi + 3);
  float len = T0.w;
  vec4 tool = exTools[int(T2.w / 65536.0)];
  if (T3.y < 0.5) return exHoldsStraight(T0.xyz, T1.xyz, T2.xyz, len, tool, x, eps) ? 0.0 : -1.0;
  int n = int(T3.x);
  float h = 1.0 / float(n - 1);
  float speed = T2.z;
  float reach = 0.5 * speed * h + eps;
  float ds[16];
  for (int k = 0; k < 16; k++) ds[k] = EX_INF;
  // phase 0: the middle pose; 1: the poses; 3: the nearest not tried; 2: a golden search
  int phase = 0, k = 0, tries = 0, gi = 0;
  float done = -EX_INF, ga = 0.0, gb = 0.0, gc = 0.0, gv = 0.0, gx = 0.5;
  bool gright = false;
  for (int it = 0; it < 160 * exLoop; it++) {
    exWork += 1.0;
    int km = exMidOut(k, n);
    float f = phase == 0 ? 0.5 : phase == 1 ? float(km) * h : gx;
    vec3 tip, axis;
    exPose(T0, T1, T2, T3.z, f, tip, axis);
    float dd = exSdTool(tool, tip, axis, len, x);
    if (phase == 0) {
      if (dd > 0.5 * speed + eps) return -1.0;
      phase = 1;
      continue;
    }
    if (phase == 1) {
      if (dd <= -eps) return f;
      ds[km] = dd;
      k++;
      if (k < n) continue;
      phase = 3;
    } else if (phase == 2) {
      // (the least distance: the greatest of its negative)
      if (dd < gv) {
        if (gright) ga = gc; else gb = gc;
        gc = gx;
        gv = dd;
      } else {
        if (gright) gb = gx; else ga = gx;
      }
      gi++;
      if (gi < 28 && gb - ga >= 1e-7) {
        gright = gb - gc > gc - ga;
        gx = gright ? gc + 0.381966 * (gb - gc) : gc - 0.381966 * (gc - ga);
        continue;
      }
      if (gv <= -eps) return gc;
      phase = 3;
    }
    // phase 3: the nearest pose not yet tried, near enough
    int kb = -1;
    float vb = EX_INF;
    for (int kk = 0; kk < 16; kk++) {
      if (kk >= n) break;
      if (ds[kk] <= reach && ds[kk] > done && ds[kk] < vb) { vb = ds[kk]; kb = kk; }
    }
    if (kb < 0 || tries >= 3) return -1.0;
    tries++;
    done = vb;
    ga = float(max(kb - 1, 0)) * h;
    gb = float(min(kb + 1, n - 1)) * h;
    gc = float(kb) * h;
    gv = vb;
    gi = 0;
    gright = gb - gc > gc - ga;
    gx = gright ? gc + 0.381966 * (gb - gc) : gc - 0.381966 * (gc - ga);
    phase = 2;
  }
  return -1.0;
}

// Where the ray leaves the piece's volume, from a point of it held at pose f (stretch_end in
// exact.rs): a straight piece's whole stretch; a turning one's, the run of its poses that meet the
// ray from the one at f (or either side of f), to the furthest any pose between them takes it (a
// golden search round the run's furthest pose, EX_STRETCH_SEARCH looks); no pose there meets the
// ray, its tool at f's. The same from any point of the run. One loop, one call, three stages: the
// fewer the branches, the less FXC takes over it at load (five took 0.2 s more).
const int EX_STRETCH_SEARCH = 16;
bool exStretch(int pi, float f, vec3 o, vec3 d, out float t1, out vec3 n1) {
  vec4 T0 = exFetch(exPieces, 4 * pi);
  vec4 T1 = exFetch(exPieces, 4 * pi + 1);
  vec4 T2 = exFetch(exPieces, 4 * pi + 2);
  vec4 T3 = exFetch(exPieces, 4 * pi + 3);
  float len = T0.w;
  vec4 tool = exTools[int(T2.w / 65536.0)];
  bool turning = T3.y > 0.5;
  int n = turning ? int(T3.x) : 2;
  float h = 1.0 / float(n - 1);
  float kf = f / h;
  int k0 = min(abs(kf - floor(kf + 0.5)) < 1e-4 ? int(floor(kf + 0.5)) : int(floor(kf)), n - 1);
  t1 = -EX_INF;
  n1 = vec3(0.0);
  // stage 0: the run of poses meeting the ray, down from k0 then up from k0 + 1; 1: the golden
  // search round its furthest; 2: at f (none met, or a straight piece's sweep)
  int stage = turning ? 0 : 2, k = k0, dir = -1, kb = k0, gi = 0;
  bool met = false, gright = false;
  float ga = 0.0, gb = 0.0, gc = 0.0, gx = 0.0;
  for (int it = 0; it < 64 * exLoop; it++) {
    exWork += 1.0;
    vec3 P = T0.xyz, V = T1.xyz, A = T2.xyz;
    if (turning) {
      exPose(T0, T1, T2, T3.z, stage == 0 ? float(k) * h : stage == 1 ? gx : f, P, A);
      V = vec3(0.0);
    }
    ExSpan s = exSpanStraight(P, V, A, len, tool, o, d);
    if (stage == 2) {
      t1 = s.t1;
      n1 = s.n1;
      return s.ok;
    }
    bool further = s.ok && s.t1 > t1;
    if (further) {
      t1 = s.t1;
      n1 = s.n1;
    }
    if (stage == 0) {
      if (further) kb = k;
      met = met || s.ok;
      if (s.ok && (dir < 0 ? k > 0 : k + 1 < n)) { k += dir; continue; }
      if (dir < 0 && k0 + 1 < n) { dir = 1; k = k0 + 1; continue; }
      if (!met) { stage = 2; continue; }
      ga = float(max(kb - 1, 0)) * h;
      gb = float(min(kb + 1, n - 1)) * h;
      gc = float(kb) * h;
      stage = 1;
    } else {
      if (further) {
        if (gright) ga = gc; else gb = gc;
        gc = gx;
      } else {
        if (gright) gb = gx; else ga = gx;
      }
      gi++;
    }
    if (gi >= EX_STRETCH_SEARCH || gb - ga < 1e-7) return true;
    gright = gb - gc > gc - ga;
    gx = gright ? gc + 0.381966 * (gb - gc) : gc - 0.381966 * (gc - ga);
  }
  return t1 > -EX_INF;
}

// The closest point of triangle abc to p (Ericson's regions).
vec3 exClosestTri(vec3 p, vec3 a, vec3 b, vec3 c) {
  vec3 ab = b - a, ac = c - a, ap = p - a;
  float d1 = dot(ab, ap), d2 = dot(ac, ap);
  if (d1 <= 0.0 && d2 <= 0.0) return a;
  vec3 bp = p - b;
  float d3 = dot(ab, bp), d4 = dot(ac, bp);
  if (d3 >= 0.0 && d4 <= d3) return b;
  float vc = d1 * d4 - d3 * d2;
  if (vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0) return a + ab * (d1 / (d1 - d3));
  vec3 cp = p - c;
  float d5 = dot(ab, cp), d6 = dot(ac, cp);
  if (d6 >= 0.0 && d5 <= d6) return c;
  float vb = d5 * d2 - d1 * d6;
  if (vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0) return a + ac * (d2 / (d2 - d6));
  float va = d3 * d6 - d5 * d4;
  if (va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0) return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
  float den = 1.0 / (va + vb + vc);
  return a + ab * (vb * den) + ac * (vc * den);
}

// The material left at p: its distance to the part (0 inside it), as left3d's; what is looked for when nothing is found.
// (looked for to 2 mm, as the reports do, or to the colour bar's top where that is more; at 0.6
// mm, as it was, a groove deeper than that in the part read nothing near beside points read
// inside: red and blue along its floor. Deeper inside than is looked for reads as far outside,
// here as in the reports)
// A triangle's unit normal by how much of the surface round its point q it takes: all of it inside
// it, half on an edge, its angle at a corner (left3d.rs's angled_normal).
vec3 exAngledNormal(vec3 a, vec3 b, vec3 c, vec3 q) {
  vec3 n = cross(b - a, c - a);
  float l = length(n);
  if (l < 1e-12) return vec3(0.0);
  float tol = 2e-5 + 2e-6 * max(length(b - a), length(c - a));
  float w = 6.2831853;
  vec3 ab = b - a, bc = c - b, ca = a - c;
  if (length(q - a) <= tol) w = acos(clamp(dot(normalize(ab), normalize(-ca)), -1.0, 1.0));
  else if (length(q - b) <= tol) w = acos(clamp(dot(normalize(bc), normalize(-ab)), -1.0, 1.0));
  else if (length(q - c) <= tol) w = acos(clamp(dot(normalize(ca), normalize(-bc)), -1.0, 1.0));
  else if (length(cross(ab, q - a)) <= tol * length(ab) || length(cross(bc, q - b)) <= tol * length(bc) || length(cross(ca, q - c)) <= tol * length(ca)) w = 3.1415927;
  return n / l * w;
}

// (the part's unit normal at the nearest point of the last exLeftAt, oriented outward; 0 where none)
vec3 exPartN = vec3(0.0);
float exLeftAt(vec3 p) {
  float best = exLeftR;
  bool found = false;
  // (the nearest point, and its triangles' normals' sum: one triangle's, on a sharp edge, said a
  // point outside was inside)
  vec3 at = vec3(0.0), sum = vec3(0.0);
  int ni = 0;
  for (int guard = 0; guard < 20000 * exLoop; guard++) {
    if (ni < 0) break;
    vec4 N0 = exFetch(exPartNodes, 2 * ni);
    vec4 N1 = exFetch(exPartNodes, 2 * ni + 1);
    int skip = int(exFetch(exPartSkip, ni).x);
    vec3 q = clamp(p, N0.xyz, N1.xyz);
    float same = 4e-6 + 2e-6 * best;
    if (length(q - p) > best + same) { ni = skip; continue; }
    int first = int(N0.w), count = int(N1.w);
    // (the second child's subtree first, then the first's)
    if (count == 0) { ni = first + 1; continue; }
    ni = skip;
    for (int k = 0; k < 4; k++) {
      if (k >= count) break;
      int ti = first + k;
      vec3 a = exFetch(exPartTris, 3 * ti).xyz, b = exFetch(exPartTris, 3 * ti + 1).xyz, c = exFetch(exPartTris, 3 * ti + 2).xyz;
      vec3 cq = exClosestTri(p, a, b, c);
      float dd = length(p - cq);
      // (its normal worked out in one place: the GPU's compiler inlines every call)
      bool joins = found && abs(dd - best) <= same && length(cq - at) <= 4e-5;
      if (joins || dd < best) {
        vec3 an = exAngledNormal(a, b, c, cq);
        if (joins) {
          sum += an;
          best = min(best, dd);
        } else {
          best = dd;
          found = true;
          at = cq;
          sum = an;
        }
      }
    }
  }
  if (!found) return exLeftR;
  vec3 sn = sum * exPartSign;
  exPartN = dot(sn, sn) > 1e-18 ? normalize(sn) : vec3(0.0);
  // (inside the part, overcut: as far in, negative)
  return dot(p - at, sum * exPartSign) <= 0.0 ? -best : best;
}

// Whether the part is under or over p (its outline from above holds it).
bool exOverPart(vec2 p) {
  int ni = 0;
  for (int guard = 0; guard < 20000 * exLoop; guard++) {
    if (ni < 0) break;
    vec4 N0 = exFetch(exPartNodes, 2 * ni);
    vec4 N1 = exFetch(exPartNodes, 2 * ni + 1);
    int skip = int(exFetch(exPartSkip, ni).x);
    if (any(lessThan(p, N0.xy)) || any(greaterThan(p, N1.xy))) { ni = skip; continue; }
    int first = int(N0.w), count = int(N1.w);
    if (count == 0) { ni = first + 1; continue; }
    ni = skip;
    for (int k = 0; k < 4; k++) {
      if (k >= count) break;
      int ti = first + k;
      vec2 a = exFetch(exPartTris, 3 * ti).xy, b = exFetch(exPartTris, 3 * ti + 1).xy, c = exFetch(exPartTris, 3 * ti + 2).xy;
      vec2 ab = b - a, bc = c - b, ca = a - c;
      float u = ab.x * (p.y - a.y) - ab.y * (p.x - a.x);
      float v = bc.x * (p.y - b.y) - bc.y * (p.x - b.x);
      float w = ca.x * (p.y - c.y) - ca.y * (p.x - c.x);
      if ((u > 0.0 && v > 0.0 && w > 0.0) || (u < 0.0 && v < 0.0 && w < 0.0)) return true;
    }
  }
  return false;
}

// Whether material left is measured at p: within the part's ends (a bar's), or over it (a block's;
// a wall beside it by a tenth of a millimetre still: its own).
bool exLeftHere(vec3 p) {
  if (exPartCount == 0 || p.x < exPartX.x - 0.25 || p.x > exPartX.y + 0.25) return false;
  if (exLeftUnder == 0) return true;
  for (int k = 0; k < 5 * exLoop; k++) {
    vec2 q = k == 0 ? vec2(0.0) : k == 1 ? vec2(0.1, 0.0) : k == 2 ? vec2(-0.1, 0.0) : k == 3 ? vec2(0.0, 0.1) : vec2(0.0, -0.1);
    if (exOverPart(p.xy + q)) return true;
  }
  return false;
}

// Overcut (Mar: "any places where it over cuts is a solid new color like fuscia"): a point more
// than exOvercut mm inside the part (the simulation's tolerance, sim::DEVIATION_TOL), drawn
// fuchsia whatever the colour bar's extents; kept in the point's w as the distance EX_OVERCUT_TAG.
#define EX_OVERCUT_TAG 14.25
const vec3 EX_FUCHSIA = vec3(1.0, 0.0, 1.0);

// The material-left ramp (app.js ramp: blue, cyan, yellow, red over 0 to 0.5 mm).
vec3 exRamp(float t) {
  t = clamp(t, 0.0, 1.0);
  vec3 s0 = vec3(40.0, 60.0, 200.0) / 255.0, s1 = vec3(30.0, 190.0, 210.0) / 255.0, s2 = vec3(240.0, 210.0, 40.0) / 255.0, s3 = vec3(210.0, 40.0, 40.0) / 255.0;
  float f = t * 3.0;
  if (f < 1.0) return mix(s0, s1, f);
  if (f < 2.0) return mix(s1, s2, f - 1.0);
  return mix(s2, s3, f - 2.0);
}

// The part's normal at a sample's nearest point, packed into the w of its normal texture past its
// operation (the Surface finish's 'another face' test compares these, as the CPU does the nearest
// part triangles' normals): octahedral, 5 bits an axis, a code of 0 to 1023 times EX_OPW, so w is
// an integer under 2^24, exact in a float; code 0: no part normal. The operation's tag is w mod EX_OPW (under 16384 operations).
#define EX_OPW 16384.0
float exPackN(vec3 n) {
  if (dot(n, n) < 0.5) return 0.0;
  n /= abs(n.x) + abs(n.y) + abs(n.z);
  vec2 e = n.xy;
  if (n.z < 0.0) e = (1.0 - abs(e.yx)) * vec2(e.x >= 0.0 ? 1.0 : -1.0, e.y >= 0.0 ? 1.0 : -1.0);
  vec2 q = floor((e * 0.5 + 0.5) * 31.0 + 0.5);
  // (code 0 is 'no part normal': a normal that rounds to it is given the code beside it)
  return max(q.x * 32.0 + q.y, 1.0) * EX_OPW;
}

// A moved sample's colour as shown: its operation's (tag; 0 uncut), or, in material left, its
// ramp colour by its distance to the part (kept in its point's w, past the flag 1, 1.25 or
// 1.375, over 512 mm; 15: past the part's ends, the uncut stock's colour; EX_OVERCUT_TAG: inside
// the part, fuchsia).
vec3 exSampleColor(float tag, float w) {
  vec3 c = texelFetch(exOps, ivec2(int(mod(tag, EX_OPW)), 0), 0).rgb;
  if (exLeftMode == 1 && exPartCount > 0) {
    float base = w < 1.125 ? 1.0 : w < 1.3125 ? 1.25 : w < 1.5 ? 1.375 : 2.0;
    float d = (w - base) * 512.0;
    if (d >= 14.5) c = texelFetch(exOps, ivec2(0, 0), 0).rgb;
    else if (d >= 14.125) c = EX_FUCHSIA;
    else c = exRamp((d - exLeftLo) / max(1e-6, exLeftHi - exLeftLo));
  }
  return c;
}

#ifdef EX_BAKE_POINT
// (the surface bake, gpu/bake.js: a point's distance to the part and no ray, for the stock's mesh's
// vertices: as the cast measures it at a pixel's hit point. exT: the distance with its sign, inside the
// part negative, for the overcut; 15: not measured here, past the part's ends)
void exactCast() {
  vec4 bakeO = texelFetch(exBakeOrg, ivec2(gl_FragCoord.xy), 0);
  if (bakeO.w < 0.5) discard;
  float leftD = 15.0;
  if (exLeftHere(bakeO.xyz)) leftD = min(exLeftAt(bakeO.xyz), 14.0);
  exPosV = vec4(bakeO.xyz, 1.0 + clamp(leftD, 0.0, 15.0) / 512.0);
  exNrmV = vec4(0.0);
  exT = leftD;
  exOp = 0.0;
}
#else
// The visible point on the stock: sets exNormalView, exColor, exViewPos, exDepth (or discards).
void exactCast() {
  exReused = false;
  if (exReuse == 1 && all(greaterThanEqual(gl_FragCoord.xy, exSkip.xy)) && all(lessThan(gl_FragCoord.xy, exSkip.zw))) discard;
  // (a pixel no sample landed in, its neighbours' samples on one surface: its ray started just
  // short of them, past the bar's entry and the tools' overlapping sweeps in front, where the
  // cast spends its time; started in solid, it is cast from the bar's entry after all)
  vec3 seedP[8];
  int nSeed = 0;
  if (exReuse == 1) {
    ivec2 q = ivec2(gl_FragCoord.xy);
    float z = texelFetch(exReuseDepth, q, 0).x;
    vec4 pos = texelFetch(exReusePos, q, 0);
    // (a sample moved here: an exact hit point of the stock, which does not move while the
    // view does; only where none landed, the ray cast)
    bool dirty = all(greaterThanEqual(pos.xyz, exDirtyLo)) && all(lessThanEqual(pos.xyz, exDirtyHi));
#ifndef EX_HOLES
    // (a ray stopped at its budget, the view the same: still stopped, marked; see exWorkMax)
    if (exIdentity == 1 && pos.w > 2.75) {
      exPosV = vec4(0.0, 0.0, 0.0, 3.0);
      exNrmV = vec4(0.0);
      exColor = vec3(0.0);
      exNormalView = vec3(0.0, 0.0, 1.0);
      exViewPos = vec3(0.0, 0.0, 1.0);
      exDepth = 1.0;
      return;
    }
    if (z < 1.0 && pos.w > 0.5 && (pos.w < 1.5 || (exIdentity == 1 && pos.w < 2.5)) && !dirty) {
      exPosV = pos;
      exNrmV = texelFetch(exReuseColor, q, 0);
      exColor = exSampleColor(exNrmV.w, pos.w);
      exNormalView = normalize(mat3(exMV) * exNrmV.xyz);
      exViewPos = -(exMV * vec4(pos.xyz, 1.0)).xyz;
      vec4 clip = exMVP * vec4(pos.xyz, 1.0);
      exDepth = 0.5 * clip.z / clip.w + 0.5;
      return;
    }
#endif
#ifdef EX_REUSE_ONLY
    // (Mar: "Always display the clear view") a pixel no sample landed in, while the view moves:
    // the moved sample nearest its centre, within 2 pixels, stands for it (an exact point of
    // the stock, lit and coloured for this view; no ray: one takes up to a fifth of a second
    // here). Marked in w: 1.25 where its neighbours are of one surface, 1.375 where not; none
    // near: the background. The view at rest is cast again whole, every such pixel with it.
    // (what the new moves cut: cast, never taken from beside it)
    if (exNoFill == 1 || (pos.w > 0.5 && dirty)) discard;
    ivec2 lim = textureSize(exReusePos, 0) - 1;
    float best = 1e9;
    vec4 bp = vec4(0.0), bn = vec4(0.0);
    // (samples on opposite sides of it: one between them, a hole; on one side only, outside the
    // stock's edge, the background, never the edge grown outward)
    bool hl = false, hr = false, hu = false, hd = false;
    for (int j = -2; j <= 2; j++)
      for (int i = -2; i <= 2; i++) {
        if (i == 0 && j == 0) continue;
        ivec2 qn = clamp(q + ivec2(i, j), ivec2(0), lim);
        if (qn != q + ivec2(i, j)) continue;
        vec4 pn = texelFetch(exReusePos, qn, 0);
        if (!(pn.w > 0.5 && pn.w < 1.5) || texelFetch(exReuseDepth, qn, 0).x >= 1.0) continue;
        if (all(greaterThanEqual(pn.xyz, exDirtyLo)) && all(lessThanEqual(pn.xyz, exDirtyHi))) continue;
        if (j == 0 && i < 0) hl = true;
        if (j == 0 && i > 0) hr = true;
        if (i == 0 && j < 0) hd = true;
        if (i == 0 && j > 0) hu = true;
        vec4 cn = exMVP * vec4(pn.xyz, 1.0);
        vec2 sp = (cn.xy / cn.w * 0.5 + 0.5) * exViewport.zw + exViewport.xy;
        float dd = distance(sp, gl_FragCoord.xy);
        if (dd < best) { best = dd; bp = pn; bn = texelFetch(exReuseColor, qn, 0); }
      }
    if (best > 2.5 || !(hl && hr && hu && hd)) discard;
    // (of one surface round it: its near neighbours' colours the same, their normals within 5
    // degrees, their depths close)
    bool one = true;
    for (int j = -1; j <= 1; j++)
      for (int i = -1; i <= 1; i++) {
        if (i == 0 && j == 0) continue;
        ivec2 qn = clamp(q + ivec2(i, j), ivec2(0), lim);
        vec4 pn = texelFetch(exReusePos, qn, 0);
        if (!(pn.w > 0.5 && pn.w < 1.5)) continue;
        vec4 nn = texelFetch(exReuseColor, qn, 0);
        if (mod(nn.w, EX_OPW) != mod(bn.w, EX_OPW) || dot(nn.xyz, bn.xyz) < 0.996 || distance(pn.xyz, bp.xyz) > 0.5) one = false;
      }
    // (its flag, and its sample's distance to the part kept)
    float bb = bp.w < 1.125 ? 1.0 : bp.w < 1.3125 ? 1.25 : 1.375;
    exPosV = vec4(bp.xyz, (one ? 1.25 : 1.375) + (bp.w - bb));
    exNrmV = bn;
    exColor = exSampleColor(bn.w, bp.w);
    exNormalView = normalize(mat3(exMV) * bn.xyz);
    exViewPos = -(exMV * vec4(bp.xyz, 1.0)).xyz;
    vec4 clipF = exMVP * vec4(bp.xyz, 1.0);
    exDepth = 0.5 * clipF.z / clipF.w + 0.5;
    return;
  }
  discard;
}
#else
    if (pos.w < 0.5) {
      ivec2 lim = textureSize(exReusePos, 0) - 1;
      for (int k = 0; k < 8; k++) {
        ivec2 dq = k == 0 ? ivec2(1, 0) : k == 1 ? ivec2(-1, 0) : k == 2 ? ivec2(0, 1) : k == 3 ? ivec2(0, -1) : k == 4 ? ivec2(1, 1) : k == 5 ? ivec2(-1, -1) : k == 6 ? ivec2(1, -1) : ivec2(-1, 1);
        vec4 pn = texelFetch(exReusePos, clamp(q + dq, ivec2(0), lim), 0);
        bool dn = all(greaterThanEqual(pn.xyz, exDirtyLo)) && all(lessThanEqual(pn.xyz, exDirtyHi));
        if (pn.w > 0.5 && pn.w < 1.5 && !dn) { seedP[nSeed] = pn.xyz; nSeed++; }
      }
    }
  }
#ifdef EX_BAKE
  // (the surface bake, gpu/bake.js: the ray is not a pixel's but a sample's on the part, read from
  // two textures, its origin (w 0: none here) and its direction; the same march)
  vec4 bakeO = texelFetch(exBakeOrg, ivec2(gl_FragCoord.xy), 0);
  if (bakeO.w < 0.5) discard;
  vec3 o = bakeO.xyz;
  vec3 d = texelFetch(exBakeDir, ivec2(gl_FragCoord.xy), 0).xyz;
#else
  vec2 ndc = ((gl_FragCoord.xy - exViewport.xy) / exViewport.zw) * 2.0 - 1.0;
  vec3 o = exCam;
  // (by the camera's axes in the stock's frame, worked out in double precision on the page: an
  // inverse matrix in 32 bits here moved the ray some thousandths of a pixel)
  vec3 d = normalize(exRayF + ndc.x * exRayX + ndc.y * exRayY);
  if (exOrtho > 0.5) {
    o = exCam + ndc.x * exRayX + ndc.y * exRayY;
    d = normalize(exRayF);
  }
#endif
  // (counted from the ray's point nearest the stock's middle: small numbers)
  float tb = dot(exMid - o, d);
  o = o + d * tb;
  float t0 = -EX_INF, t1 = EX_INF;
  vec3 n0 = vec3(0.0);
  if (exRound.w > 0.0) {
    vec3 w = o - exRound.xyz;
    vec3 wp = w - exRoundAxis * dot(w, exRoundAxis), dp = d - exRoundAxis * dot(d, exRoundAxis);
    float a = dot(dp, dp), b = dot(wp, dp), c = dot(wp, wp) - exRound.w * exRound.w;
    if (a < 1e-12) {
      if (c > 0.0) discard;
    } else {
      float disc = b * b - a * c;
      if (disc < 0.0) discard;
      float q = sqrt(disc);
      t0 = (-b - q) / a;
      t1 = (-b + q) / a;
      n0 = normalize(wp + dp * t0);
    }
  }
  for (int k = 0; k < 32; k++) {
    if (k >= exPlaneCount) break;
    vec4 pl = exPlanes[k];
    float nd = dot(pl.xyz, d), side = pl.w - dot(pl.xyz, o);
    if (abs(nd) < 1e-12) {
      if (side < 0.0) discard;
      continue;
    }
    float tp = side / nd;
    if (nd < 0.0) {
      if (tp > t0) { t0 = tp; n0 = pl.xyz; }
    } else {
      t1 = min(t1, tp);
    }
  }
  // (from the near plane on: what is nearer the camera is cut away, as drawing clips it; the
  // camera inside the stock sees a flat cap there, not the solid it sits in)
#ifdef EX_BAKE
  // (from the sample's own start, exBakeReach mm at most: stock at the start is w 2, as the cap is)
  float tNear = -tb;
  t1 = min(t1, exBakeReach - tb);
#else
  float tNear = exNear / dot(d, exRayF) - tb;
#endif
  bool capped = false;
  if (tNear > t0) { t0 = tNear; n0 = -d; capped = true; }
  if (t0 >= t1) discard;
  float t = t0;
  bool seeded = false;
  if (nSeed >= 3) {
    float lo = EX_INF, hi = -EX_INF;
    for (int k = 0; k < 8; k++) {
      if (k >= nSeed) break;
      float tn = dot(seedP[k] - o, d);
      lo = min(lo, tn);
      hi = max(hi, tn);
    }
    // (the neighbours on one surface, near each other along the ray: started short of the
    // nearest by twice their spread and 50 microns more)
    float start = lo - 2.0 * (hi - lo) - 0.05;
    if (hi - lo < 0.5 + 0.02 * abs(lo) && start > t0 && start < t1) { t = start; seeded = true; }
  }
  int hitPiece = -1;
  vec3 n = n0;
  float eps = 3e-5 + 2e-7 * abs(t);
  exSteps = 0.0;
  exWork = 0.0;
  exWorkEnd = exWorkMax > 0.0 ? exWorkMax : 1e30;
  exOver = false;
  // (then a last look for its colour: the first operation to have cut within EX_COLOUR of the
  // surface there; see COLOUR_DEPTH in exact.rs)
  bool colourPass = false;
  int colourPiece = -1;
  float firstSeg = 0.0;
  bool gone = false;
  // the walk down the tree: the next node to look at (ni; -1: none left) and the pieces of the leaf
  // being looked through (lk to lend). With the nodes' skip links (N2.y: the node after one's
  // subtree; exact.rs's Node::skip) it needs no stack, so a ray stopped mid-walk keeps it whole
  int ni = -1, lk = 0, lend = 0;
  bool moved = false;
  bool mid = false;
  // (resumed, the holes' program only: the march as it was where it stopped. Not in the cast's own
  // program: FXC took 0.7 s longer over it. eps stays its start's, t0's)
#ifdef EX_HOLES
  int it0 = 0;
  if (exResume == 1) {
    ivec2 rq = ivec2(gl_FragCoord.xy);
    vec4 rn = texelFetch(exResumeNrm, rq, 0);
    vec4 rs = texelFetch(exResumeState, rq, 0);
    vec4 rp = texelFetch(exResumePos, rq, 0);
    t = rn.w;
    n = rn.xyz;
    hitPiece = int(rs.x);
    exSteps = rs.y;
    it0 = int(rs.y) - 1;
    if (rs.z > 3.5) {
      colourPass = true;
      colourPiece = int(rs.z) - 4;
      firstSeg = exFetch(exPieces, 4 * colourPiece + 1).w;
    } else {
      moved = mod(rs.z, 2.0) > 0.5;
      seeded = rs.z > 1.5;
    }
    ni = int(rp.x);
    lk = int(rp.y);
    lend = int(rp.z);
    mid = true;
  }
  // (the holes' program, resumed and played-on rays: the steps, the walk and the stretch in one
  // loop, a step begun where the walk before it ends; the same march, step for step, as the casts'
  // loops below. FXC takes about a second less over it than over three loops, its draws no slower)
  int it = it0;
  bool fresh = !mid;
  vec3 p = o + d * t + (colourPass ? n * EX_COLOUR : vec3(0.0));
  for (int guard = 0; guard < 1000000 * exLoop; guard++) {
    if (fresh) {
      if (it >= exMaxSteps + 1) break;
      fresh = false;
      exSteps += 1.0;
      if (exGridOn == 1 && !colourPass) {
        t = exThrough(o, d, t, t1);
        if (t >= t1) {
          if (exResume == 1) { gone = true; break; }
          discard;
        }
      }
      moved = false;
      ni = 0;
      lk = 0;
      lend = 0;
      p = o + d * t + (colourPass ? n * EX_COLOUR : vec3(0.0));
    }
    exWork += 1.0;
    if (exWork > exWorkEnd) break;
    if (lk < lend) {
      int pi = int(exPrim(lk));
      lk++;
      float sg = exFetch(exPieces, 4 * pi + 1).w;
      if (sg >= exCut) continue;
      if (colourPass && sg >= firstSeg) continue;
      // (tested in one place for both passes: the GPU's compiler inlines every call)
      float f = exHolds(pi, p, eps);
      if (f < 0.0) continue;
      if (colourPass) { firstSeg = sg; colourPiece = pi; continue; }
      // (past the point by more than eps)
      float b;
      vec3 nn;
      if (!exStretch(pi, f, o, d, b, nn) || !(b > t + eps)) continue;
      t = b;
      hitPiece = pi;
      n = -nn;
      moved = true;
      if (t >= t1) {
        // (out of the bar: the background. Resumed, its pixel written as nothing (w 0), as one
        // never drawn is: discarded, the march it was resumed from would stay, never done)
        if (exResume == 1) { gone = true; break; }
        discard;
      }
      p = o + d * t;
      continue;
    }
    if (ni < 0) {
      // (the walk done: the step's end, as the casts')
      if (colourPass) break;
      it++;
      fresh = true;
      if (!moved && seeded && hitPiece < 0) {
        // (its start in solid: the surface nearer; cast from the bar's entry)
        seeded = false;
        t = t0;
        continue;
      }
      if (!moved) {
        if (hitPiece < 0) break;
#if defined(EX_BAKE) && !defined(EX_BAKE_POINT)
        if (exBakeLate == 1) break;
#endif
        colourPass = true;
        colourPiece = hitPiece;
        firstSeg = exFetch(exPieces, 4 * hitPiece + 1).w;
      }
      continue;
    }
    vec4 N0 = exFetch(exNodes, 3 * ni);
    vec4 N1 = exFetch(exNodes, 3 * ni + 1);
    vec4 N2 = exFetch(exNodes, 3 * ni + 2);
    ni = int(N2.y);
    if (N2.x >= exCut) continue;
    if (any(lessThan(p, N0.xyz)) || any(greaterThan(p, N1.xyz))) continue;
    int first = int(N0.w), count = int(N1.w);
    // (children: the second's subtree first, then the first's)
    if (count == 0) { ni = first + 1; continue; }
    lk = first;
    lend = first + count;
  }
  // (out of the bar is the ray's end, whatever its work: a ray whose last stretch took it past
  // its budget and out of the bar kept as stopped was resumed from beyond the bar, where nothing
  // holds its point, and drawn as the stock there: a silhouette's pixel the stock in one cast and
  // the background in the same cast with no budget)
  exOver = exWork > exWorkEnd && !gone;
#else
  for (int it = 0; it < exMaxSteps + 1; it++) {
    if (!mid) {
      exSteps += 1.0;
      // (through what is known empty without looking at a piece: the surface is where it was)
      if (exGridOn == 1 && !colourPass) {
        t = exThrough(o, d, t, t1);
        if (t >= t1) {
          discard;
        }
      }
      moved = false;
      ni = 0;
      lk = 0;
      lend = 0;
    }
    mid = false;
    vec3 p = o + d * t + (colourPass ? n * EX_COLOUR : vec3(0.0));
    // one walk down the tree at the ray's point, moved on as soon as a piece holds it to where that
    // piece's stretch of the ray ends (stretch_end in exact.rs), the walk gone on from there; a walk
    // that moves it nowhere is the last. The colour pass: the first segment holding its point.
    // (a node or a piece a turn, stopped at a piece that holds the point, or at the budget. The
    // stretch worked out outside the walk: its code apart from the walk's, the GPU's registers not
    // taken by both at once, the longest tile 0.17 s where one loop takes 0.4 s; docs/gpu.md)
    for (int look = 0; look < 100000 * exLoop; look++) {
      int found = -1;
      float ff = 0.0;
      for (int guard = 0; guard < 100000 * exLoop; guard++) {
        exWork += 1.0;
        if (exWork > exWorkEnd) break;
        if (lk < lend) {
          int pi = int(exPrim(lk));
          lk++;
          float sg = exFetch(exPieces, 4 * pi + 1).w;
          if (sg >= exCut) continue;
          if (colourPass && sg >= firstSeg) continue;
          // (tested in one place for both passes: the GPU's compiler inlines every call)
          float f = exHolds(pi, p, eps);
          if (f < 0.0) continue;
          if (colourPass) { firstSeg = sg; colourPiece = pi; continue; }
          found = pi;
          ff = f;
          break;
        }
        if (ni < 0) break;
        vec4 N0 = exFetch(exNodes, 3 * ni);
        vec4 N1 = exFetch(exNodes, 3 * ni + 1);
        vec4 N2 = exFetch(exNodes, 3 * ni + 2);
        ni = int(N2.y);
        if (N2.x >= exCut) continue;
        if (any(lessThan(p, N0.xyz)) || any(greaterThan(p, N1.xyz))) continue;
        int first = int(N0.w), count = int(N1.w);
        // (children: the second's subtree first, then the first's)
        if (count == 0) { ni = first + 1; continue; }
        lk = first;
        lend = first + count;
      }
      if (found < 0) break;
      // (past the point by more than eps)
      float b;
      vec3 nn;
      if (!exStretch(found, ff, o, d, b, nn) || !(b > t + eps)) continue;
      t = b;
      hitPiece = found;
      n = -nn;
      moved = true;
      if (t >= t1) {
        // (out of the bar: the background. Resumed, its pixel written as nothing (w 0), as one
        // never drawn is: discarded, the march it was resumed from would stay, never done)
        discard;
      }
      p = o + d * t;
    }
    exOver = exWork > exWorkEnd;
    if (exOver || gone || colourPass) break;
    if (!moved && seeded && hitPiece < 0) {
      // (its start in solid: the surface nearer; cast from the bar's entry)
      seeded = false;
      t = t0;
      continue;
    }
    if (!moved) {
      if (hitPiece < 0) break;
      colourPass = true;
      colourPiece = hitPiece;
      firstSeg = exFetch(exPieces, 4 * hitPiece + 1).w;
      continue;
    }
  }
#endif
  if (exOver || gone) {
    // (stopped short: where it ends is not known; the far plane, marked, its march kept to go on
    // from where it stopped. Or resumed and out of the bar: nothing, w 0)
    exStopped = exOver;
    exStateC = vec4(float(hitPiece), exSteps, colourPass ? 4.0 + float(colourPiece) : (moved ? 1.0 : 0.0) + (seeded ? 2.0 : 0.0), 1.0);
    exNrmV = exOver ? vec4(n, t) : vec4(0.0);
    exPosV = exOver ? vec4(float(ni), float(lk), float(lend), 3.0) : vec4(0.0);
    exColor = vec3(0.0);
    exNormalView = vec3(0.0, 0.0, 1.0);
    exViewPos = vec3(0.0, 0.0, 1.0);
    exDepth = 1.0;
    return;
  }
  vec3 hitObj = o + d * t;
  // (w 2 on the near plane's cap: where the camera cuts the stock, its points the camera's own)
  exT = tb + t;
  exOp = 0.0;
  if (colourPiece >= 0) {
    float op = mod(exFetch(exPieces, 4 * colourPiece + 2).w, EX_OPW);
    exOp = op;
    exColor = texelFetch(exOps, ivec2(int(op), 0), 0).rgb;
  } else {
    exColor = texelFetch(exOps, ivec2(0, 0), 0).rgb;
  }
  // (material left: where it is not measured, the uncut stock's colour, as left3d's. The distance
  // to the part is kept with the operation's tag, in the point's w past its flag: what its colour
  // is worked out from as it is drawn, by whichever is shown)
  float leftD = 15.0;
  if (exLeftHere(hitObj)) leftD = exLeftAt(hitObj);
#if defined(EX_BAKE) && !defined(EX_BAKE_POINT)
  if (exBakeLate == 1 && colourPiece < 0 && hitPiece >= 0 && leftD < -exOvercut) {
    // (inside the part: the operation is wanted after all. Kept as a ray stopped at the start of its look for
    // it, the walk from the tree's root: a resumed draw makes it, as it goes on with any other)
    exStopped = true;
    exStateC = vec4(float(hitPiece), exSteps, 4.0 + float(hitPiece), 1.0);
    exNrmV = vec4(n, t);
    exPosV = vec4(0.0, 0.0, 0.0, 3.0);
    exColor = vec3(0.0);
    exNormalView = vec3(0.0, 0.0, 1.0);
    exViewPos = vec3(0.0, 0.0, 1.0);
    exDepth = 1.0;
    return;
  }
#endif
  // (inside the part where an intended feature cut it last, a knurl, an engraving: not an overcut)
  bool overcut = leftD < -exOvercut && texelFetch(exOps, ivec2(int(exOp), 0), 0).a > 0.5;
  if (leftD < 14.5) leftD = overcut ? EX_OVERCUT_TAG : clamp(leftD, 0.0, 14.0);
  if (exLeftMode == 1 && exPartCount > 0) {
    if (overcut) exColor = EX_FUCHSIA;
    else if (leftD < 14.5) exColor = exRamp((leftD - exLeftLo) / max(1e-6, exLeftHi - exLeftLo));
    else exColor = texelFetch(exOps, ivec2(0, 0), 0).rgb;
  }
  exNrmV = vec4(n, exOp + exPackN(exPartN));
  exPosV = vec4(hitObj, (capped && hitPiece < 0 ? 2.0 : 1.0) + leftD / 512.0);
  exNormalView = normalize(mat3(exMV) * n);
  exViewPos = -(exMV * vec4(hitObj, 1.0)).xyz;
  vec4 clip = exMVP * vec4(hitObj, 1.0);
  exDepth = 0.5 * clip.z / clip.w + 0.5;
}
#endif
#endif
`;

/** The exact stock: a three.js mesh (a box round the bar, its pixels ray-cast) in the part's
 *  frame. `data`: simExact's result. `opColor(tag)`: an operation's [r, g, b] (0: uncut). */
/** A target the cast draws into: its colour, its hit points, their normals and colours before
 *  lighting (all float), and its depth. */
/** (Mar, 2026-12-17: "a surface roughness estimate similar to material left") The surface finish
 *  view's bins (mm, the scallop's upper ends; the finish test's grades 5, 4 and 3 are the first
 *  three) and colours, smooth to rough; past the last, red; uncut (more than FINISH_UNCUT left in the
 *  valley under it), dark grey. The engine's `surface_finish` measures the same. */
export const FINISH_BINS = [0.005, 0.01, 0.02, 0.05, 0.1];
export const FINISH_COLORS = ["#2b6cb0", "#14a3c7", "#4caf50", "#e5c22e", "#f08a24", "#d0312d"];
export const FINISH_UNCUT_COLOR = "#5a5f68";
export const FINISH_UNCUT = 0.1;
/** How far round a point its scallop is looked for (mm): at least half a stepover. */
export const FINISH_WINDOW = 1.0;
const hexRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
/** The finish colouring's uniforms, the quad's: uFinish 1 colours it by the finish pass's picture
 *  (tFin), 0 leaves the material-left colours the cast drew. */
function finishUniforms(THREE) {
  return {
    uFinish: { value: 0 },
    tFin: { value: null },
    uFinMVP: { value: new THREE.Matrix4() },
    uFinBins: { value: [...FINISH_BINS] },
    uFinCols: { value: FINISH_COLORS.map((c) => new THREE.Vector3(...hexRgb(c))) },
    uFinUncutCol: { value: new THREE.Vector3(...hexRgb(FINISH_UNCUT_COLOR)) },
    uLeftLo: { value: 0 },
    uLeftHi: { value: 0.5 },
    // (EVALUATION, the surface bake, gpu/bake.js: 1, the Surface finish on and its bake not made yet: where no finish
    // colour is drawn, the stock in its plain colour (uPlainCol, the uncut stock's), lit as the cast lit it, not the
    // material-left colours standing in for the finish. Mar, 2026-12-25: nothing until the colours are ready)
    uPlain: { value: 0 },
    uPlainCol: { value: new THREE.Vector3(0.6, 0.6, 0.6) },
  };
}
// The surface finish of a shown pixel (the finish pass's, not the quad's: see FinishPass): its material left (kept in its point's w)
// goes from about 0 in a pass's valley to the cusp between two passes. Along four lines through it
// 45 degrees apart on the screen (at least uFinN samples each way, one every 4 pixels, up to 48,
// out to uFinR mm however close the view, 512 pixels at most), on its own surface (the part's normals within
// 60 degrees, the line ending where another face meets it), the scallop is the prominence of the hill the pixel stands on (its top less the
// higher of the valleys either side of it), the greatest on the four lines; a narrow rib of rest
// material shows on itself and its flanks only; a pixel in a valley reads the smaller hill beside it. A step to rest material the tool could not reach (a
// fillet, the end of the op) is monotone: no scallop. Samples with more than 0.5 mm left are
// plateaus, never valleys. Uncut: the valley under the pixel has more than uFinUncut left. Written
// as a number a pixel (the scallop in mm; -1 not on the part, 1e3 uncut) for the quad to colour, lit as
// the cast lit its material-left colour there. The same as surface_finish.rs measure_site.
/** A finish batch's time to aim for on the GPU's clock (ms). */
const FINISH_BATCH_MS = 25;
/** A fence is seen done up to this much (a frame) after the GPU is (ms). */
const FENCE_LATE_MS = 17;
const FINISH_LEFT_GLSL = `float exFinLeft(float w) {
  float base = w < 1.125 ? 1.0 : w < 1.3125 ? 1.25 : w < 1.5 ? 1.375 : 2.0;
  return (w - base) * 512.0;
}
`;
// What the quad does with the finish picture: the legend's colour of its number, lit as the cast
// lit the material-left colour there (the same ramp as the cast's, for the ratio of the luminances).
const FINISH_PAINT_GLSL = `uniform int uFinish;
uniform highp sampler2D tFin;
uniform mat4 uFinMVP;
uniform float uFinBins[5];
uniform vec3 uFinCols[6];
uniform vec3 uFinUncutCol;
uniform float uLeftLo;
uniform float uLeftHi;
uniform int uPlain;
uniform vec3 uPlainCol;
vec3 exFinRamp(float t) {
  t = clamp(t, 0.0, 1.0);
  vec3 s0 = vec3(40.0, 60.0, 200.0) / 255.0, s1 = vec3(30.0, 190.0, 210.0) / 255.0, s2 = vec3(240.0, 210.0, 40.0) / 255.0, s3 = vec3(210.0, 40.0, 40.0) / 255.0;
  float f = t * 3.0;
  if (f < 1.0) return mix(s0, s1, f);
  if (f < 2.0) return mix(s1, s2, f - 1.0);
  return mix(s2, s3, f - 2.0);
}
vec3 exFinishColor(float h, vec4 at, vec3 lit) {
  if (h < 0.0) return lit;
  vec3 c = uFinCols[5];
  if (h >= 999.0) c = uFinUncutCol;
  else for (int i = 4; i >= 0; i--) if (h <= uFinBins[i]) c = uFinCols[i];
  // (lit as the cast lit the material-left colour it drew here)
  vec3 L = vec3(0.2126, 0.7152, 0.0722);
  float shade = clamp(dot(lit, L) / max(1e-3, dot(exFinRamp((exFinLeft(at.w) - uLeftLo) / max(1e-6, uLeftHi - uLeftLo)), L)), 0.1, 1.6);
  return c * shade;
}
// (uPlain: the stock's plain colour where the cast drew a material-left colour, lit as it lit that; the uncut stock,
// past the part's ends, as it was drawn)
vec3 exPlainColor(vec4 at, vec3 lit) {
  float d = exFinLeft(at.w);
  if (d >= 14.5) return lit;
  vec3 L = vec3(0.2126, 0.7152, 0.0722);
  vec3 base = d >= 14.125 ? vec3(1.0, 0.0, 1.0) : exFinRamp((d - uLeftLo) / max(1e-6, uLeftHi - uLeftLo));
  return uPlainCol * clamp(dot(lit, L) / max(1e-3, dot(base, L)), 0.1, 1.6);
}`;
// The finish pass's walk: needs tPos, uMVP and FINISH_LEFT_GLSL before it.
const FINISH_WALK_GLSL = `uniform highp sampler2D tNrm;
// (the part's normal packed in the normal texture's w by the cast: see exPackN)
vec3 exFinPartN(float w) {
  float c = floor(w / 16384.0);
  if (c < 0.5) return vec3(0.0);
  vec2 e = vec2(floor(c / 32.0), mod(c, 32.0)) / 31.0 * 2.0 - 1.0;
  vec3 n = vec3(e, 1.0 - abs(e.x) - abs(e.y));
  if (n.z < 0.0) n.xy = (1.0 - abs(n.yx)) * vec2(n.x >= 0.0 ? 1.0 : -1.0, n.y >= 0.0 ? 1.0 : -1.0);
  return normalize(n);
}
uniform float uFinR;
uniform int uFinN;
uniform float uFinUncut;
vec2 exFinScreen(vec3 x) {
  vec4 c = uMVP * vec4(x, 1.0);
  return (c.xy / c.w * 0.5 + 0.5) * vec2(textureSize(tPos, 0));
}
// (-1: not on the part, its own colour kept; else the scallop, mm; 1e3: uncut)
float exFinishAt(ivec2 src, vec4 at) {
  float d0 = exFinLeft(at.w);
  if (d0 >= 14.125) return -1.0;
  vec4 nw0 = texelFetch(tNrm, src, 0);
  // (the part's normal at the pixel's nearest point: the face it is on; and the stock's own normal)
  vec3 p0 = exFinPartN(nw0.w), n0 = nw0.xyz;
  // (the pixel's nearest part is another face than its stock's own, 60 degrees or more apart, as beside
  // a wall, or a riser cut by a flat tool: its own face is not known here, and a line built round it
  // would have an invented peak. Uncut where it has 0.1 mm or more left, else not measured: its own
  // colour kept. The CPU's site is on a face of its own, whose normal the line is kept to; the two differ
  // beside a wall)
  if (dot(p0, n0) < 0.5) return d0 >= uFinUncut ? 1e3 : -1.0;
  vec2 s0 = exFinScreen(at.xyz);
  float rpx = max(max(length(exFinScreen(at.xyz + vec3(uFinR, 0.0, 0.0)) - s0), length(exFinScreen(at.xyz + vec3(0.0, uFinR, 0.0)) - s0)), length(exFinScreen(at.xyz + vec3(0.0, 0.0, uFinR)) - s0));
  rpx = clamp(rpx, 1.0, 512.0);
  int nS = int(clamp(ceil(rpx / 4.0), float(uFinN), 48.0));
  ivec2 lim = textureSize(tPos, 0) - 1;
  // (the site itself sits at its place in each line; more than 0.5 mm left is a plateau, never a
  // valley; -0.02: the simulation's tolerance, an overcut's depth is not a scallop)
  float dc = clamp(d0, -0.02, 0.5);
  float scallop = 0.0, base = 1e9;
  float ln[97];
  for (int k = 0; k < 4; k++) {
    vec2 dir = k == 0 ? vec2(1.0, 0.0) : k == 1 ? vec2(0.0, 1.0) : k == 2 ? vec2(0.70710678, 0.70710678) : vec2(0.70710678, -0.70710678);
    int cnt = 0, ci = 0;
    // (another face ended the line on this side of the site)
    bool edB = false, edA = false;
    // (bounds the compiler cannot know: not unrolled)
    for (int j = -nS; j <= nS; j++) {
      if (j == 0) {
        ci = cnt;
        ln[cnt++] = dc;
        continue;
      }
      ivec2 q = src + ivec2(round(dir * rpx * float(j) / float(nS)));
      if (any(lessThan(q, ivec2(0))) || any(greaterThan(q, lim))) continue;
      vec4 pn = texelFetch(tPos, q, 0);
      if (pn.w < 0.5 || pn.w > 2.5 || distance(pn.xyz, at.xyz) > uFinR) continue;
      float dn = exFinLeft(pn.w);
      // (14.5 and up: not measured, skipped as on the CPU; 14.25: an overcut, a valley at -0.02 as the
      // CPU's -tol; else more than 0.5 mm left is a plateau. The centre pixel: overcut or unmeasured
      // is already returned -1 above, its own colour kept)
      if (dn >= 14.5) continue;
      // (another face's: its nearest part normal 60 degrees or more off the site's. The line ends
      // there, as on the CPU: what lies beyond is another surface's, and joining it to this side's
      // would read rest material beside a wall as a cusp between two valleys. The samples this side
      // had so far are dropped, those beyond not taken)
      vec3 qp = exFinPartN(texelFetch(tNrm, q, 0).w);
      if (dot(qp, qp) < 0.5) continue;
      if (dot(qp, p0) < 0.5) {
        if (j < 0) {
          cnt = 0;
          edB = true;
          continue;
        }
        edA = true;
        break;
      }
      ln[cnt++] = dn >= 14.125 ? -0.02 : clamp(dn, -0.02, 0.5);
    }
    // (the hill the site stands on: from it, outward each way over its flank to the hill's top and
    // down to the first valley, a rise of more than 0.2 um after the descent being the next hill's
    // foot; its prominence is its top less the higher valley. A site in a valley (neither walk goes
    // down first: its local lowest, or a flat floor) reads the smaller of the two hills beside it.
    // A step to rest material has none (the window ends while climbing: its last sample is the
    // valley), and a narrow rib shows on itself only. The valley under the site: the higher of the
    // lowest values either side of it, over the whole line. The same as surface_finish.rs)
    float topR = dc, lowR = dc, topL = dc, lowL = dc, minB = dc, minA = dc;
    bool dnR = false, dnL = false;
    int fstR = 0, fstL = 0;
    float refR = dc, refL = dc;
    int flR = 0, flL = 0;
    for (int i = ci + 1; i < cnt; i++) {
      float v = ln[i];
      if (fstR == 0 && abs(v - dc) > 0.0002) fstR = v < dc ? -1 : 1;
      if (!dnR) {
        // (a rise after a flat run of five samples: a hill of its own, not this one's flank)
        if (v > refR + 0.0002) {
          if (flR >= 5) break;
          refR = v;
          flR = 0;
        } else if (v >= refR - 0.0002) flR++;
        else flR = 0;
        topR = max(topR, v);
        lowR = v;
        dnR = v < topR - 0.0002;
      } else if (v <= lowR + 0.0002) lowR = min(lowR, v);
      else break;
    }
    for (int i = ci + 1; i < cnt; i++) minA = min(minA, ln[i]);
    for (int i = ci - 1; i >= 0; i--) {
      float v = ln[i];
      if (fstL == 0 && abs(v - dc) > 0.0002) fstL = v < dc ? -1 : 1;
      if (!dnL) {
        // (a rise after a flat run of five samples: a hill of its own, not this one's flank)
        if (v > refL + 0.0002) {
          if (flL >= 5) break;
          refL = v;
          flL = 0;
        } else if (v >= refL - 0.0002) flL++;
        else flL = 0;
        topL = max(topL, v);
        lowL = v;
        dnL = v < topL - 0.0002;
      } else if (v <= lowL + 0.0002) lowL = min(lowL, v);
      else break;
    }
    for (int i = ci - 1; i >= 0; i--) minB = min(minB, ln[i]);
    float hl = topL - max(dc, lowL), hr = topR - max(dc, lowR);
    float hill;
    // (a side with no samples, or ended by another face, has no hill of its own)
    bool hasL = ci > 0 && !edB, hasR = ci < cnt - 1 && !edA;
    if (fstL >= 0 && fstR >= 0) hill = hasL == hasR ? min(hl, hr) : hasR ? hr : hl;
    else hill = max(topL, topR) - max(lowL, lowR);
    scallop = max(scallop, max(hill, 0.0));
    base = min(base, max(minB, minA));
  }
  // (the valley under the site higher than uFinUncut: rest material or all stock, uncut)
  return base > uFinUncut ? 1e3 : scallop;
}
`;

export function castTarget(THREE, w, h) {
  const rt = new THREE.WebGLMultipleRenderTargets(w, h, 3, { type: THREE.FloatType, depthTexture: new THREE.DepthTexture(w, h) });
  for (const t of rt.texture) t.type = THREE.FloatType;
  return rt;
}
/** Whether a stock is narrower along Y than half its length. */
const stockThin = (lo, hi, k) => hi[k] - lo[k] < 0.5 * (hi[0] - lo[0]);
/** A moving frame's batch: about this long on the GPU (ms). */
const MOVE_MS = 60;
/** 16 rows never timed yet are taken as (ms); and the most a batch may come to, its rows' times one
 *  after another. */
const BAND_MS = 100;
const MOST_MS = 200;
/** The fewest rows in one. */
const MIN_ROWS = 16;
/** The most work one ray may do in a draw of the picture's tiles (exWorkMax: poses of a tool tried,
 *  stretches' spans worked out, tree nodes and pieces looked at; 0: no end; a test may set
 *  globalThis.__marcam.exactWorkMax before the stock is made); a ray stopped there, anywhere in its
 *  walk, is resumed by later draws (resumeStep). Mar's impeller (RTX 5080), the march of phase 2:
 *  uncapped, one draw took 1.6 s (v2.0.0), near the driver's 2 s reset; at 20,000 the longest tile
 *  draw is 0.18 s and about a fifth of its rays stop, at 80,000 0.5 s and 2%: the resumed rays'
 *  draws, one a round over all of them, are the quicker way to the end. */
export const WORK_MAX = 20000;
/** What one resumed tile's draw is taken to cost before one has been timed (ms). */
const RESUME_DRAW_MS = 15;
/** A batch of resumed draws is sized to take about this long on the GPU (ms): tiles at one pass each
 *  while more are live than fit, else passes over them. It was 250 to 500 ms, and after a turn the
 *  frames took 0.4 to 1.0 s (2560x1440, RTX 5080); the last few rays take the same passes in more,
 *  shorter batches. */
const RESUME_MS = 40;
/** The most work one resumed ray does in a draw (exWorkMax; WORK_MAX for a cast's): a tile's draw of the
 *  rays still going took up to 100 ms at 2126 x 1180 (the knob, RTX 5080) at 20,000 each, whatever
 *  the batch: at 2,000 each batch of draws is short, a ray's march goes on over more passes (each
 *  from where the last stopped it: the same march, the same picture). */
const RESUME_WORK = 2000;
/** The most pixels one draw of the sharp picture's programs covers: a tile's (128 x 128). Each ray
 *  in it does WORK_MAX of work at most, so no draw is longer than the longest tile, at any size of
 *  the view (a draw past the driver's 2 s resets the GPU: Mar's PC reset twice, 2026-12-11/12, the
 *  resumed rays' one draw over all their tiles at 4 times WORK_MAX the likeliest). */
const DRAW_PIXELS = 128 * 128;
/** A band's stretch along the view (pixels): half a tile's pixels a draw, 16 rows of 512 (on the
 *  RTX 5080 a stretch of 1,024 across the impeller's blades took 0.42 s against its longest tile's
 *  0.21 s: a band is mostly blade where a tile is not). */
const BAND_WIDE = 512;
/** A moving frame's rays: this much work each a draw (exWorkMax; a test may set
 *  globalThis.__marcam.exactMoveWork). A ray stopped there is resumed, a round a tick, before the
 *  frame is shown (moveRound): the moving picture exact, as sharp as at rest, each of its draws short
 *  (Mar, 2026-12-11: sharp, the slow pixels carried over, rather than a coarser picture). */
const MOVE_WORK = 5000;
const moveWork = () => globalThis.__marcam?.exactMoveWork ?? MOVE_WORK;
/** Every draw's rays' work scaled down (workScale, 1/64 to 1) while a batch on the GPU takes over
 *  DRAW_HI ms and back up under DRAW_LO: the longest draw well short of the driver's 2 s reset at
 *  any size of view, on any GPU (the rays stopped sooner are resumed: the picture the same). Begun
 *  at WORK_START. (Mar's impeller, 2026-12-11, a 1400x900 view: one draw of the holes' took 1.1 s
 *  on the GPU's clock, and a tile 0.65 to 0.8 s.) */
const DRAW_HI = 120;
const DRAW_LO = 40;
const WORK_START = 0.5;
/** A frame of a view gone by with more than this to go (ms, as estimated): dropped. */
const STALE_MS = 300;
/** The resolution of the picture (Material left's Resolution slider): the share of the view's
 *  pixels along a side that is cast (1: every pixel, the default: nothing changes); the picture is
 *  shown stretched to the view, as a target of another size is. 0.2 to 1. */
const clampRes = (x) => (x > 0 ? Math.min(1, Math.max(0.2, +x)) : 1);
/** A target's colour texture (a cast target's first). */
const colorOf = (rt) => (Array.isArray(rt.texture) ? rt.texture[0] : rt.texture);

export class ExactStock {
  constructor(THREE, data, opColor) {
    this.THREE = THREE;
    // (the operations whose cuts into the part are intended, a knurl's, an engraving's: never an
    // overcut; their colour's w 0 in exOps)
    this.intended = new Set(data.intended || []);
    this.count = data.count;
    const pieces = floats(data.pieces);
    const nodes = floats(data.nodes);
    const prims = floats(data.prims);
    this.textures = [dataTexture(THREE, pieces), dataTexture(THREE, nodes), dataTexture(THREE, prims)];
    // (the empty cells, asked of the engine once the first picture is drawn: see setGrid)
    this.grid = null;
    this.base = data.stock.base || 0;
    // (each segment's box: where playing it changes the stock)
    this.segBoxes = data.seg_boxes ? floats(data.seg_boxes) : null;
    // (what it was made from, for whoever looks: the tests)
    this.data = { pieces, nodes, prims, tools: data.tools, stock: data.stock, count: data.count };
    const stock = data.stock;
    const planes = new Array(32).fill(null).map((_, k) => new THREE.Vector4(...(stock.planes[k] || [0, 0, 0, 0])));
    const frames = new Array(8).fill(null).map((_, k) => {
      const f = stock.frames[k];
      const M = new THREE.Matrix4();
      return f ? M.set(f[0], f[1], f[2], f[9], f[3], f[4], f[5], f[10], f[6], f[7], f[8], f[11], 0, 0, 0, 1) : M;
    });
    this.maxTag = 0;
    for (let i = 0; i < data.count; i++) {
      const tag = pieces[16 * i + 11] % 65536;
      // (the cast keeps the part's normal above the operation tag in one float: 16384 operations)
      if (tag >= 16384) console.warn("exact: operation tag", tag, "is over 16383; its colour is another operation's");
      this.maxTag = Math.max(this.maxTag, tag % 16384);
    }
    const tools = new Array(32).fill(null).map(() => new THREE.Vector4());
    (data.tools || []).slice(0, 32).forEach((t, i) => tools[i].set(t[0], t[1], t[2], t[3] || 0));
    this.opsTex = null;
    // (the part, for material left: its triangles and the hierarchy over them)
    const pn = data.part_nodes ? floats(data.part_nodes) : new Float32Array(8);
    const pt = data.part_tris ? floats(data.part_tris) : new Float32Array(12);
    this.partTextures = [dataTexture(THREE, pn), dataTexture(THREE, pt), dataTexture(THREE, partSkips(pn))];
    const partCount = pt.length / 12;
    // (the part's triangles as the cast has them, for the surface bake: gpu/bake.js)
    this.part = { tris: data.part_x ? pt : new Float32Array(0), sign: data.part_sign ?? 1 };
    const u = (this.uniforms = {
      exLeftMode: { value: 0 },
      exNoFill: { value: 0 },
      exLeftLo: { value: 0 },
      exLeftHi: { value: 0.5 },
      exLeftR: { value: 2 },
      exOvercut: { value: overcut.mm },
      exPartNodes: { value: this.partTextures[0] },
      exPartTris: { value: this.partTextures[1] },
      exPartSkip: { value: this.partTextures[2] },
      exPartX: { value: new THREE.Vector2(...(data.part_x || [0, 0])) },
      exPartSign: { value: data.part_sign ?? 1 },
      exPartCount: { value: data.part_x ? partCount : 0 },
      exRayF: { value: new THREE.Vector3(0, 0, -1) },
      exRayX: { value: new THREE.Vector3(1, 0, 0) },
      exRayY: { value: new THREE.Vector3(0, 1, 0) },
      exNear: { value: 0.1 },
      exOrtho: { value: 0 },
      exReuse: { value: 0 },
      exIdentity: { value: 0 },
      exBgMask: { value: null },
      exBgOn: { value: 0 },
      exSkip: { value: new THREE.Vector4(0, 0, 0, 0) },
      exFrame: { value: 0 },
      exReuseColor: { value: null },
      exReuseDepth: { value: null },
      exReusePos: { value: null },
      exDirtyLo: { value: new THREE.Vector3(1, 1, 1) },
      exDirtyHi: { value: new THREE.Vector3(-1, -1, -1) },
      exGrid: { value: this.grid },
      exGridLo: { value: new THREE.Vector3() },
      exGridH: { value: 1 },
      exGridOn: { value: 0 },
      exPieces: { value: this.textures[0] },
      exNodes: { value: this.textures[1] },
      exPrims: { value: this.textures[2] },
      exOps: { value: null },
      exTools: { value: tools },
      exPlanes: { value: planes },
      exPlaneCount: { value: Math.min(32, stock.planes.length) },
      exRound: { value: stock.round ? new THREE.Vector4(...stock.round[0], stock.round[2]) : new THREE.Vector4(0, 0, 0, -1) },
      exRoundAxis: { value: new THREE.Vector3(...(stock.round ? stock.round[1] : [1, 0, 0])) },
      exMid: { value: new THREE.Vector3(...[0, 1, 2].map((k) => 0.5 * (stock.lo[k] + stock.hi[k]))) },
      exFrames: { value: frames },
      exLeftUnder: { value: data.left_under ? 1 : 0 },
      exCut: { value: 0 },
      exOpCount: { value: 0 },
      exMVP: { value: new THREE.Matrix4() },
      exMV: { value: new THREE.Matrix4() },
      exCam: { value: new THREE.Vector3() },
      exViewport: { value: new THREE.Vector4() },
      exMaxSteps: { value: 256 },
      exWorkMax: { value: globalThis.__marcam?.exactWorkMax ?? WORK_MAX },
      exResume: { value: 0 },
      exResumeNrm: { value: null },
      exResumeState: { value: null },
      exResumePos: { value: null },
      exLoop: { value: 1 },
    });
    this.recolor(opColor);
    // three programs of one shader: the cast (a whole view, at rest), the moved samples' (no ray
    // in it: relit, the rest discarded) and the holes' (the pixels no sample landed in, a ray
    // each): a branch round the ray in one program was not taken on this GPU, every pixel paying
    // for the ray. The holes are drawn view-wide at the far plane where the depth is still its
    // clear, every pixel that wants no ray marked nearer first (a pass of its own): turned away
    // before the program is run, as it writes no depth. (They were points: a pixel a point is
    // shaded as four, and half a million points a frame cost 20 ms with no ray in them.)
    const variant = (kind) => {
      const m = new THREE.MeshStandardMaterial({ roughness: 0.55, metalness: 0.15, side: THREE.BackSide });
      m.onBeforeCompile = (sh) => build(sh, kind);
      if (kind) m.defines = { [kind]: 1 };
      m.customProgramCacheKey = () => `marcam-exact-stock${kind ? "-" + kind : ""}`;
      return m;
    };
    const build = (sh, kind) => {
      Object.assign(sh.uniforms, u);
      if (kind === "EX_HOLES") sh.vertexShader = sh.vertexShader.replace("void main() {", "void main() {\n  gl_Position = vec4(position.xy, 1.0, 1.0);\n  return;");
      sh.fragmentShader = sh.fragmentShader
        .replace("#include <common>", "#include <common>\n" + CAST)
        .replace("void main() {", "void main() {\n\texactCast();")
        .replace("#include <color_fragment>", "#include <color_fragment>\n\tdiffuseColor.rgb = exColor;")
        .replace("#include <normal_fragment_begin>", "#include <normal_fragment_begin>\n\tnormal = exNormalView;\n\tnonPerturbedNormal = exNormalView;")
        .replace("#include <lights_fragment_begin>", THREE.ShaderChunk.lights_fragment_begin.replaceAll("vViewPosition", "exViewPos"))
        .replace("#include <dithering_fragment>", "#include <dithering_fragment>\n\tif (exReused) gl_FragColor = vec4(exReuseCol, 1.0);\n\tif (exStopped) gl_FragColor = exStateC;\n\texPosOut = exPosV;\n\texNrmOut = exNrmV;\n#ifndef EX_HOLES\n\tgl_FragDepth = exDepth;\n#endif");
    };
    const mat = variant(null);
    this.matReuse = variant("EX_REUSE_ONLY");
    this.matHoles = variant("EX_HOLES");
    this.matHoles.side = THREE.DoubleSide;
    this.matHoles.depthFunc = THREE.EqualDepth;
    this.matHoles.depthWrite = false;
    // (where no ray is wanted: a sample landed there, or one within 2 pixels stands for it, the
    // same rule as the fill's, or background the stock cannot have come to (a sixteenth of it
    // looked at each frame all the same, for what was thinner than a pixel))
    this.matMark = new THREE.ShaderMaterial({
      glslVersion: THREE.GLSL3,
      uniforms: u,
      depthTest: true,
      depthFunc: THREE.AlwaysDepth,
      depthWrite: true,
      colorWrite: false,
      vertexShader: "void main() { gl_Position = vec4(position.xy, 0.0, 1.0); }",
      fragmentShader: `uniform highp sampler2D exReuseDepth;
uniform highp sampler2D exReusePos;
uniform vec3 exDirtyLo;
uniform vec3 exDirtyHi;
uniform int exNoFill;
uniform int exIdentity;
// (blocks of 4 pixels round which, as far as anything moved, the frame before had stock)
uniform highp sampler2D exBgMask;
uniform int exBgOn;
uniform int exFrame;
layout(location = 0) out highp vec4 pcOut;
layout(location = 1) out highp vec4 pcPos;
layout(location = 2) out highp vec4 pcNrm;
void main() {
  ivec2 q = ivec2(gl_FragCoord.xy);
  float z = texelFetch(exReuseDepth, q, 0).x;
  vec4 pos = texelFetch(exReusePos, q, 0);
  bool dirty = all(greaterThanEqual(pos.xyz, exDirtyLo)) && all(lessThanEqual(pos.xyz, exDirtyHi));
  bool near = z < 1.0 && pos.w > 0.5 && (pos.w < 1.5 || (exIdentity == 1 && pos.w < 2.5)) && !dirty;
  if (!near && exNoFill == 0 && !(pos.w > 0.5 && dirty)) {
    ivec2 lim = textureSize(exReusePos, 0) - 1;
    bool hl = false, hr = false, hu = false, hd = false;
    for (int j = -2; j <= 2; j++)
      for (int i = -2; i <= 2; i++) {
        if ((i == 0) == (j == 0)) continue;
        ivec2 qn = clamp(q + ivec2(i, j), ivec2(0), lim);
        if (qn != q + ivec2(i, j)) continue;
        vec4 pn = texelFetch(exReusePos, qn, 0);
        if (pn.w > 0.5 && pn.w < 1.5 && texelFetch(exReuseDepth, qn, 0).x < 1.0 && !(all(greaterThanEqual(pn.xyz, exDirtyLo)) && all(lessThanEqual(pn.xyz, exDirtyHi)))) {
          if (j == 0 && i < 0) hl = true;
          if (j == 0 && i > 0) hr = true;
          if (i == 0 && j < 0) hd = true;
          if (i == 0 && j > 0) hu = true;
        }
      }
    near = near || (hl && hr && hu && hd);
  }
  if (!near && exBgOn == 1 && texelFetch(exBgMask, q / 4, 0).x < 0.5 && ((q.x + 7 * q.y + exFrame) & 15) != 0) near = true;
  if (!near) discard;
  pcOut = vec4(0.0);
  pcPos = vec4(0.0);
  pcNrm = vec4(0.0);
  gl_FragDepth = 0.5;
}`,
    });
    this.markScene = new THREE.Scene();
    const markQuad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), this.matMark);
    markQuad.frustumCulled = false;
    this.markScene.add(markQuad);
    // the rays stopped at their budget, resumed (see resumeStep): the picture's targets copied (a
    // target is not read where it is drawn), every pixel whose ray is done marked nearer in its depth,
    // the rest (at the far plane still) looked for a tile at a time, and only they cast on
    const quadScene = (fs, opts = {}) => {
      const m = new THREE.ShaderMaterial({
        glslVersion: THREE.GLSL3,
        uniforms: { tC: { value: null }, tP: { value: null }, tN: { value: null } },
        vertexShader: `void main() { gl_Position = vec4(position.xy, ${opts.far ? "1.0" : "0.0"}, 1.0); }`,
        // (every target the cast draws into has three: one output each, or the browser refuses the draw)
        fragmentShader: `uniform highp sampler2D tC;
uniform highp sampler2D tP;
uniform highp sampler2D tN;
layout(location = 0) out highp vec4 rC;
layout(location = 1) out highp vec4 rP;
layout(location = 2) out highp vec4 rN;
void main() {
  ivec2 q = ivec2(gl_FragCoord.xy);
  ${fs}
}`,
        depthTest: true,
        ...opts.mat,
      });
      const q = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), m);
      q.frustumCulled = false;
      const sc = new THREE.Scene();
      sc.add(q);
      return { sc, m };
    };
    this.resumeCopy = quadScene("rC = texelFetch(tC, q, 0); rP = texelFetch(tP, q, 0); rN = texelFetch(tN, q, 0);", { mat: { depthTest: false, depthWrite: false } });
    this.resumeMark = quadScene("if (texelFetch(tP, q, 0).w > 2.75) discard; rC = vec4(0.0); rP = vec4(0.0); rN = vec4(0.0); gl_FragDepth = 0.5;", { mat: { depthFunc: THREE.AlwaysDepth, depthWrite: true, colorWrite: false } });
    this.resumeCount = quadScene("rC = vec4(0.0); rP = vec4(0.0); rN = vec4(0.0);", { far: true, mat: { depthFunc: THREE.EqualDepth, depthWrite: false, colorWrite: false } });
    const { lo: bl, hi: bh } = stock;
    this.barLo = bl;
    this.barHi = bh;
    const geo = new THREE.BoxGeometry(bh[0] - bl[0] + 2, bh[1] - bl[1] + 2, bh[2] - bl[2] + 2).translate((bl[0] + bh[0]) / 2, (bl[1] + bh[1]) / 2, (bl[2] + bh[2]) / 2);
    const mesh = (this.mesh = new THREE.Mesh(geo, mat));
    mesh.userData.exactStock = true;
    mesh.frustumCulled = false;
    // the exact view, once drawn whole, in the main scene: its colour and depth as drawn
    this.quadMat = new THREE.ShaderMaterial({
      glslVersion: THREE.GLSL3,
      uniforms: { tColor: { value: null }, tPos: { value: null }, uMVP: { value: new THREE.Matrix4() }, uScale: { value: new THREE.Vector2(1, 1) }, uSize: { value: new THREE.Vector2(1, 1) }, uFill: { value: 4 }, ...finishUniforms(THREE) },
      vertexShader: "void main() { gl_Position = vec4(position.xy, 0.0, 1.0); }",
      // (its depth where its points are in the view it was drawn for)
      fragmentShader: `uniform sampler2D tColor;
uniform highp sampler2D tPos;
uniform mat4 uMVP;
uniform vec2 uScale;
uniform vec2 uSize;
uniform int uFill;
${FINISH_LEFT_GLSL}
${FINISH_PAINT_GLSL}
layout(location = 0) out highp vec4 pcOut;
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy * uScale);
  vec4 at = texelFetch(tPos, p, 0);
  if (at.w < 0.5) discard;
  // (a ray stopped short, w 3: its nearest exact neighbour within 4 pixels shown for it; none, nothing)
  ivec2 src = p;
  if (at.w > 2.75) {
    ivec2 lim = textureSize(tPos, 0) - 1;
    int best = 1000;
    // (bounds the compiler cannot know: not unrolled, 81 times over, at load)
    for (int j = -uFill; j <= uFill; j++)
      for (int i = -uFill; i <= uFill; i++) {
        ivec2 qn = p + ivec2(i, j);
        if (any(lessThan(qn, ivec2(0))) || any(greaterThan(qn, lim))) continue;
        vec4 pn = texelFetch(tPos, qn, 0);
        if (pn.w < 0.5 || pn.w > 2.5 || i * i + j * j >= best) continue;
        best = i * i + j * j;
        src = qn;
        at = pn;
      }
    if (best == 1000) discard;
  }
  vec4 clip = uMVP * vec4(at.xyz, 1.0);
  float z = clamp(0.5 * clip.z / clip.w + 0.5, 0.0, 0.999999);
  vec4 c = texelFetch(tColor, src, 0);
  bool painted = false;
  if (uFinish == 1) {
    float fh = texelFetch(tFin, p, 0).a;
    if (fh >= 0.0) { c.rgb = exFinishColor(fh, at, c.rgb); painted = true; }
  } else if (uFinish == 2) {
    // (the finish picture of another view: where this sample's point falls in it, taken if the point
    // stored there is this one, within three of this view's pixels' size here, so another surface
    // behind or newly shown keeps the cast's colours)
    vec4 fc = uFinMVP * vec4(at.xyz, 1.0);
    vec2 fs = (fc.xy / fc.w * 0.5 + 0.5) * vec2(textureSize(tFin, 0));
    // (range-checked as floats: a point far off the finish view must not wrap in the integer conversion)
    if (fc.w > 0.0 && all(greaterThanEqual(fs, vec2(0.0))) && all(lessThan(fs, vec2(textureSize(tFin, 0))))) {
      vec4 fp = texelFetch(tFin, ivec2(fs), 0);
      ivec2 lim = textureSize(tPos, 0) - 1;
      vec4 pa = texelFetch(tPos, min(p + ivec2(1, 0), lim), 0), pb = texelFetch(tPos, min(p + ivec2(0, 1), lim), 0);
      // (this view's pixel here: the nearer of the two neighbours that are on the part, never the span of
      // an edge, where one neighbour is the surface behind; and the finish view's, that picture's pixel
      // there (2 w over the scale of its projection and its width), so that a zoom in still finds it)
      float d = 1e9;
      if (pa.w > 0.5 && pa.w < 2.5) d = min(d, distance(pa.xyz, at.xyz));
      if (pb.w > 0.5 && pb.w < 2.5) d = min(d, distance(pb.xyz, at.xyz));
      float fpx = 2.0 * fc.w / (length(vec3(uFinMVP[0][0], uFinMVP[1][0], uFinMVP[2][0])) * float(textureSize(tFin, 0).x));
      float tol = 0.03 + 1.5 * fpx;
      if (d < 1e8) tol = max(tol, 3.0 * d + 1.5 * fpx);
      if (fp.a >= 0.0 && distance(fp.xyz, at.xyz) <= tol) { c.rgb = exFinishColor(fp.a, at, c.rgb); painted = true; }
    }
  }
  if (uPlain == 1 && !painted) c.rgb = exPlainColor(at, c.rgb);
  pcOut = linearToOutputTexel(vec4(c.rgb, 1.0));
  gl_FragDepth = z;
}`,
    });
    this.quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), this.quadMat);
    this.finishPass = null;
    this.quad.frustumCulled = false;
    this.quad.userData.exactStock = true;
    this.quad.visible = false;
    const mvp = new THREE.Matrix4(), mv = new THREE.Matrix4(), inv = new THREE.Matrix4(), vp = new THREE.Vector4();
    mesh.onBeforeRender = (renderer, scene, camera) => {
      mv.multiplyMatrices(camera.matrixWorldInverse, mesh.matrixWorld);
      mvp.multiplyMatrices(camera.projectionMatrix, mv);
      inv.copy(mvp).invert();
      u.exMV.value.copy(mv);
      u.exMVP.value.copy(mvp);
      // (the view's axes in the stock's frame: its forward (unit), and what a whole half view
      // across and up adds to it)
      {
        const e = mv.elements, pm = camera.projectionMatrix.elements;
        // (the rows of the view-from-stock rotation: the view's axes in the stock's frame)
        const ax = [e[0], e[4], e[8]], ay = [e[1], e[5], e[9]], az = [e[2], e[6], e[10]];
        u.exRayX.value.set(ax[0], ax[1], ax[2]).multiplyScalar(1 / pm[0]);
        u.exRayY.value.set(ay[0], ay[1], ay[2]).multiplyScalar(1 / pm[5]);
        u.exRayF.value.set(-az[0] + (pm[8] / pm[0]) * ax[0] + (pm[9] / pm[5]) * ay[0], -az[1] + (pm[8] / pm[0]) * ax[1] + (pm[9] / pm[5]) * ay[1], -az[2] + (pm[8] / pm[0]) * ax[2] + (pm[9] / pm[5]) * ay[2]);
        u.exNear.value = camera.near;
        u.exOrtho.value = camera.isOrthographicCamera ? 1 : 0;
      }
      u.exCam.value.setFromMatrixPosition(camera.matrixWorld).applyMatrix4(inv.copy(mesh.matrixWorld).invert());
      inv.copy(mvp).invert();
      renderer.getCurrentViewport(vp);
      u.exViewport.value.copy(vp);
    };
  }

  /** Its program built without holding the page (the GPU's compiler takes seconds the first
   *  time on Windows; then the browser keeps it): resolves when it can be drawn. The mesh is
   *  not to be drawn before (a draw would build it there and then, the page stopped meanwhile). */
  compile(renderer, camera, scene) {
    const THREE = this.THREE;
    this.lights(scene);
    this.mesh.visible = true;
    // (the quad that shows it in the main scene, for the screen, built here too: built at its
    // first draw, the page waited there for the GPU)
    const shown = this.quad.visible;
    this.quad.visible = true;
    const q = renderer.compileAsync(this.quad, camera, scene);
    this.quad.visible = shown;
    // (built for where it is drawn, its own target: the program for the screen is another)
    const rt = castTarget(THREE, 1, 1);
    const prev = renderer.getRenderTarget();
    renderer.setRenderTarget(rt);
    const tc = performance.now();
    const p = Promise.all([q, ...[this.scene, this.reuseScene, this.holeScene].map((sc) => renderer.compileAsync(sc, camera))]);
    renderer.setRenderTarget(prev);
    return p.then(async (x) => {
      ((globalThis.__marcam ||= {}).exactBuildLog ||= []).push({ at: Math.round(tc), ms: Math.round(performance.now() - tc), stub: this === ExactStock.stub });
      await this.warmDraw(renderer, camera, rt);
      rt.dispose();
      // (the surface finish's pass, built after those, one program at a time: its first draw, asked of the
      // GPU while it still builds the cast's, would stop the page as that one did; not waited for: the
      // quad is shown without it, and the first Finish toggle finds it built, or shows Material left's
      // colours until it is)
      this.prepareFinish(renderer);
      return x;
    });
  }

  /** Each of its programs drawn once, one pixel, waited for without holding the page. A program
   *  built is not yet ready on Windows: its first draw has the GPU's driver compile it (seconds for
   *  the cast's), and the page stopped there, at its first frame, as Material left was turned on
   *  (Mar's impeller: 7.3 s) and again at the first moving frame. */
  async warmDraw(renderer, camera, rt) {
    const gl = renderer.getContext();
    // (one at a time, each waited for: a program's first draw asks the GPU about it, and asked
    // while the GPU compiled the one before, the page stopped until it was done)
    const times = [];
    ((globalThis.__marcam ||= {}).exactWarmLog ||= []).push({ at: Math.round(performance.now()), stub: this === ExactStock.stub, times });
    for (const [sc, o] of [[this.scene, this.mesh], [this.reuseScene, this.reuseMesh], [this.holeScene, this.holePts]]) {
      const t0w = performance.now();
      const prev = renderer.getRenderTarget(), auto = renderer.autoClear, culled = o.frustumCulled;
      o.frustumCulled = false;
      renderer.autoClear = false;
      try {
        renderer.setRenderTarget(rt);
        renderer.render(sc, camera);
      } finally {
        o.frustumCulled = culled;
        renderer.autoClear = auto;
        renderer.setRenderTarget(prev);
      }
      const sync = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
      if (!sync) return;
      gl.flush();
      await new Promise((done) => {
        const t0 = performance.now();
        const poll = () => {
          if (gl.isContextLost() || gl.getSyncParameter(sync, gl.SYNC_STATUS) === gl.SIGNALED || performance.now() - t0 > 60000) {
            gl.deleteSync(sync);
            times.push(Math.round(performance.now() - t0w));
            done();
          } else setTimeout(poll, 50);
        };
        poll();
      });
    }
  }


  /** Its own scene (drawn into its own target, a share at a time: see step), lit as `main`. */
  lights(main) {
    if (this.scene) return;
    const THREE = this.THREE;
    main.updateMatrixWorld();
    const lit = () => {
      const sc = new THREE.Scene();
      main.traverse((o) => {
        if (!o.isLight) return;
        const l = o.clone();
        o.matrixWorld.decompose(l.position, l.quaternion, l.scale);
        sc.add(l);
      });
      return sc;
    };
    this.scene = lit();
    this.mesh.matrixAutoUpdate = false;
    this.scene.add(this.mesh);
    // (the moved samples relit: the box again, their program; the holes: a point a pixel, theirs)
    this.reuseScene = lit();
    this.reuseMesh = new THREE.Mesh(this.mesh.geometry, this.matReuse);
    this.reuseMesh.matrixAutoUpdate = false;
    this.reuseMesh.frustumCulled = false;
    this.reuseMesh.onBeforeRender = this.mesh.onBeforeRender;
    this.reuseScene.add(this.reuseMesh);
    this.holeScene = lit();
    this.holeGeo = new THREE.PlaneGeometry(2, 2);
    this.holePts = new THREE.Mesh(this.holeGeo, this.matHoles);
    this.holePts.matrixAutoUpdate = false;
    this.holePts.frustumCulled = false;
    this.holePts.onBeforeRender = this.mesh.onBeforeRender;
    this.holeScene.add(this.holePts);
  }

  /** The view drawn exact (Mar: "always display the clear view"), every frame. While it moves
   *  (the camera, the playback's place, the work's turn, the colours) the whole view is cast
   *  each frame at a coarser scale, as fine as keeps the frames coming (the exact surface,
   *  sampled coarser; never the grid's tiles); once it has stayed so a moment, drawn again
   *  pixel for pixel, a share a frame (in tiles, as many as `budget` says: the GPU is never
   *  asked for a whole frame of it at once), shown when whole. `work`: the part's frame.
   *  Returns whether it is still at it; `showing`: something drawn for the view as it is (the
   *  `quad` to show); `complete`: drawn pixel for pixel. */
  step(renderer, camera, main, work) {
    const busy = this.stepView(renderer, camera, main, work);
    // (the surface finish's picture, when the view's is whole and still)
    return this.finishStep(renderer, camera, performance.now(), busy) || busy;
  }

  /** The view's exact picture: see `step`. */
  stepView(renderer, camera, main, work) {
    const THREE = this.THREE;
    this.lights(main);
    const real = renderer.getDrawingBufferSize(this._real || (this._real = new THREE.Vector2()));
    if (real.x < 1 || real.y < 1) return false;
    // (the size cast: the view's, or a share of it by the Resolution slider: see castSize)
    const size = this.castSize(real);
    // (targets of the view's size before, kept while still shown or still read: let go now if not)
    this.sweepRetired();
    // (what is shown of another size, until a picture of this one replaces it: stretched to it)
    if (this.showing && this.shownRt) this.quadMat.uniforms.uScale.value.set(this.shownRt.width / real.x, this.shownRt.height / real.y);
    work.updateWorldMatrix(true, false);
    camera.updateMatrixWorld();
    // (the view as it was when this drawing started, within 1e-7 of each value's size: the
    // camera's controls compute it afresh each frame, its last bits jittering)
    const vals = [...camera.matrixWorld.elements, ...camera.projectionMatrix.elements, ...work.matrixWorld.elements];
    const fixed = [size.x, size.y, this.uniforms.exLeftR.value].join();
    const cut = this.uniforms.exCut.value;
    const camSame = this.vals && fixed === this.fixed && vals.every((x, i) => Math.abs(x - this.vals[i]) <= 1e-7 * Math.max(1, Math.abs(x)));
    const now = performance.now();
    this.mesh.matrix.copy(work.matrixWorld);
    this.mesh.matrixWorld.copy(work.matrixWorld);
    // (what colours it changed, the view the same: the samples shown coloured and lit again)
    const gen = this.colorGen || 0;
    // (a moving frame whose size or colours are not the view's any more: dropped, begun again)
    if (this.mv && (fixed !== this.fixed || gen !== (this.colorSeen || 0))) this.dropMove();
    // (come to rest where a moving frame takes as long as half the whole one or more: no moving
    // frame for where it rests, nor the rest of one under way, as they are inexact anyway; the
    // whole frame cast at once, the picture shown staying meanwhile)
    // (how long one takes: the last one's time, or this one's so far)
    const restWhole = camSame && !!this.prev && (this.mvMs ?? (this.mv ? now - this.mv.at : 0)) > 0.5 * (this.wholeMs ?? Infinity) && now - this.changedAt >= 120;
    if (this.mv && restWhole && this.gpuDone(renderer, now)) {
      this.dropMove();
      this.moveAgain = false;
    }
    if (this.mv) {
      // (one batch on the GPU at a time: the rest of the frame waits for it)
      if (this.gpuDone(renderer, now)) {
        // (the view gone on, and long to go: its bands dropped, begun again for where the view is;
        // not twice running, so that frames keep coming however it turns; a short one is done
        // sooner than another is)
        if (!camSame && !this.mvDropped && (this.rowMs || 0) * (this.mv.y1 - this.mv.y) > STALE_MS) {
          this.dropMove();
          this.mvDropped = true;
        } else this.moveBands(renderer, camera, now);
      }
      if (this.mv) {
        if (!camSame) this.movedOn(vals, now);
        this.key = (this.key || 0) + 1;
        return true;
      }
    }
    if (camSame && this.moveAgain && this.prev && this.mvMs > 0.5 * (this.wholeMs ?? Infinity)) {
      if (now - this.changedAt < 120) return true;
      this.moveAgain = false;
    }
    const moved = !camSame || !!this.moveAgain;
    if (gen !== (this.colorSeen || 0)) {
      // (what is on the GPU first, as everything; the view moving as well, the picture shown is
      // lit again in the new colours at once, its rays those it has)
      if (this.prev && !this.gpuDone(renderer, now)) {
        if (!camSame) this.movedOn(vals, now);
        return true;
      }
      this.colorSeen = gen;
      if (this.prev && fixed === this.fixed) {
        this.relight(renderer, camera, size);
        this.fenced(renderer, now, null);
        this.key = (this.key || 0) + 1;
        if (moved) this.movedOn(camSame ? this.vals : vals, now);
        return true;
      }
    }
    if (moved) {
      // the view moved: the samples shown moved on and lit again, cast where none lands (a frame
      // being cast for the view before dropped); whatever cannot be moved on cast whole
      const sizeSame = fixed === this.fixed && (!this.prev || (this.prev.rt.width === size.x && this.prev.rt.height === size.y));
      // (the view of another size, the part's colours the same, as a line coming in above it makes
      // it shorter: what is shown moved on to it as for a turn, not dropped and cast whole again)
      const resized = !sizeSame && !!this.prev && fixed.split(",")[2] === (this.fixed || "").split(",")[2];
      // (a frame being cast for a later playhead, or the first there is, goes on by the pose it
      // was begun with: its points are the stock's, moved on to this view once it is whole)
      // (noReuse: the surface bake is what is shown while the view moves, gpu/bake.js: a picture is cast
      // whole for where the view rests, none carried on from a view gone by)
      if (!(this.job?.keep && sizeSame && this.job.cut <= cut) || this.noReuse) {
        // (its rays on the workers, if any, are not wanted: the mesh wants the workers now)
        this.tail?.stop(this.tailAb);
        this.job = null;
        this.castPose = null;
      }
      // (one array as long as the view is still: what a job was begun for is told by it)
      if (!camSame) {
        if (this.shownVals === this.vals) this.shownAt = now;
        this.vals = vals;
        this.changedAt = now;
      }
      this.fixed = fixed;
      this.complete = false;
      this.key = (this.key || 0) + 1;
      // (nothing more on the GPU until it is done with the last of it; then the frame being cast
      // whole and the moving one take turns)
      this.moveAgain = true;
      if (!this.gpuDone(renderer, now)) return true;
      this.jobTurn = !this.jobTurn;
      if (this.job && (this.jobTurn || !this.prev)) {
        this.runJob(renderer, camera, size, now, work);
        return true;
      }
      this.moveAgain = false;
      // (sought back: what is shown, exact, of where it was, until the frame of where it is is cast)
      const back = !!this.prev && cut < this.prev.cut;
      if (back && sizeSame && !this.job) this.job = { cut, copy: false, keep: true, vals: this.vals, rect: this.barRect(camera, work, size), cursor: 0, from: now };
      if (this.prev && (sizeSame || resized) && !globalThis.__marcam?.exactNoReuse && !this.noReuse) {
        // (played on meanwhile: what the new moves cut cast again; much of the view, the stock as
        // it was while the view moves, exact, and on with it once the view is still)
        let at = back ? this.prev.cut : cut;
        let box = this.movesBox(this.prev.cut, at);
        // (as much of the view as kept the frames coming: by their time, 30 to 40 ms)
        const dt = now - (this.movedAt || 0);
        this.movedAt = now;
        this.share ||= 0.015;
        if (dt > 40 && dt < 1000) this.share = Math.max(0.01, this.share * 0.6);
        else if (dt < 28) this.share = Math.min(0.03, this.share * 1.2);
        // (a whole frame cast meanwhile would be of a part that has turned on by the time it is
        // done, most of it not to be seen: followed instead, as fast as the frames keep coming)
        if (this.screenShare(...box, camera, work, size) > this.share) {
          // (as far on as cuts no more of it than that, a move at least, each frame further)
          let lo = this.prev.cut + 1, hi = cut;
          while (hi - lo > 1) {
            const mid = (lo + hi) >> 1;
            if (this.screenShare(...this.movesBox(this.prev.cut, mid), camera, work, size) > this.share) hi = mid;
            else lo = mid;
          }
          at = Math.min(lo, cut);
          box = this.movesBox(this.prev.cut, at);
        }
        this.setDirty(...box);
        const keep = this.uniforms.exCut.value;
        this.uniforms.exCut.value = at;
        this.prevExact = false;
        this.reproject(renderer, camera, size, { cut: at, now });
        this.uniforms.exCut.value = keep;
        return true;
      }
      // (nothing to move on (the view's size another, as the playback's panel opens: what is shown
      // stays, stretched to it, until the view is cast; nothing shown yet: nothing until then)
      this.prev = null;
      if (this.showing && this.shownRt) this.quadMat.uniforms.uScale.value.set(this.shownRt.width / real.x, this.shownRt.height / real.y);
      else this.showing = false;
      this.rtCut = null;
      if (this.job) return true;
    }
    // the view still
    if (this.job && this.job.vals !== this.vals && this.prev && now - this.changedAt >= 120) {
      // (begun for a view gone by, and the view at rest with something shown: cast for this one)
      this.tail?.stop(this.tailAb);
      this.job = null;
      this.castPose = null;
    }
    if (this.job) {
      this.runJob(renderer, camera, size, now, work);
      return true;
    }
    // (what is shown of another size: cast whole for this one)
    const prevSize = !!this.prev && this.prev.rt.width === size.x && this.prev.rt.height === size.y;
    if (this.prev && this.prevExact && prevSize && this.prev.cut === cut) {
      this.complete = true;
      return false;
    }
    this.complete = false;
    if (globalThis.__marcam?.exactNoRefine) return true;
    if (this.prev && this.prevExact && prevSize && cut > this.prev.cut && this.segBoxes) {
      // played on: only where the new moves cut
      const rect = this.screenRect(...this.movesBox(this.prev.cut, cut), camera, work, size);
      if (rect === null) {
        // (they cut nothing seen: the drawing as it is)
        this.prev.cut = cut;
        this.rtCut = cut;
        this.key = (this.key || 0) + 1;
        this.complete = true;
        return false;
      }
      this.job = { cut, copy: true, vals: this.vals, rect, cursor: 0, from: now };
    } else {
      // (moved and come to rest, sought back, or the first: whole, after a moment's rest)
      if (this.prev && now - this.changedAt < 120) return true;
      this.job = { cut, copy: false, keep: !this.prev, vals: this.vals, rect: this.barRect(camera, work, size), cursor: 0, from: now };
    }
    this.key = (this.key || 0) + 1;
    this.runJob(renderer, camera, size, now, work);
    return true;
  }

  /** The resolution asked for (share of the view's pixels along a side, 0.2 to 1). A test may set
   *  globalThis.__marcam.exactFinalRes. */
  setRes(fin) {
    this.resFin = clampRes(fin);
  }

  /** The size the view is cast at: the drawing buffer's scaled by the resolution. At 1 (the
   *  default) the buffer's own size, nothing else touched. A change of it is handled as the view's
   *  own size changing (the picture shown stays, stretched, until the one of the new size is cast). */
  castSize(real) {
    const fin = clampRes(globalThis.__marcam?.exactFinalRes ?? this.resFin ?? 1);
    if (fin === 1) return real;
    const size = this._size || (this._size = new this.THREE.Vector2());
    return size.set(Math.max(1, Math.round(real.x * fin)), Math.max(1, Math.round(real.y * fin)));
  }

  /** A target of the view's size before, let go: kept while it is the one shown or the one whose
   *  samples are moved on (disposed, the view showed nothing until a picture of the new size was
   *  whole: seen as a blank view for 1.6 to 2.2 s when a line came in above it). */
  retire(rt) {
    if (!rt) return;
    if (rt === this.shownRt || rt === this.prev?.rt || rt === this.mv?.rt) (this.retired ||= []).push(rt);
    else rt.dispose();
  }

  /** The targets retired let go once nothing shows or reads them. */
  sweepRetired() {
    if (!this.retired?.length) return;
    this.retired = this.retired.filter((rt) => {
      if (rt === this.shownRt || rt === this.prev?.rt || rt === this.mv?.rt) return true;
      rt.dispose();
      return false;
    });
  }

  /** The box of what has been cut since the samples shown were cast (the stock's frame). */
  setDirty(lo, hi) {
    const u = this.uniforms;
    // (a little more round it: the colour's look a hair inside the surface)
    if (lo[0] <= hi[0]) {
      u.exDirtyLo.value.set(lo[0] - 0.01, lo[1] - 0.01, lo[2] - 0.01);
      u.exDirtyHi.value.set(hi[0] + 0.01, hi[1] + 0.01, hi[2] + 0.01);
    } else {
      u.exDirtyLo.value.set(1, 1, 1);
      u.exDirtyHi.value.set(-1, -1, -1);
    }
  }

  /** The samples shown coloured and lit again, the view the same, each in its own pixel. */
  relight(renderer, camera, size) {
    this.setDirty([1, 1, 1], [-1, -1, -1]);
    this.identity = true;
    this.withPose(camera, () => this.reproject(renderer, camera, size, { cut: this.prev.cut }), this.prev.pose ?? this.castPose);
    this.identity = false;
    this.uniforms.exIdentity.value = 0;
  }

  /** A frame cast over as many ticks as it takes, the one before on the screen meanwhile: the
   *  samples shown copied (`copy`), the tiles of `rect` cast, the whole shown lit by the program
   *  every frame is. As many tiles a tick as took 50 ms or less the last time, by a fence: none
   *  put on the GPU while the last are still on it (one ray can hold it a fifth of a second, and
   *  nothing on it can be stopped). */
  runJob(renderer, camera, size, now, work) {
    const THREE = this.THREE, gl = renderer.getContext(), jb = this.job;
    if (!this.gpuDone(renderer, now)) return;
    // (the last batch of this job, by when it was seen done, a frame late at most: twice as many
    // tiles while that is within two frames, fewer past four; a first batch not timed)
    if (jb.cursor > 0 && this.batchOf === jb && (this.batchMs ?? this.gpuMs) != null) {
      const ms = this.batchMs ?? this.gpuMs;
      const adapt = (n) => (ms > 60 ? Math.max(1, n >> 1) : ms < 36 ? Math.min(32, n * 2) : n);
      // (the rays resumed, tiles of their own: as many a tick as took that long; a look for which
      // tiles have them says nothing of either)
      if (jb.lastKind === "resume") {
        // (the rays resumed: what a draw of a tile takes on the GPU's clock, to size the next batch to
        // RESUME_MS: see resumeStep. Each draw is a tile's, each ray WORK_MAX at most in it)
        // (no GPU clock: the wall time less a frame's wait for the fence to be seen)
        const g = this.gpuMs ?? Math.max(1, ms - 17);
        if (this.resumeDraws > 0) {
          const per = g / this.resumeDraws;
          // (an overrun at once, never half: a first round of full tiles after a tail of near empty ones)
          this.resumeDrawMs = Math.max(0.5, g > 1.5 * RESUME_MS ? per : 0.5 * (this.resumeDrawMs ?? RESUME_DRAW_MS) + 0.5 * per);
        }
      }
      else if (!jb.lastKind) this.tickTiles = adapt(this.tickTiles);
      if (jb.lastKind !== "check") this.slowestBatch = Math.max(this.slowestBatch || 0, ms);
    }
    // (a debug: the job's ticks, what each was and how long its batch took)
    if (globalThis.__marcam?.exactResumeTrace) (jb.trace ||= []).push([Math.round(now - jb.from), jb.lastKind ?? "cast", this.batchOf === jb ? Math.round(this.batchMs ?? -1) : -2, jb.resume?.rounds ?? 0, jb.resume ? jb.resume.tiles.length : jb.cursor, Math.round(this.gpuMs ?? -1), this.resumePasses]);
    this.batchOf = null;
    // (the view moving meanwhile, its own frames with it: eight at most)
    if (jb.keep && this.prev) this.tickTiles = Math.min(8, this.tickTiles);
    this.tickTiles ||= 4;
    if (!this.rt || this.rt.width !== size.x || this.rt.height !== size.y) {
      this.retire(this.rt);
      this.rt = castTarget(THREE, size.x, size.y);
    }
    const u = this.uniforms, keep = u.exCut.value;
    u.exCut.value = jb.cut;
    const pr = renderer.getRenderTarget(), auto = renderer.autoClear;
    const cc = renderer.getClearColor(new THREE.Color()), ca = renderer.getClearAlpha();
    if (jb.cursor === 0) {
      // (the poses the drawing is made by, every tile of it, a copied one's its own: see takePose)
      if (!jb.copy || !this.castPose) this.takePose(camera, work);
      if (jb.copy) {
        this.setDirty([1, 1, 1], [-1, -1, -1]);
        this.identity = true;
        u.exSkip.value.set(jb.rect[0], jb.rect[1], jb.rect[0] + jb.rect[2], jb.rect[1] + jb.rect[3]);
        this.withPose(camera, () => this.reproject(renderer, camera, size, { target: this.rt }));
        u.exSkip.value.set(0, 0, 0, 0);
        this.identity = false;
        u.exIdentity.value = 0;
      } else {
        this.rt.scissorTest = false;
        renderer.setRenderTarget(this.rt);
        renderer.setClearColor(0x000000, 0);
        renderer.clear(true, true, false);
      }
    }
    renderer.setClearColor(0x000000, 0);
    renderer.autoClear = false;
    u.exReuse.value = 0;
    u.exGridOn.value = 0;
    const T = 128, [rx, ry, rw, rh] = jb.rect, cols = Math.ceil(rw / T), rows = Math.ceil(rh / T);
    const casting = jb.cursor < cols * rows;
    if (casting) {
      jb.lastKind = null;
      this.rt.scissorTest = true;
      const wm = u.exWorkMax.value;
      // (a job's first batch is not timed, and the scale and the tiles a tick are as the last job's end left them:
      // the full budget over 8 tiles took 0.2 to 0.5 s as an orbit ended. So that one batch alone is gentle,
      // 2 tiles at a quarter of the work at most, the governor and the timing taking over from the second;
      // the shared scale is left as it is)
      const first = jb.cursor === 0 && !jb.copy;
      u.exWorkMax.value = first && wm > 0 ? Math.min(this.scaled(wm), Math.round(0.25 * wm)) : this.scaled(wm);
      for (let n = 0; n < (first ? Math.min(2, this.tickTiles) : this.tickTiles) && jb.cursor < cols * rows; n++, jb.cursor++) {
        const cx = jb.cursor % cols, cy = Math.floor(jb.cursor / cols);
        this.rt.scissor.set(rx + cx * T, ry + cy * T, Math.min(T, rw - cx * T), Math.min(T, rh - cy * T));
        // (three takes a target's scissor as it is set as the target)
        // (never cleared tile by tile: a clear in a scissor rectangle took blocks of 8 pixels past
        // its edge on one driver)
        renderer.setRenderTarget(this.rt);
        this.withPose(camera, () => renderer.render(this.scene, camera));
      }
      u.exWorkMax.value = wm;
      this.rt.scissorTest = false;
    }
    this.progress = jb.cursor / (cols * rows);
    // (every tile cast: the rays stopped at their budget resumed until none is left, the picture
    // not whole before)
    // (begun in the batch the last tiles are in: the first look a tick sooner)
    const done = jb.cursor >= cols * rows && this.resumeStep(renderer, camera, jb, T, cols, rows);
    if (!done && jb.cursor >= cols * rows && !jb.interim && jb.vals === this.vals && !this.showing) {
      // (every tile cast, nothing shown yet: the picture shown at once, as it was before any ray was
      // resumed, any rays left to resume shown as their nearest exact neighbour meanwhile; not whole,
      // not exact, until a look has found none left. Something shown already, the moved-on picture
      // of this view, stays until the rays are all in: a fifth of the impeller's rays are resumed,
      // most of them on the blades, which showed as holes for a second after each turn)
      jb.interim = true;
      this.prev = { rt: this.rt, cut: jb.cut, pose: this.castPose };
      this.prevExact = false;
      this.rtCut = jb.cut;
      this.shows = (this.shows || 0) + 1;
      this.shownVals = this.vals;
      this.shownAt = now;
      this.relight(renderer, camera, size);
      this.showing = true;
      this.interimMs = now - (this.changedAt ?? jb.from);
      jb.shownMs = now - jb.from;
    }
    if (done && jb.vals !== this.vals && this.prev && this.prev.cut >= jb.cut && this.prev.cut <= keep) {
      // (what is shown has got further meanwhile)
      this.job = null;
      this.castPose = null;
    } else if (done) {
      this.prev = { rt: this.rt, cut: jb.cut, pose: this.castPose };
      this.job = null;
      if (jb.vals === this.vals) {
        this.prevExact = true;
        this.rtCut = jb.cut;
        this.shows = (this.shows || 0) + 1;
        this.shownVals = this.vals;
        this.shownAt = now;
        this.relight(renderer, camera, size);
        this.complete = keep === jb.cut;
        // (the holes' program, built by the driver at its first draw, six seconds of it, whatever
        // was compiled ahead: one point of it drawn here, on a target not shown, with the view at
        // rest, not in the first turn of the view)
        if (!this.holesDrawn) {
          this.holesDrawn = true;
          u.exReuse.value = 1;
          this.drawKind = "one";
          this.castHoles(renderer, camera, this.moveRts[0] === this.shownRt ? this.moveRts[1] : this.moveRts[0], size, true);
          u.exReuse.value = 0;
        }
      } else {
        // (the view has moved on since: its points moved on to it, cast where none lands)
        this.prevExact = false;
        this.castPose = null;
        this.setDirty([1, 1, 1], [-1, -1, -1]);
        this.reproject(renderer, camera, size, { cut: jb.cut, now });
        this.complete = false;
      }
      if (this.prevExact) this.showing = true;
      this.swaps = (this.swaps || 0) + 1;
      this.lastJob = { copy: jb.copy, rect: jb.rect, resumed: jb.resume?.rounds || 0, stopped: jb.resume?.stopped || null, liveSeen: jb.resume?.liveSeen || null, passes: this.resumePasses, trace: jb.trace, interimMs: jb.interim ? Math.round(this.interimMs) : null };
      this.settleMs = now - (this.changedAt ?? jb.from);
      this.lastMs = now - jb.from;
      // (how long a whole picture takes to be shown, against a moving frame's (restWhole): its tiles
      // cast, not its last rays resumed after)
      if (!jb.copy) this.wholeMs = jb.shownMs ?? this.lastMs;
    }
    u.exCut.value = keep;
    renderer.autoClear = auto;
    renderer.setRenderTarget(pr);
    renderer.setClearColor(cc, ca);
    this.fenced(renderer, now, this.mv ? "move" : jb);
  }

  /** The rays of the job's picture stopped at their budget (w 3, their march kept: see exWorkMax),
   *  resumed, a tick at a time: true once none is left. A round: the picture's targets copied (the
   *  rays read where they stopped from the copy), the pixels whose rays are done marked nearer in its
   *  depth, and each tile looked at (an occlusion query a tile, read a tick or more later, never
   *  waited for); then, the next tick, the tiles that have one cast again by the holes' program, a
   *  draw a tile, resuming (each ray a step at least, `exWorkMax` of work at most), in resumePasses
   *  passes (each but the first after the targets copied and marked again), and the next round's
   *  look put in the same batch. Until none is left the job is not done (not `complete`):
   *  from the first round the picture is shown, its stopped pixels as their nearest exact neighbour. */
  resumeStep(renderer, camera, jb, T, cols, rows) {
    const THREE = this.THREE, gl = renderer.getContext(), u = this.uniforms, rt = this.rt;
    const [rx, ry, rw, rh] = jb.rect;
    const tile = (k) => {
      const cx = k % cols, cy = Math.floor(k / cols);
      return [rx + cx * T, ry + cy * T, Math.min(T, rw - cx * T), Math.min(T, rh - cy * T)];
    };
    if (!jb.resume) {
      jb.resume = { phase: "start", rounds: 0, tiles: [], at: 0, stopped: null };
      // (a job's first round: full tiles, not as the last job's last rays were)
      this.resumeDrawMs = RESUME_DRAW_MS;
    }
    const r = jb.resume;
    const bg = this.bgCam || (this.bgCam = new THREE.Camera());
    // (the looks of another job's round, or of this one's before a dropped one: looked again)
    if (r.phase === "check" && (this.rqJob !== jb || !this.rq)) r.phase = "start";
    if (r.phase === "check") {
      jb.lastKind = "check";
      if (!this.rq.every(([, q]) => gl.getQueryParameter(q, gl.QUERY_RESULT_AVAILABLE))) return false;
      r.tiles = [];
      for (const [k, q] of this.rq) {
        if (gl.getQueryParameter(q, gl.QUERY_RESULT)) r.tiles.push(k);
        gl.deleteQuery(q);
      }
      this.rq = null;
      this.rqJob = null;
      const tlog = (e) => {
        const log = (globalThis.__marcam.exactTailLog ||= []);
        // (a line a hand-off, for the tests: the last 200 kept)
        if (log.length > 200) log.splice(0, log.length - 200);
        log.push({ rounds: r.rounds, live: r.tailLive, ...e });
      };
      if (!r.tiles.length) {
        // (whole before the CPU's answers came: they are not wanted any more)
        if (r.tailAb && !r.tailEnd) {
          this.tail.stop(r.tailAb);
          r.tailEnd = true;
          tlog({ error: "the GPU was first", waitedMs: Math.round(performance.now() - r.tailAt) });
        }
        return true;
      }
      // (the last rays' work done on the CPU as well, unless turned off: see exacttail.js. The GPU's rounds go on
      // while the workers cast, so the picture never waits for them: they once held it 3 s after the first orbit of
      // a page, the mesh's short jobs between their chunks. Their answers are written at the first round's start
      // after they come, for the rays still stopped then)
      const tail = tailOpts();
      if (tail && this.tailEngine) {
        const ctl = (this.tail ||= new CpuTail(this, this.tailEngine));
        ctl.warm(tail);
        if (r.tailAb && !r.tailEnd) {
          // (no chunk back by `early`, the workers busy with the mesh, or the whole not by the limit: the cast is stopped)
          const waited = performance.now() - r.tailAt;
          if (!r.tailRes && !r.tailErr && (waited > r.tailLimit || (r.tailEarly && !r.tailAb.done && waited > r.tailEarly))) {
            ctl.stop(r.tailAb);
            r.tailErr = new Error(r.tailAb.done ? "timed out" : "workers busy");
          }
          if (r.tailRes) {
            r.tailEnd = true;
            const t0 = performance.now();
            // (only the rays still stopped: one the GPU has finished since is marked done, and would not be resumed)
            const still = ctl.still(renderer, rt, r.tiles.map(tile), r.tailRes.px);
            const miss = ctl.write(renderer, rt, r.tailRes.px, r.tailRes, still);
            this.resumeCopyMark(renderer, rt);
            tlog({ miss, written: still.size, readMs: Math.round(ctl.readMs), prepMs: Math.round(r.tailRes.prepMs), castMs: Math.round(r.tailRes.castMs), waitedMs: Math.round(t0 - r.tailAt), writeMs: Math.round(performance.now() - t0), gpuRounds: r.rounds - r.tailRound, workers: r.tailRes.per });
          } else if (r.tailErr) {
            r.tailEnd = true;
            tlog({ error: String(r.tailErr?.message || r.tailErr), waitedMs: Math.round(waited) });
          }
        } else if (!r.tailDone && r.snap && r.rounds >= tail.after && !this.meshBusy?.()) {
          const px = ctl.take(renderer, rt, r.tiles.map(tile), tail, r.snap);
          (r.liveSeen ||= []).push(ctl.lastLive);
          if (px) {
            r.tailDone = true;
            r.tailAt = performance.now();
            r.tailRound = r.rounds;
            r.tailLive = px.length;
            r.tailLimit = tail.timeout;
            r.tailEarly = tail.early;
            // (a cast still out for a job dropped since, as the view moved on: stopped, its workers are wanted here)
            ctl.stop(this.tailAb);
            this.tailAb = r.tailAb = {};
            ctl.cast(px, jb.cut, tail, r.snap, r.tailAb).then((res) => (r.tailRes = { px, ...res }), (e) => (r.tailErr = e));
          }
        }
      }
      // (after a write too: the written rays are in these tiles, copied and marked above, each finished by one step of no work)
      r.rounds++;
      r.at = 0;
      r.phase = "cast";
    }
    if (r.phase === "cast") {
      // the tiles with rays to go on with: cast on from where each stopped
      jb.lastKind = "resume";
      const was = [u.exReuse.value, u.exGridOn.value, u.exIdentity.value];
      u.exReuse.value = 0;
      u.exGridOn.value = 0;
      u.exIdentity.value = 0;
      u.exResume.value = 1;
      // (globalThis.__marcam.exactResumeWork, for the tests: the resumed draws' budget apart, 0 none)
      const wmWas = u.exWorkMax.value;
      u.exWorkMax.value = globalThis.__marcam?.exactResumeWork ?? (wmWas > 0 ? Math.min(wmWas, RESUME_WORK) : wmWas);
      u.exResumeState.value = this.resumeSrc.texture[0];
      u.exResumeNrm.value = this.resumeSrc.texture[2];
      u.exResumePos.value = this.resumeSrc.texture[1];
      this.holePts.matrix.copy(this.mesh.matrix);
      this.holePts.matrixWorld.copy(this.mesh.matrixWorld);
      // (a draw a tile that has them, each ray WORK_MAX at most in it: no draw longer than a tile's,
      // whatever the view's size. One draw over all of them, its rays at 4 to 16 times the budget,
      // was the longest the GPU was given: on a big view several tiles' work at once)
      const timing = this.timeBegin(gl);
      this.drawKind = "resume";
      // (a batch of about RESUME_MS: as many tile draws as that is at what one took last (resumeDrawMs), at
      // least one: the tiles not yet done this round, one pass each, or if they fit in it, passes
      // over them. A round of more tiles than fit goes on in the next batches, the look for the next
      // round after the last)
      const fit = Math.max(1, Math.min(32, Math.floor((globalThis.__marcam?.exactResumeMs ?? RESUME_MS) / (this.resumeDrawMs ?? RESUME_DRAW_MS))));
      const left = r.tiles.length - r.at;
      const todo = r.tiles.slice(r.at, r.at + fit);
      // (all that are left fitting: passes over them, to the nearest whole one, so that little of the batch is wasted)
      this.resumePasses = left <= fit ? Math.max(1, Math.min(64, Math.round(fit / left))) : 1;
      this.resumeDraws = todo.length * this.resumePasses;
      for (let pass = 0; pass < this.resumePasses; pass++) {
        // (a pass after the first: from where the last left each ray, the targets copied and the
        // rays done marked again)
        if (pass > 0) this.resumeCopyMark(renderer, rt);
        rt.scissorTest = true;
        for (const k of todo) {
          rt.scissor.set(...tile(k));
          renderer.setRenderTarget(rt);
          this.withPose(camera, () => renderer.render(this.holeScene, camera));
        }
      }
      if (tailOpts()) r.snap = snapView(u);
      if (timing) gl.endQuery(this.timer.TIME_ELAPSED_EXT);
      r.at += todo.length;
      rt.scissorTest = false;
      u.exResume.value = 0;
      u.exWorkMax.value = wmWas;
      [u.exReuse.value, u.exGridOn.value, u.exIdentity.value] = was;
      // (tiles of this round still to do: the next batch)
      if (r.at < r.tiles.length) return false;
      // (the next round looked for in the same batch)
      r.phase = "start";
    }
    // a round: what is left to resume looked for
    if (!this.resumeSrc || this.resumeSrc.width !== rt.width || this.resumeSrc.height !== rt.height) {
      this.resumeSrc?.dispose();
      this.resumeSrc = castTarget(THREE, rt.width, rt.height);
    }
    const src = this.resumeSrc;
    this.resumeCopyMark(renderer, rt);
    // (a debug: how many of the stock's rays were stopped at each round's start, read back)
    if (globalThis.__marcam?.exactResumeStats) (r.stopped ||= []).push(this.countStopped(renderer, src));
    for (const [, q] of this.rq || []) gl.deleteQuery(q);
    this.rq = [];
    this.rqJob = jb;
    rt.scissorTest = true;
    for (let k = 0; k < cols * rows; k++) {
      rt.scissor.set(...tile(k));
      renderer.setRenderTarget(rt);
      const q = gl.createQuery();
      gl.beginQuery(gl.ANY_SAMPLES_PASSED_CONSERVATIVE, q);
      renderer.render(this.resumeCount.sc, bg);
      gl.endQuery(gl.ANY_SAMPLES_PASSED_CONSERVATIVE);
      this.rq.push([k, q]);
    }
    rt.scissorTest = false;
    r.phase = "check";
    jb.lastKind ??= "check";
    return false;
  }

  /** `rt`'s targets copied to resumeSrc (a resumed ray reads where it stopped from the copy: a target
   *  is not read where it is drawn), and the pixels whose rays are done marked nearer in its depth (a
   *  resumed draw runs only where they are not). */
  resumeCopyMark(renderer, rt) {
    const src = this.resumeSrc, bg = this.bgCam || (this.bgCam = new this.THREE.Camera());
    rt.scissorTest = false;
    src.scissorTest = false;
    const c = this.resumeCopy.m.uniforms;
    [c.tC.value, c.tP.value, c.tN.value] = rt.texture;
    renderer.setRenderTarget(src);
    renderer.render(this.resumeCopy.sc, bg);
    this.resumeMark.m.uniforms.tP.value = src.texture[1];
    renderer.setRenderTarget(rt);
    renderer.render(this.resumeMark.sc, bg);
  }

  /** How many of `rt`'s pixels are stock ([rays done, rays stopped]): read back, for the tests. */
  countStopped(renderer, rt) {
    const gl = renderer.getContext(), W = rt.width, H = rt.height;
    const pv = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, renderer.properties.get(rt).__webglFramebuffer);
    gl.readBuffer(gl.COLOR_ATTACHMENT1);
    const px = new Float32Array(W * H * 4);
    gl.readPixels(0, 0, W, H, gl.RGBA, gl.FLOAT, px);
    gl.readBuffer(gl.COLOR_ATTACHMENT0);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, pv);
    let hit = 0, cap = 0;
    for (let k = 3; k < px.length; k += 4) {
      if (px[k] > 2.75) cap++;
      else if (px[k] > 0.5) hit++;
    }
    return [hit, cap];
  }

  /** A draw's work for each ray (`base`, 0: no end) as the GPU bears it now: see DRAW_HI. */
  scaled(base) {
    // (globalThis.__marcam.exactWorkScale, for the tests: the scale held, the same rays stopped at the
    // same places whatever the GPU's speed)
    const k = globalThis.__marcam?.exactWorkScale ?? this.workScale ?? WORK_START;
    return base > 0 ? Math.max(1, Math.round(base * k)) : base;
  }

  /** Whether the GPU is done with the last batch put on it (polled, never waited for). There is
   *  never more than the one: the whole frame's tiles and the moving frame's bands alike. */
  gpuDone(renderer, now) {
    const since = now - (this.polledAt ?? now);
    this.polledAt = now;
    if (!this.fence) return true;
    const gl = renderer.getContext();
    if (gl.getSyncParameter(this.fence, gl.SYNC_STATUS) !== gl.SIGNALED) return false;
    gl.deleteSync(this.fence);
    this.fence = null;
    // (not looked at for a while, the view at rest: how long it took is not known)
    this.batchMs = since < 100 ? now - this.fenceAt : null;
    this.gpuMs = this.timed(gl);
    const ms = this.gpuMs ?? this.batchMs;
    // (the finish pass's own: its time kept for itself, not the cast's work scale; whoever finds the
    // fence signalled, the cast's job or the finish's own step, the time is kept for finishTimed)
    // (the surface bake's own, gpu/bake.js: its time kept for it, the cast's work scale left alone)
    if (this.batchOf === "bake") {
      this.bakeMs = this.gpuMs ?? (this.batchMs != null ? Math.max(1, this.batchMs - FENCE_LATE_MS) : null);
      return true;
    }
    if (this.batchOf === "finish") {
      // (the batch's time: the timer's, and the fence's less the frame it is seen done late by, the greater:
      // on Mar's RTX 5080 the timer read 6 to 12 us for batches of 11 to 27 tiles of the whole
      // walk, so it alone is not believed; a fence alone is 16 ms and more for any batch)
      const g = this.gpuMs, b = this.batchMs;
      if (g != null || b != null) {
        this.finMs = Math.max(g ?? 0, b != null ? b - FENCE_LATE_MS : 0);
        this.finRaw = { gpu: g, fence: b };
        this.finTimer = g != null;
      }
      return true;
    }
    if (ms != null) {
      this.workScale ??= WORK_START;
      if (ms > DRAW_HI) this.workScale = Math.max(1 / 64, this.workScale / 2);
      else if (ms < DRAW_LO) this.workScale = Math.min(1, this.workScale * 1.25);
      // (for the tests: the longest batch, by the GPU's clock where it has one)
      this.longestBatch = Math.max(this.longestBatch || 0, ms);
    }
    return true;
  }

  /** The GPU's own time of the last batch begun with `timeBegin` (ms; null: not known). A fence is
   *  seen done a frame late, two milliseconds' work as thirty. */
  timed(gl) {
    const q = this.query;
    this.query = null;
    if (!q) return null;
    const ok = gl.getQueryParameter(q, gl.QUERY_RESULT_AVAILABLE) && !gl.getParameter(this.timer.GPU_DISJOINT_EXT);
    const ms = ok ? gl.getQueryParameter(q, gl.QUERY_RESULT) / 1e6 : null;
    gl.deleteQuery(q);
    return ms;
  }
  timeBegin(gl) {
    if (this.timer === undefined) this.timer = gl.getExtension?.("EXT_disjoint_timer_query_webgl2") || null;
    if (!this.timer || this.query) return false;
    this.query = gl.createQuery();
    gl.beginQuery(this.timer.TIME_ELAPSED_EXT, this.query);
    return true;
  }

  /** What was just put on the GPU, for `of`, is a batch: see gpuDone. */
  fenced(renderer, now, of) {
    const gl = renderer.getContext();
    if (this.fence) gl.deleteSync(this.fence);
    this.fence = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
    this.fenceAt = now;
    this.polledAt = now;
    this.batchOf = of;
    gl.flush();
  }

  /** The view is another (`vals`) than the one shown, and waits its turn to be cast. */
  movedOn(vals, now) {
    if (this.shownVals === this.vals && vals !== this.vals) this.shownAt = now;
    this.vals = vals;
    this.changedAt = now;
    this.complete = false;
    this.moveAgain = true;
  }

  /** How long ago the view the picture shown is of was the view (ms; 0: it is), for the tests. */
  lagMs(now) {
    if (!this.showing || (this.shownVals === this.vals && this.rtCut === this.uniforms.exCut.value)) return 0;
    return now - (this.shownAt ?? now);
  }

  /** The moving frame being cast given up: what is shown stays, its samples still the ones moved
   *  on next. */
  dropMove() {
    if (this.mv?.res?.q) (this.deadQueries ||= []).push(this.mv.res.q);
    this.mv = null;
    this.moveAgain = true;
    this.dropped = (this.dropped || 0) + 1;
  }

  /** More of the moving frame: as many of its rows' pixels that no sample reaches as took one to
   *  two frames' time before, cast; the last of them on the GPU, the frame shown. */
  moveBands(renderer, camera, now) {
    const mv = this.mv, u = this.uniforms;
    // (how long the last batch took: by the GPU's own clock where it has one, else by when it was
    // seen done, a frame late at most. Its pixels run at once, so a batch takes as long as its
    // slowest ray, and many small ones take that each: as many rows together as stay well within
    // what the driver and the page bear)
    const est = (this.bandMs ||= []);
    if (this.batchOf === "move" && (this.gpuMs ?? this.batchMs) != null && this.batchBands) {
      const ms = this.gpuMs ?? (this.batchMs < 26 ? 0.5 * this.batchMs : this.batchMs - 8);
      this.slowestMove = Math.max(this.slowestMove || 0, ms);
      if (ms > 2.5 * MOVE_MS) this.mvRows = Math.max(MIN_ROWS, Math.min(this.mvRows, this.lastRows) >> 1);
      // (a short one, the end of a frame, says nothing of a long one)
      else if (ms < 1.25 * MOVE_MS && this.lastRows >= this.mvRows) this.mvRows = Math.min(4096, this.mvRows * 2);
      this.rowMs = this.lastRows ? ms / this.lastRows : 0;
      // (what each 16 rows were, were their rays one after another: the most a batch may come to)
      const [b0, b1] = this.batchBands, each = ms / Math.max(1, b1 - b0);
      for (let b = b0; b < b1; b++) est[b] = each > (est[b] ?? 0) ? each : 0.5 * (est[b] + each);
    }
    this.batchOf = null;
    this.mvRows ||= 64;
    let y = mv.y;
    for (let sum = 0; y < mv.y1 && y - mv.y < this.mvRows; ) {
      sum += est[y >> 4] ?? BAND_MS;
      if (y > mv.y && sum > MOST_MS) break;
      y = Math.min(mv.y1, ((y >> 4) + 1) << 4);
    }
    this.lastRows = y - mv.y;
    this.batchBands = [mv.y >> 4, (y + 15) >> 4];
    if (y > mv.y) {
      const pr = renderer.getRenderTarget(), auto = renderer.autoClear;
      const was = [u.exCut.value, u.exReuse.value, u.exBgOn.value];
      const box = [u.exDirtyLo.value.clone(), u.exDirtyHi.value.clone()];
      u.exCut.value = mv.cut;
      u.exReuse.value = 1;
      u.exBgOn.value = mv.bgOn;
      u.exDirtyLo.value.copy(mv.dirty[0]);
      u.exDirtyHi.value.copy(mv.dirty[1]);
      u.exReuseColor.value = colorOf(this.splatRt);
      u.exReuseDepth.value = this.splatRt.depthTexture;
      u.exReusePos.value = this.splatRt.texture[1];
      renderer.autoClear = false;
      const gl = renderer.getContext();
      const timing = this.timeBegin(gl);
      // (a moving frame's rays: a short budget each, the stopped ones resumed before it is shown)
      const wm = u.exWorkMax.value;
      u.exWorkMax.value = this.scaled(moveWork());
      this.drawKind = "band";
      this.withPose(camera, () => this.castHoles(renderer, camera, mv.rt, mv.size, false, mv.y, y), mv.pose);
      u.exWorkMax.value = wm;
      if (timing) gl.endQuery(this.timer.TIME_ELAPSED_EXT);
      [u.exCut.value, u.exReuse.value, u.exBgOn.value] = was;
      u.exDirtyLo.value.copy(box[0]);
      u.exDirtyHi.value.copy(box[1]);
      renderer.autoClear = auto;
      renderer.setRenderTarget(pr);
    }
    mv.y = y;
    // (its stopped rays resumed, a round a tick, before it is shown: sharp and exact, as many ticks
    // later as it takes)
    if (y === mv.y1 && moveWork() > 0 && !this.moveRound(renderer, camera, mv)) {
      this.fenced(renderer, now, "moveResume");
      return;
    }
    this.fenced(renderer, now, "move");
    if (mv.y < mv.y1) return;
    this.mv = null;
    this.mvDropped = false;
    this.mvMs = now - mv.at;
    this.reprojFrames = (this.reprojFrames || 0) + 1;
    u.exMVP.value.copy(mv.mvp);
    this.show(mv.rt, 1, mv.size, mv.cut, mv.pose);
    this.shows = (this.shows || 0) + 1;
    this.shownVals = mv.vals;
    this.shownAt = mv.at;
    this.rtCut = mv.cut;
    this.prevExact = false;
    this.showing = true;
  }

  /** A round of the moving frame's stopped rays resumed: its target copied,
   *  its finished pixels marked nearer, one look (an occlusion query) for any left, read a tick
   *  later; then a draw a tile over them, each ray MOVE_WORK of work at most (each a step at least).
   *  True once none is left. */
  moveRound(renderer, camera, mv) {
    const gl = renderer.getContext();
    for (const q of this.deadQueries?.splice(0) || []) gl.deleteQuery(q);
    // (the target drawn into before, put back however this returns)
    const pr = renderer.getRenderTarget();
    try {
      return this.moveRoundIn(renderer, camera, mv);
    } finally {
      renderer.setRenderTarget(pr);
    }
  }
  moveRoundIn(renderer, camera, mv) {
    const THREE = this.THREE, gl = renderer.getContext(), u = this.uniforms, rt = mv.rt;
    const r = (mv.res ||= { phase: "start", rounds: 0 });
    const bg = this.bgCam || (this.bgCam = new THREE.Camera());
    if (r.phase === "check") {
      if (!gl.getQueryParameter(r.q, gl.QUERY_RESULT_AVAILABLE)) return false;
      const any = gl.getQueryParameter(r.q, gl.QUERY_RESULT);
      gl.deleteQuery(r.q);
      r.q = null;
      if (!any) {
        // (the rounds the last frames took, for the tests)
        (this.moveRounds ||= []).push(r.rounds);
        if (this.moveRounds.length > 32) this.moveRounds.shift();
        // (a debug: the rays still stopped in the frame as it is shown, read back: none)
        if (globalThis.__marcam?.exactResumeStats) (this.moveStopped ||= []).push(this.countStopped(renderer, rt)[1]);
        return true;
      }
      r.rounds++;
      const was = [u.exReuse.value, u.exGridOn.value, u.exIdentity.value, u.exCut.value, u.exBgOn.value, u.exWorkMax.value];
      u.exReuse.value = 0;
      u.exGridOn.value = 0;
      u.exIdentity.value = 0;
      u.exCut.value = mv.cut;
      u.exBgOn.value = mv.bgOn;
      u.exWorkMax.value = this.scaled(moveWork());
      u.exResume.value = 1;
      u.exResumeState.value = this.mvResumeSrc.texture[0];
      u.exResumeNrm.value = this.mvResumeSrc.texture[2];
      u.exResumePos.value = this.mvResumeSrc.texture[1];
      const auto = renderer.autoClear;
      renderer.autoClear = false;
      renderer.setRenderTarget(rt);
      const timing = this.timeBegin(gl);
      this.drawKind = "moveRound";
      // (a draw a tile: never a draw over a tile's pixels, at any size of the view)
      const sc = rt.scissorTest, size = mv.size;
      rt.scissorTest = true;
      this.withPose(camera, () => {
        this.holePts.matrix.copy(this.mesh.matrix);
        this.holePts.matrixWorld.copy(this.mesh.matrixWorld);
        for (let ty = 0; ty < size.y; ty += 128)
          for (let tx = 0; tx < size.x; tx += 128) {
            rt.scissor.set(tx, ty, Math.min(128, size.x - tx), Math.min(128, size.y - ty));
            renderer.setRenderTarget(rt);
            renderer.render(this.holeScene, camera);
          }
      }, mv.pose);
      rt.scissorTest = sc;
      if (timing) gl.endQuery(this.timer.TIME_ELAPSED_EXT);
      renderer.autoClear = auto;
      u.exResume.value = 0;
      [u.exReuse.value, u.exGridOn.value, u.exIdentity.value, u.exCut.value, u.exBgOn.value, u.exWorkMax.value] = was;
      r.phase = "start";
      return false;
    }
    if (!this.mvResumeSrc || this.mvResumeSrc.width !== rt.width || this.mvResumeSrc.height !== rt.height) {
      this.mvResumeSrc?.dispose();
      this.mvResumeSrc = castTarget(THREE, rt.width, rt.height);
    }
    const src = this.mvResumeSrc, auto = renderer.autoClear;
    renderer.autoClear = false;
    const c = this.resumeCopy.m.uniforms;
    [c.tC.value, c.tP.value, c.tN.value] = rt.texture;
    renderer.setRenderTarget(src);
    renderer.render(this.resumeCopy.sc, bg);
    this.resumeMark.m.uniforms.tP.value = src.texture[1];
    renderer.setRenderTarget(rt);
    renderer.render(this.resumeMark.sc, bg);
    r.q = gl.createQuery();
    gl.beginQuery(gl.ANY_SAMPLES_PASSED_CONSERVATIVE, r.q);
    renderer.render(this.resumeCount.sc, bg);
    gl.endQuery(gl.ANY_SAMPLES_PASSED_CONSERVATIVE);
    renderer.autoClear = auto;
    r.phase = "check";
    return false;
  }

  /** The pixels the moves from segment `a` to `b` can change (their tools' sweeps' boxes, on
   *  the screen) cast again into the whole drawing, if they are not too many of them: true when
   *  done. */
  /** The camera's and the part's pose as they are now, for a drawing cast over several frames:
   *  every frame computes them again, their last bits jittering, and a ray grazing an edge
   *  would go one way in one tile and the other in the next (and differ from one run to the
   *  next). */
  takePose(camera, work) {
    this.castPose = { mwi: camera.matrixWorldInverse.clone(), mw: camera.matrixWorld.clone(), pm: camera.projectionMatrix.clone(), wm: work.matrixWorld.clone() };
  }

  /** `fn` drawn by the pose a drawing began with (see takePose), the camera's and the part's as
   *  they are put back after. */
  withPose(camera, fn, c = this.castPose) {
    if (!c) return fn();
    const k = { mwi: camera.matrixWorldInverse.clone(), mw: camera.matrixWorld.clone(), pm: camera.projectionMatrix.clone(), auto: camera.matrixWorldAutoUpdate, m: this.mesh.matrix.clone(), mwx: this.mesh.matrixWorld.clone(), rm: this.reuseMesh?.matrixWorld.clone(), hm: this.holePts?.matrixWorld.clone() };
    camera.matrixWorldAutoUpdate = false;
    camera.matrixWorldInverse.copy(c.mwi);
    camera.matrixWorld.copy(c.mw);
    camera.projectionMatrix.copy(c.pm);
    this.mesh.matrix.copy(c.wm);
    this.mesh.matrixWorld.copy(c.wm);
    if (this.reuseMesh) this.reuseMesh.matrixWorld.copy(c.wm);
    if (this.holePts) this.holePts.matrixWorld.copy(c.wm);
    fn();
    camera.matrixWorldAutoUpdate = k.auto;
    camera.matrixWorldInverse.copy(k.mwi);
    camera.matrixWorld.copy(k.mw);
    camera.projectionMatrix.copy(k.pm);
    this.mesh.matrix.copy(k.m);
    this.mesh.matrixWorld.copy(k.mwx);
    if (this.reuseMesh && k.rm) this.reuseMesh.matrixWorld.copy(k.rm);
    if (this.holePts && k.hm) this.holePts.matrixWorld.copy(k.hm);
  }

  /** The box (the stock's frame) round the sweeps of segments `a` to `b`: [lo, hi], lo past
   *  hi when they cut nothing. */
  movesBox(a, b) {
    const bx = this.segBoxes;
    // (not known: anywhere)
    if (!bx) return b > a ? [[-1e6, -1e6, -1e6], [1e6, 1e6, 1e6]] : [[1, 1, 1], [-1, -1, -1]];
    const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
    for (let k = Math.max(0, a - this.base); k < b - this.base && 6 * k + 5 < bx.length; k++) {
      if (!(bx[6 * k] <= bx[6 * k + 3])) continue;
      for (let c = 0; c < 3; c++) {
        lo[c] = Math.min(lo[c], bx[6 * k + c]);
        hi[c] = Math.max(hi[c], bx[6 * k + 3 + c]);
      }
    }
    return [lo, hi];
  }

  /** Where of `rt` no ray is wanted, marked in its depth (see matMark): once a frame, before its
   *  holes. */
  markHoles(renderer, rt) {
    renderer.setRenderTarget(rt);
    renderer.render(this.markScene, this.bgCam || (this.bgCam = new this.THREE.Camera()));
  }

  /** The pixels of `rt` no moved sample covers, cast: rows `y0` to `y1` (a pixel of them only, to
   *  have the program built: `one`), in bands of 16 rows, a draw a band's stretch of BAND_WIDE
   *  pixels (half a tile's: never a draw longer than a tile's, a wide view's band split along it). */
  castHoles(renderer, camera, rt, size, one = false, y0 = 0, y1 = size.y) {
    this.holePts.matrix.copy(this.mesh.matrix);
    this.holePts.matrixWorld.copy(this.mesh.matrixWorld);
    const band = 16;
    // (the empty cells for a moving picture's rays only: a ray that skips them ends by another
    // way, its 32 bits in other places, 0.0007 mm off at most; the picture at rest is cast without
    // them, as it always was)
    this.uniforms.exGridOn.value = this.grid && !globalThis.__marcam?.exactNoGrid ? 1 : 0;
    const was = rt.scissorTest;
    rt.scissorTest = true;
    const wide = BAND_WIDE;
    for (let y = y0; y < (one ? y0 + 1 : y1); y += band) {
      for (let x = 0; x < (one ? 1 : size.x); x += wide) {
        rt.scissor.set(x, y, one ? 1 : Math.min(wide, size.x - x), one ? 1 : Math.min(band, y1 - y));
        renderer.setRenderTarget(rt);
        renderer.render(this.holeScene, camera);
      }
    }
    rt.scissorTest = was;
    this.uniforms.exGridOn.value = 0;
  }

  /** The rectangle of the view ([x, y, w, h], pixels) the box lo..hi (the stock's frame) covers
   *  on the screen; null: none of it. */
  screenRect(lo, hi, camera, work, size) {
    if (!(lo[0] <= hi[0])) return null;
    const v = this._v || (this._v = new this.THREE.Vector3());
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (let i = 0; i < 8; i++) {
      v.set(i & 1 ? hi[0] : lo[0], i & 2 ? hi[1] : lo[1], i & 4 ? hi[2] : lo[2]).applyMatrix4(work.matrixWorld).applyMatrix4(camera.matrixWorldInverse);
      // (a corner behind the camera: the whole view)
      if (v.z > -camera.near) return [0, 0, size.x, size.y];
      v.applyMatrix4(camera.projectionMatrix);
      x0 = Math.min(x0, ((v.x + 1) / 2) * size.x);
      y0 = Math.min(y0, ((v.y + 1) / 2) * size.y);
      x1 = Math.max(x1, ((v.x + 1) / 2) * size.x);
      y1 = Math.max(y1, ((v.y + 1) / 2) * size.y);
    }
    x0 = Math.max(0, Math.floor(x0) - 2);
    y0 = Math.max(0, Math.floor(y0) - 2);
    x1 = Math.min(size.x, Math.ceil(x1) + 2);
    y1 = Math.min(size.y, Math.ceil(y1) + 2);
    return x1 > x0 && y1 > y0 ? [x0, y0, x1 - x0, y1 - y0] : null;
  }

  /** The rectangle of the view the stock can be seen in: what a whole frame casts. */
  barRect(camera, work, size) {
    const { lo, hi } = this.data.stock;
    return this.screenRect(lo.map((v) => v - 0.01), hi.map((v) => v + 0.01), camera, work, size) || [0, 0, 1, 1];
  }

  /** The share of the view (0 to 1) the box lo..hi covers on the screen. */
  screenShare(lo, hi, camera, work, size) {
    const r = this.screenRect(lo, hi, camera, work, size);
    return r ? (r[2] * r[3]) / (size.x * size.y) : 0;
  }

  /** The frame before's samples splatted into this view (points, depth-tested) and the view
   *  cast pixel for pixel where they give nothing: holes, edges, and a rolling eighth of the
   *  pixels each frame (a stale or hidden sample is cast afresh within eight frames). */
  reproject(renderer, camera, size, { target = null, cut = this.uniforms.exCut.value, now = performance.now() } = {}) {
    const THREE = this.THREE;
    const prev = this.prev;
    const pw = prev.rt.width, ph = prev.rt.height;
    // the splat: one point a sample of the frame before
    if (!this.splat || this.splatN !== pw * ph) {
      this.splat?.geometry.dispose();
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(3 * pw * ph), 3));
      const mat = new THREE.ShaderMaterial({
        glslVersion: THREE.GLSL3,
        uniforms: { tC: { value: null }, tP: { value: null }, uMVP: { value: new THREE.Matrix4() }, uW: { value: 1 }, uPt: { value: 3 }, uSize: { value: new THREE.Vector2(1, 1) }, uIdentity: { value: 0 } },
        vertexShader: `uniform highp sampler2D tP;
uniform mat4 uMVP;
uniform int uW;
uniform int uIdentity;
uniform float uPt;
uniform vec2 uSize;
flat out ivec2 vQ;
flat out vec2 vScr;
void main() {
  ivec2 q = ivec2(gl_VertexID % uW, gl_VertexID / uW);
  vQ = q;
  vec4 p = texelFetch(tP, q, 0);
  if (p.w < 0.5 || (p.w > 1.5 && uIdentity == 0)) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); gl_PointSize = 1.0; vScr = vec2(-1e6); return; }
  // (a ray stopped at its budget, w 3, no point of its own: kept at its pixel, at the far plane)
  if (p.w > 2.75) { vScr = vec2(q) + 0.5; gl_Position = vec4(vScr / uSize * 2.0 - 1.0, 0.99999, 1.0); gl_PointSize = uPt; return; }
  gl_Position = uMVP * vec4(p.xyz, 1.0);
  // (the view the same: the sample's own pixel, its depth only re-derived, so none slips)
  if (uIdentity == 1) {
    gl_Position.xy = ((vec2(q) + 0.5) / uSize * 2.0 - 1.0) * gl_Position.w;
    // (a point on the near plane's cap: rounded to before it, it was clipped, pixel by pixel)
    gl_Position.z = max(gl_Position.z, -0.99999 * gl_Position.w);
  }
  // (where its hit point lands on the screen, in pixels)
  vScr = (gl_Position.xy / gl_Position.w * 0.5 + 0.5) * uSize;
  gl_PointSize = uPt;
}`,
        fragmentShader: `uniform highp sampler2D tC;
uniform highp sampler2D tP;
flat in ivec2 vQ;
flat in vec2 vScr;
layout(location = 0) out highp vec4 pcOut;
layout(location = 1) out highp vec4 pcPos;
// (every target the cast draws into has three: one output each, or the browser refuses the draw)
layout(location = 2) out highp vec4 pcSpare;
void main() {
  // (a sample stands for the pixels whose centres are within 0.75 pixel of its hit point: its
  // own, and a neighbour none landed in as the view turns; never further, so zooming in leaves
  // the pixels between samples to be cast, none spread over; of the samples of one surface at a
  // pixel, the one nearest its centre kept, by a hair of depth)
  vec2 dd = gl_FragCoord.xy - vScr;
  float d2 = dot(dd, dd);
  if (d2 > 0.5625) discard;
  gl_FragDepth = gl_FragCoord.z + 2e-6 * d2;
  pcOut = texelFetch(tC, vQ, 0);
  pcPos = texelFetch(tP, vQ, 0);
  pcSpare = vec4(0.0);
}`,
      });
      this.splat = new THREE.Points(g, mat);
      this.splat.frustumCulled = false;
      this.splatScene = new THREE.Scene();
      this.splatScene.add(this.splat);
      this.splatN = pw * ph;
    }
    const su = this.splat.material.uniforms;
    su.tC.value = prev.rt.texture[2];
    su.tP.value = prev.rt.texture[1];
    // (this view's matrix: the exact mesh's, as its own drawing sets it)
    this.mesh.updateMatrixWorld();
    const mv = new THREE.Matrix4().multiplyMatrices(camera.matrixWorldInverse, this.mesh.matrixWorld);
    su.uMVP.value.multiplyMatrices(camera.projectionMatrix, mv);
    su.uW.value = pw;
    // (drawn 3 pixels wide, each pixel kept only within 0.75 pixel of the hit point: see the
    // splat's fragment shader)
    su.uPt.value = 3;
    su.uSize.value.set(size.x, size.y);
    su.uIdentity.value = this.identity ? 1 : 0;
    this.uniforms.exIdentity.value = this.identity ? 1 : 0;
    const mk = () => castTarget(THREE, size.x, size.y);
    if (!this.splatRt || this.splatRt.width !== size.x || this.splatRt.height !== size.y) {
      this.splatRt?.dispose();
      this.splatRt = mk();
      for (const r of this.moveRts || []) this.retire(r);
      this.moveRts = [mk(), mk()];
    }
    const pr = renderer.getRenderTarget(), auto = renderer.autoClear;
    const cc = renderer.getClearColor(this._cc || (this._cc = new THREE.Color())), ca = renderer.getClearAlpha();
    renderer.setClearColor(0x000000, 0);
    this.splatRt.scissorTest = false;
    renderer.setRenderTarget(this.splatRt);
    renderer.clear(true, true, false);
    renderer.autoClear = false;
    renderer.render(this.splatScene, camera);
    // the cast, taking the splatted samples where it may
    // (never the one on the screen, nor the one whose samples are moved: a frame given up leaves
    // both as they were)
    if (!target) this.moveAt = this.moveRts[0] === prev.rt || this.moveRts[0] === this.shownRt ? 1 : 0;
    const rt = target || this.moveRts[this.moveAt];
    rt.scissorTest = false;
    renderer.setRenderTarget(rt);
    renderer.clear(true, true, false);
    const u = this.uniforms;
    u.exReuse.value = 1;
    u.exFrame.value = (u.exFrame.value + 1) & 1023;
    u.exReuseColor.value = colorOf(this.splatRt);
    u.exReuseDepth.value = this.splatRt.depthTexture;
    u.exReusePos.value = this.splatRt.texture[1];
    this.reuseMesh.matrix.copy(this.mesh.matrix);
    this.reuseMesh.matrixWorld.copy(this.mesh.matrixWorld);
    renderer.setRenderTarget(rt);
    // (a debug: every hole cast, none filled, globalThis.__marcam.exactHoleRays)
    const rays = !!globalThis.__marcam?.exactHoleRays;
    this.uniforms.exNoFill.value = rays || this.identity ? 1 : 0;
    renderer.render(this.reuseScene, camera);
    // (the view the same: every pixel of the stock has its sample, nothing to cast)
    // (moved: the pixels no sample reaches, a batch at a time over as many frames as it takes,
    // what is shown staying meanwhile: see moveBands)
    let frame = null;
    if (!this.identity) {
      this.backgroundMask(renderer, prev, size, pw, ph);
      this.markHoles(renderer, rt);
      const [, y0, , h] = this.barRect(camera, this.mesh, size);
      frame = {
        rt, cut, vals: this.vals, at: now, y0, y1: y0 + h, y: y0, bgOn: u.exBgOn.value, mvp: u.exMVP.value.clone(), size: size.clone(),
        dirty: [u.exDirtyLo.value.clone(), u.exDirtyHi.value.clone()],
        pose: { mwi: camera.matrixWorldInverse.clone(), mw: camera.matrixWorld.clone(), pm: camera.projectionMatrix.clone(), wm: this.mesh.matrixWorld.clone() },
      };
      u.exBgOn.value = 0;
    }
    this.uniforms.exNoFill.value = 0;
    u.exReuse.value = 0;
    renderer.autoClear = auto;
    renderer.setRenderTarget(pr);
    renderer.setClearColor(cc, ca);
    if (target) return;
    if (frame) {
      this.mv = frame;
      this.moveBands(renderer, camera, now);
      return;
    }
    this.reprojFrames = (this.reprojFrames || 0) + 1;
    this.show(rt, 1, size, cut);
  }

  /** Where the background cannot have become stock since the frame before `prev`: nothing of the
   *  bar moved on the screen further than `reach` pixels, and no stock was within that of it. A
   *  mask of 4 pixel blocks (1: stock that near). Off when the move is long, or part of the bar
   *  is beside or behind the camera. */
  backgroundMask(renderer, prev, size, pw, ph) {
    const THREE = this.THREE, u = this.uniforms;
    u.exBgOn.value = 0;
    if (globalThis.__marcam?.exactAllRays || !prev.mvp || pw !== size.x || ph !== size.y) return;
    const { lo, hi } = this.data.stock;
    const along = (k, f) => lo[k] + f * (hi[k] - lo[k]);
    const least = 0.2 * (hi[0] - lo[0] + 0.5 * Math.max(hi[1] - lo[1], hi[2] - lo[2]));
    const p = this._bp || (this._bp = new THREE.Vector4());
    const a = prev.mvp, b = u.exMVP.value;
    let reach = 0;
    const fs = [0, 0.25, 0.5, 0.75, 1];
    for (const x of fs.map((f) => along(0, f)))
      for (const y of (stockThin(lo, hi, 1) ? [0, 0.5, 1] : fs).map((f) => along(1, f)))
        for (const z of [0, 0.5, 1].map((f) => along(2, f))) {
          p.set(x, y, z, 1).applyMatrix4(a);
          if (p.w < least) return;
          const ax = p.x / p.w, ay = p.y / p.w;
          p.set(x, y, z, 1).applyMatrix4(b);
          if (p.w < least) return;
          reach = Math.max(reach, Math.hypot(((p.x / p.w - ax) / 2) * size.x, ((p.y / p.w - ay) / 2) * size.y));
        }
    // (between those points too, and a pixel's own size)
    reach = 1.25 * reach + 3;
    if (!(reach < 120)) return;
    const w = Math.ceil(size.x / 4), h = Math.ceil(size.y / 4);
    if (!this.bgRts || this.bgRts[0].width !== w || this.bgRts[0].height !== h) {
      for (const r of this.bgRts || []) r.dispose();
      const mk = () => new THREE.WebGLRenderTarget(w, h, { minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter, depthBuffer: false });
      this.bgRts = [mk(), mk(), mk()];
    }
    if (!this.bgQuads) {
      const quad = (body) => {
        const m = new THREE.ShaderMaterial({ glslVersion: THREE.GLSL3, depthTest: false, depthWrite: false, uniforms: { t: { value: null }, n: { value: 1 }, d: { value: new THREE.Vector2(1, 0) } }, vertexShader: "void main() { gl_Position = vec4(position.xy, 0.0, 1.0); }", fragmentShader: `uniform highp sampler2D t;
uniform int n;
uniform ivec2 d;
layout(location = 0) out highp vec4 o;
void main() { ivec2 q = ivec2(gl_FragCoord.xy); ivec2 lim = textureSize(t, 0) - 1; float any = 0.0; ${body} o = vec4(any); }` });
        const q = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), m);
        q.frustumCulled = false;
        const sc = new THREE.Scene();
        sc.add(q);
        return { sc, m };
      };
      this.bgQuads = [
        quad("for (int j = 0; j < 4; j++) for (int i = 0; i < 4; i++) { ivec2 k = 4 * q + ivec2(i, j); if (k.x <= lim.x && k.y <= lim.y && texelFetch(t, k, 0).w > 0.5) any = 1.0; }"),
        quad("for (int i = -n; i <= n; i++) { ivec2 k = q + i * d; if (k.x >= 0 && k.y >= 0 && k.x <= lim.x && k.y <= lim.y && texelFetch(t, k, 0).x > 0.5) any = 1.0; }"),
      ];
    }
    const pr = renderer.getRenderTarget(), auto = renderer.autoClear;
    renderer.autoClear = false;
    const [q1, q2] = this.bgQuads;
    q1.m.uniforms.t.value = prev.rt.texture[1];
    renderer.setRenderTarget(this.bgRts[0]);
    renderer.render(q1.sc, this.bgCam || (this.bgCam = new THREE.Camera()));
    // (widened across, then up and down)
    q2.m.uniforms.n.value = Math.ceil(reach / 4) + 1;
    for (const k of [0, 1]) {
      q2.m.uniforms.t.value = this.bgRts[k].texture;
      q2.m.uniforms.d.value.set(1 - k, k);
      renderer.setRenderTarget(this.bgRts[k + 1]);
      renderer.render(q2.sc, this.bgCam);
    }
    renderer.autoClear = auto;
    renderer.setRenderTarget(pr);
    u.exBgMask.value = this.bgRts[2].texture;
    u.exBgOn.value = 1;
    this.bgReach = reach;
  }

  /** The quad shows `rt`, drawn at `scale` of the view's `size` (and it is kept, with the
   *  view it was drawn for, for the next frame's splat). */
  show(rt, scale, size, cut = this.uniforms.exCut.value, pose = this.prev?.pose) {
    const u = this.quadMat.uniforms;
    this.shownRt = rt;
    this.prev = { rt, cut, pose, mvp: (this.prev?.mvp || new this.THREE.Matrix4()).copy(this.uniforms.exMVP.value) };
    u.tColor.value = colorOf(rt);
    u.tPos.value = rt.texture[1];
    u.uMVP.value.copy(this.prev.mvp);
    const real = this._real || size;
    u.uScale.value.set(rt.width / real.x, rt.height / real.y);
    u.uSize.value.set(size.x, size.y);
    this.shownScale = scale;
    // (a picture of its own: the finish picture, if any, is of another until one is made for it)
    this.shownGen = (this.shownGen || 0) + 1;
    this.finishUse();
  }

  /** The program built ahead, before any playback needs it (a small stand-in, kept: three
   *  keeps a program while a material uses it). */
  static prewarm(THREE, renderer, camera, scene) {
    if (ExactStock.warm) return ExactStock.warm;
    const one = new Float32Array(16);
    const stub = new ExactStock(THREE, { count: 0, pieces: one, nodes: new Float32Array(12), prims: new Float32Array(4), tools: [[1, 0, 0, 0]], stock: { lo: [-1, -1, -1], hi: [0, 1, 1], planes: [[-1, 0, 0, 1], [1, 0, 0, 0]], round: [[0, 0, 0], [1, 0, 0], 1], frames: [], base: 0 } }, () => [0, 0, 0]);
    ExactStock.stub = stub;
    ExactStock.warm = stub.compile(renderer, camera, scene).then(() => true);
    return ExactStock.warm;
  }

  /** The cells of the bar known empty ({grid: their first segments, n, lo, h}): a moving picture's
   *  rays go through them from now on. */
  setGrid(g) {
    const THREE = this.THREE;
    const t = new THREE.Data3DTexture(floats(g.grid), g.n[0], g.n[1], g.n[2]);
    t.format = THREE.RedFormat;
    t.type = THREE.FloatType;
    t.minFilter = t.magFilter = THREE.NearestFilter;
    t.unpackAlignment = 1;
    t.generateMipmaps = false;
    t.needsUpdate = true;
    this.grid?.dispose();
    this.grid = t;
    this.uniforms.exGrid.value = t;
    this.uniforms.exGridLo.value.set(...g.lo);
    this.uniforms.exGridH.value = g.h;
  }

  /** Coloured by the material left on the part (true) or by the operations. */
  setLeft(on) {
    const v = on ? 1 : 0;
    if (this.uniforms.exLeftMode.value !== v) {
      this.uniforms.exLeftMode.value = v;
      this.colorGen = (this.colorGen || 0) + 1;
    }
  }

  /** (Mar, 2026-12-17) Coloured by the surface finish (true): the scallop the toolpaths leave,
   *  worked out from the material left the exact picture's pixels carry, by a pass of its own
   *  (`finishStep`) once the picture is whole and the view is still; the cast itself as for
   *  material left (setLeft(true) with it). Until the picture of the finish is there the quad
   *  shows the material-left colours the cast drew (`finishShown` tells which). */
  setFinish(on) {
    const u = this.quadMat.uniforms;
    on = !!on;
    if (on !== !!this.finishOn) {
      this.finishOn = on;
      if (!on) this.finishFree();
    }
    u.uLeftLo.value = this.uniforms.exLeftLo.value;
    u.uLeftHi.value = this.uniforms.exLeftHi.value;
    this.finishUse();
  }

  /** The share of the bar's box as seen in view `now` (a model-view-projection) that the same box as
   *  seen in view `then` covers (0 to 1), by their screen rectangles: how much of what is on the screen
   *  a finish picture made for `then` can speak for. A box with a corner behind a camera counts as 1. */
  finishOverlap(then, now) {
    const lo = this.barLo, hi = this.barHi;
    if (!lo) return 1;
    const rect = (m) => {
      const e = m.elements;
      let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
      for (let i = 0; i < 8; i++) {
        const x = i & 1 ? hi[0] : lo[0], y = i & 2 ? hi[1] : lo[1], z = i & 4 ? hi[2] : lo[2];
        const w = e[3] * x + e[7] * y + e[11] * z + e[15];
        if (w <= 1e-6) return null;
        const cx = (e[0] * x + e[4] * y + e[8] * z + e[12]) / w, cy = (e[1] * x + e[5] * y + e[9] * z + e[13]) / w;
        x0 = Math.min(x0, cx); x1 = Math.max(x1, cx); y0 = Math.min(y0, cy); y1 = Math.max(y1, cy);
      }
      return [x0, y0, x1, y1];
    };
    const a = rect(then), b = rect(now);
    if (!a || !b) return 1;
    const area = (r) => Math.max(0, r[2] - r[0]) * Math.max(0, r[3] - r[1]);
    const i = [Math.max(a[0], b[0]), Math.max(a[1], b[1]), Math.min(a[2], b[2]), Math.min(a[3], b[3])];
    return area(b) > 0 ? area(i) / area(b) : 1;
  }

  /** How the quad is coloured: 1, by the finish picture made for exactly this picture's view and
   *  size (pixel for pixel); 2, by the last finish picture of this cut, its pixels found where
   *  this view's samples fall in it (the view moving, or another size: each sample's world point
   *  projected into the finish picture and taken where its stored point is within a pixel or two
   *  of it, so the colours never flip to Material left's while the view turns; newly shown stock,
   *  where nothing matches, keeps the material-left colours the cast drew); 0, the cast's
   *  material-left colours (no finish picture yet, or of another cut). */
  finishUse() {
    const f = this.fin, u = this.quadMat.uniforms;
    let mode = 0;
    if (this.finishOn && f && f.cur >= 0 && this.prev && this.shownRt && f.cut === this.prev.cut) {
      // (carried over only where it still covers some of the view: turned or zoomed right away from where it
      // was made, nothing of it is on the screen, and the legend says it waits)
      mode = this.finishOverlap(f.mvp, this.prev.mvp) >= 0.05 ? 2 : 0;
      if (mode && f.w === this.shownRt.width && f.h === this.shownRt.height) {
        const a = f.mvp.elements, b = this.prev.mvp.elements;
        if (a.every((x, i) => Math.abs(x - b[i]) <= 1e-7 * Math.max(1, Math.abs(x)))) mode = 1;
      }
    }
    u.uFinish.value = mode;
    u.tFin.value = mode ? f.rts[f.cur].texture : null;
    this.finishFailed = !!this.finishPass?.failed;
    if (mode) u.uFinMVP.value.copy(f.mvp);
    // (the legend: waiting only where there is no finish picture to show, of this cut)
    this.finishShown = mode > 0;
    // (and whether it is the one for the picture shown, not an older one held while it is made)
    this.finishCurrent = mode === 1 && f.gen === this.shownGen;
  }

  /** (EVALUATION, the surface bake) The stock in its plain colour where no finish colour is drawn (true), not the
   *  material-left colours standing in for the finish: see the quad's uPlain. */
  setPlain(on) {
    const u = this.quadMat.uniforms;
    u.uPlain.value = on ? 1 : 0;
    const c = this.palette?.[0];
    if (c) u.uPlainCol.value.set(c[0], c[1], c[2]);
  }

  /** The finish picture's targets let go (Finish off). */
  finishFree() {
    const f = this.fin;
    this.fin = null;
    this.finBuild = null;
    for (const r of f?.rts || []) this.retire(r);
    this.quadMat.uniforms.uFinish.value = 0;
    this.quadMat.uniforms.tFin.value = null;
    this.finishShown = false;
    this.finishCurrent = false;
  }

  /** The finish pass's program (no compile started here). */
  ensureFinishPass() {
    if (this.finishPass) return this.finishPass;
    const THREE = this.THREE;
    const m = new THREE.ShaderMaterial({
      glslVersion: THREE.GLSL3,
      uniforms: { tPos: { value: null }, tNrm: { value: null }, uMVP: { value: new THREE.Matrix4() }, uFill: { value: 4 }, uFinR: { value: FINISH_WINDOW }, uFinN: { value: 12 }, uFinUncut: { value: FINISH_UNCUT } },
      vertexShader: "void main() { gl_Position = vec4(position.xy, 0.0, 1.0); }",
      // (a pixel's point and its scallop: the point so that a view moved on can find the pixel again)
      fragmentShader: `uniform highp sampler2D tPos;
uniform mat4 uMVP;
uniform int uFill;
${FINISH_LEFT_GLSL}
${FINISH_WALK_GLSL}
layout(location = 0) out highp vec4 pcOut;
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  vec4 at = texelFetch(tPos, p, 0);
  pcOut = vec4(0.0, 0.0, 0.0, -1.0);
  if (at.w < 0.5) return;
  // (a ray stopped short, w 3: its nearest exact neighbour within 4 pixels stands for it, as in the quad)
  ivec2 src = p;
  if (at.w > 2.75) {
    ivec2 lim = textureSize(tPos, 0) - 1;
    int best = 1000;
    for (int j = -uFill; j <= uFill; j++)
      for (int i = -uFill; i <= uFill; i++) {
        ivec2 qn = p + ivec2(i, j);
        if (any(lessThan(qn, ivec2(0))) || any(greaterThan(qn, lim))) continue;
        vec4 pn = texelFetch(tPos, qn, 0);
        if (pn.w < 0.5 || pn.w > 2.5 || i * i + j * j >= best) continue;
        best = i * i + j * j;
        src = qn;
        at = pn;
      }
    if (best == 1000) return;
  }
  pcOut = vec4(at.xyz, exFinishAt(src, at));
}`,
      depthTest: false,
      depthWrite: false,
    });
    const q = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), m);
    q.frustumCulled = false;
    const sc = new THREE.Scene();
    sc.add(q);
    this.finishPass = { sc, m, cam: new THREE.Camera(), ready: false, failed: false, prep: null };
    return this.finishPass;
  }

  /** The finish target: a float RGBA (the pixel's point, its scallop). */
  finishTarget(w, h) {
    const THREE = this.THREE;
    const t = new THREE.WebGLRenderTarget(w, h, { type: THREE.FloatType, format: THREE.RGBAFormat, depthBuffer: false });
    t.texture.minFilter = t.texture.magFilter = THREE.NearestFilter;
    t.texture.generateMipmaps = false;
    return t;
  }

  /** The finish pass's program built and drawn once ahead, off the toggle's path (from `compile`, once
   *  the app has loaded the exact stock, and from `finishStep` if not): for the target it is drawn
   *  into (the program's key has that target's colour space: compiled for the screen, the first
   *  tile would build it at once, the page waiting), and one draw of one pixel for the driver's own
   *  first-draw work. Not ready until then (the quad shows Material left's colours and the legend
   *  waits); never ready if the program did not link (a failed one draws nothing, never a finish of
   *  all blue). */
  prepareFinish(renderer) {
    const fp = this.ensureFinishPass();
    if (fp.prep) return fp.prep;
    const THREE = this.THREE;
    const rt = this.finishTarget(1, 1);
    const prev = renderer.getRenderTarget();
    renderer.setRenderTarget(rt);
    const c = renderer.compileAsync(fp.sc, fp.cam);
    renderer.setRenderTarget(prev);
    const dummy = new THREE.DataTexture(new Float32Array(4), 1, 1, THREE.RGBAFormat, THREE.FloatType);
    dummy.needsUpdate = true;
    fp.prep = c.then(async () => {
      // (the stock gone meanwhile: nothing to draw)
      if (this.gone) {
        dummy.dispose();
        rt.dispose();
        fp.settled = true;
        return;
      }
      const gl = renderer.getContext();
      const u = fp.m.uniforms;
      u.tPos.value = dummy;
      u.tNrm.value = dummy;
      const pr = renderer.getRenderTarget();
      renderer.setRenderTarget(rt);
      renderer.render(fp.sc, fp.cam);
      renderer.setRenderTarget(pr);
      const prog = renderer.properties.get(fp.m).currentProgram;
      fp.failed = !prog || gl.getProgramParameter(prog.program, gl.LINK_STATUS) === false;
      const sync = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
      if (sync) {
        gl.flush();
        await new Promise((done) => {
          const t0 = performance.now();
          const poll = () => {
            if (gl.isContextLost() || gl.getSyncParameter(sync, gl.SYNC_STATUS) === gl.SIGNALED || performance.now() - t0 > 60000) {
              gl.deleteSync(sync);
              done();
            } else setTimeout(poll, 50);
          };
          poll();
        });
      }
      u.tPos.value = u.tNrm.value = null;
      dummy.dispose();
      rt.dispose();
      fp.ready = !fp.failed;
      fp.settled = true;
      this.finishUse();
    }, () => {
      fp.failed = true;
      fp.settled = true;
      this.finishUse();
      rt.dispose();
    });
    return fp.prep;
  }

  /** The last finish batch's time on the GPU's clock, kept once it is done (also the last one of a
   *  picture, which nothing else follows; `gpuDone` keeps it whoever finds the fence signalled, the cast's
   *  job or this). Without a timer the fence is seen done a frame late at least, so the tiles a batch
   *  holds follow the cast's own thresholds (36 and 60 ms) and 16 at most; with one, the budget
   *  (25 ms) and 32. Up by half at most a batch (an empty stretch of the screen costs next to nothing, a
   *  dense one may follow it), down to half. */
  finishTimed(renderer, now) {
    const f = this.fin;
    if (!f) return;
    if (this.batchOf === "finish") this.gpuDone(renderer, now);
    if (this.finMs == null) return;
    const ms = this.finMs, timed = this.finTimer;
    this.finMs = null;
    if (this.batchOf === "finish" && !this.fence) this.batchOf = null;
    f.longestMs = Math.max(f.longestMs, ms);
    // (and what each clock said, the longest of each: a timer far under the fence's is not to be believed)
    f.longestTimerMs = Math.max(f.longestTimerMs || 0, this.finRaw?.gpu ?? 0);
    f.longestFenceMs = Math.max(f.longestFenceMs || 0, this.finRaw?.fence ?? 0);
    f.measured = (f.measured || 0) + 1;
    f.timed = timed;
    const k = timed ? Math.min(1.5, Math.max(0.5, FINISH_BATCH_MS / Math.max(1, ms))) : ms > 60 ? 0.5 : ms < 36 ? 1.5 : 1;
    f.tiles = Math.max(1, Math.min(timed ? 32 : 16, Math.round(f.tiles * k)));
  }

  /** The surface finish's pass (Mar, 2026-12-19: "pretty buggy and freezes": the walk was in the
   *  quad, every frame, over the whole screen). One draw a tile (128 x 128 pixels) of a program of its
   *  own (`prepareFinish`: built ahead), as many tiles a tick as took 25 ms or less on the GPU's
   *  clock (a fence, as the cast's), each pixel its point and its scallop into a float target: the
   *  scallop in mm, -1 off the part, 1e3 uncut. Run only when the exact engine is idle (the picture
   *  whole, the view still, no job, no moving frame): never on a reprojected or a coarse one. Made for the
   *  picture shown (`shownGen`) and its cut; another shown meanwhile ends it, begun again. The quad
   *  keeps showing the last finish picture of this cut (`finishUse`). Returns whether it is at it (a
   *  frame to be drawn). */
  finishStep(renderer, camera, now, busy) {
    if (!this.finishOn) return false;
    this.finishTimed(renderer, now);
    if (busy || !this.showing || !this.prevExact || !this.complete || this.mv || this.job || !this.shownRt || !this.prev?.mvp) return false;
    const THREE = this.THREE, rt = this.shownRt, gen = this.shownGen, cut = this.prev.cut;
    // (the picture shown is the one the finish picture is of: nothing to do)
    this.finishUse();
    const f0 = this.fin;
    if (f0 && f0.gen === gen && f0.cut === cut && f0.w === rt.width && f0.h === rt.height && this.finishShown) return false;
    const fp = this.ensureFinishPass();
    if (fp.failed) return false;
    if (!fp.ready) {
      // (not built ahead: built now, off this tick; the quad shows Material left's colours until)
      this.prepareFinish(renderer);
      return true;
    }
    if (!this.gpuDone(renderer, now)) return true;
    // (the targets: one shown, one built, of the picture's size)
    let f = this.fin;
    const u0 = this.quadMat.uniforms;
    if (!f || f.w !== rt.width || f.h !== rt.height) {
      // (the quad let go of the old targets before they are)
      u0.uFinish.value = 0;
      u0.tFin.value = null;
      for (const r of f?.rts || []) if (r) this.retire(r);
      f = this.fin = { rts: [null, null], cur: -1, gen: -1, cut: -1, w: rt.width, h: rt.height, mvp: this.prev.mvp.clone(), tiles: 1, draws: 0, longestMs: 0, measured: 0 };
      this.finBuild = null;
      this.finishUse();
    }
    let b = this.finBuild;
    if (!b || b.gen !== gen || b.rt !== rt || b.cut !== cut) b = this.finBuild = { gen, rt, cut, cursor: 0, into: f.cur === 0 ? 1 : 0, mvp: this.prev.mvp.clone(), from: now };
    // (the second target made while the picture is, not kept: one is all that is held at rest)
    f.rts[b.into] ||= this.finishTarget(f.w, f.h);
    const T = 128, cols = Math.ceil(f.w / T), rows = Math.ceil(f.h / T), target = f.rts[b.into];
    const pr = renderer.getRenderTarget();
    const u = fp.m.uniforms;
    u.tPos.value = rt.texture[1];
    u.tNrm.value = rt.texture[2];
    u.uMVP.value.copy(b.mvp);
    const gl = renderer.getContext();
    const timing = this.timeBegin(gl);
    target.scissorTest = true;
    for (let n = 0; n < f.tiles && b.cursor < cols * rows; n++, b.cursor++) {
      const cx = b.cursor % cols, cy = Math.floor(b.cursor / cols);
      target.scissor.set(cx * T, cy * T, Math.min(T, f.w - cx * T), Math.min(T, f.h - cy * T));
      renderer.setRenderTarget(target);
      renderer.render(fp.sc, fp.cam);
      f.draws++;
    }
    target.scissorTest = false;
    if (timing) gl.endQuery(this.timer.TIME_ELAPSED_EXT);
    renderer.setRenderTarget(pr);
    this.fenced(renderer, now, "finish");
    if (b.cursor >= cols * rows) {
      // (whole: shown from now, the one before let go of; its time and mvp the picture's)
      const old = f.cur;
      f.cur = b.into;
      f.gen = b.gen;
      f.cut = b.cut;
      f.mvp.copy(b.mvp);
      this.finBuild = null;
      f.builtMs = now - b.from;
      this.finishUse();
      // (the one before let go of, the quad on the new one)
      if (old >= 0 && f.rts[old]) {
        this.retire(f.rts[old]);
        f.rts[old] = null;
      }
    }
    return true;
  }

  /** The material-left ramp's extents (mm): blue at `lo`, red at `hi`. */
  setLeftRange(lo, hi) {
    // (the surface finish lights its colours as the cast lit these)
    this.quadMat.uniforms.uLeftLo.value = lo;
    this.quadMat.uniforms.uLeftHi.value = hi;
    const u = this.uniforms;
    if (u.exOvercut.value !== overcut.mm) {
      u.exOvercut.value = overcut.mm;
      if (u.exLeftMode.value === 1) this.colorGen = (this.colorGen || 0) + 1;
    }
    if (u.exLeftLo.value !== lo || u.exLeftHi.value !== hi) {
      u.exLeftLo.value = lo;
      u.exLeftHi.value = hi;
      // (how far the part is looked for, kept with each sample: changed, the view cast again)
      u.exLeftR.value = Math.min(10, Math.max(2, hi));
      // (drawn again whole, every sample coloured afresh: none moved on in the old colours)
      if (u.exLeftMode.value === 1) this.colorGen = (this.colorGen || 0) + 1;
    }
  }

  /** Show the stock cut by the segments before `n`. */
  setCut(n) {
    // (a setup before's cuts, where the stock was carried in, come first)
    this.uniforms.exCut.value = n + this.base;
  }

  /** The operations' colours again (tag -> [r, g, b]; 0 the uncut stock's). */
  recolor(opColor) {
    const THREE = this.THREE;
    this.colorGen = (this.colorGen || 0) + 1;
    const w = Math.max(2, this.maxTag + 1);
    const data = new Float32Array(w * 4);
    // (the operations' colours, kept: tag -> [r, g, b], 0 the uncut stock's; for whoever checks
    // what is drawn)
    this.palette = [];
    for (let i = 0; i < w; i++) {
      const c = opColor(i) || [1, 0, 1];
      data.set([c[0], c[1], c[2], this.intended?.has(i) ? 0 : 1], 4 * i);
      this.palette.push([c[0], c[1], c[2]]);
    }
    this.opsTex?.dispose();
    const t = (this.opsTex = new THREE.DataTexture(data, w, 1, THREE.RGBAFormat, THREE.FloatType));
    t.minFilter = t.magFilter = THREE.NearestFilter;
    t.needsUpdate = true;
    this.uniforms.exOps.value = t;
    this.uniforms.exOpCount.value = w;
  }

  dispose() {
    this.quad.parent?.remove(this.quad);
    this.quad.geometry.dispose();
    this.quadMat.dispose();
    this.finishFree();
    // (the finish pass's material not while its program is still being compiled: three polls it, and a
    // material disposed meanwhile has no program to ask, a page error out of its timer)
    this.gone = true;
    this.tail?.stop(this.tailAb);
    const fp = this.finishPass;
    if (fp) {
      const drop = () => {
        fp.sc.children[0]?.geometry.dispose();
        fp.m.dispose();
      };
      if (fp.prep && !fp.settled) fp.prep.then(drop, drop);
      else drop();
    }
    this.rt?.dispose();
    for (const r of this.bgRts || []) r.dispose();
    for (const r of this.moveRts || []) r?.dispose();
    for (const r of this.retired || []) r.dispose();
    this.splatRt?.dispose();
    this.splat?.geometry.dispose();
    this.splat?.material.dispose();
    this.mesh.geometry.dispose();
    this.mesh.material.dispose();
    this.matReuse.dispose();
    this.matHoles.dispose();
    this.matMark.dispose();
    for (const k of [this.resumeCopy, this.resumeMark, this.resumeCount]) k.m.dispose();
    this.resumeSrc?.dispose();
    this.holeGeo?.dispose();
    this.grid?.dispose();
    for (const t of this.textures) t.dispose();
    for (const t of this.partTextures) t.dispose();
    this.opsTex?.dispose();
  }
}
