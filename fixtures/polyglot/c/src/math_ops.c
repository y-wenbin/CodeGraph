#include "math_ops.h"

int vec2_dot(Vec2 a, Vec2 b) {
    return a.x * b.x + a.y * b.y;
}

int compute_energy(Vec2 v) {
    return vec2_dot(v, v);
}
