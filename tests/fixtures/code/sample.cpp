#include <vector>
#include "widget.h"

namespace ui {

template <typename T>
class Widget : public Base {
public:
    Widget(int w) : width_(w), h{1} {}
    virtual ~Widget() = default;
    int width() const { return width_; }
    virtual void draw(Canvas &c) = 0;
    bool operator==(const Widget &o) const;

private:
    int width_;
    struct Impl {
        int a;
    };
};

enum class Mode : int { On, Off };

using Callback = std::function<void(int)>;

template <typename T>
T clamp(T v, T lo, T hi) {
    return v;
}

}  // namespace ui

void ui::Widget::resize(int w) {
    width_ = w;
}

struct Pod {
    int a;
};

int main() { return 0; }
