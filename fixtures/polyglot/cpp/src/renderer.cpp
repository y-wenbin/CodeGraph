#include "renderer.hpp"

namespace engine {

std::string CanvasRenderer::render(const std::string& scene) const {
    return "canvas:" + scene;
}

std::string render_frame(const CanvasRenderer& r, const std::string& name) {
    return r.render(name);
}

} // namespace engine
