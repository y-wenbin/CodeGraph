#include "math_ops.h"

int test_vec2_dot(void) {
    Vec2 a = {3, 4};
    return vec2_dot(a, a) == 25 ? 0 : 1;
}
