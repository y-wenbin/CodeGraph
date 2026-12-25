#pragma once
#include <string>

namespace engine {

class BaseRenderer {
public:
    virtual ~BaseRenderer() = default;
    virtual std::string render(const std::string& scene) const = 0;
};

class CanvasRenderer : public BaseRenderer {
public:
    std::string render(const std::string& scene) const override;
};

} // namespace engine
