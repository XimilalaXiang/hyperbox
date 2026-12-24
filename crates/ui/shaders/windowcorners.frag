// How much of the window goes at a corner: all of it outside the circle, one device pixel soft.
#version 440

layout(location = 0) in vec2 distance_;
layout(location = 0) out vec4 fragColor;

void main() {
    float d = length(distance_);
    fragColor = vec4(0.0, 0.0, 0.0, clamp((d - 1.0) / fwidth(d) + 0.5, 0.0, 1.0));
}
