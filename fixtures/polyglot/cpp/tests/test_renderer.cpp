#include "renderer.hpp"

void test_canvas_renderer() {
    engine::CanvasRenderer r;
    auto out = r.render("main");
    (void)out;
}
