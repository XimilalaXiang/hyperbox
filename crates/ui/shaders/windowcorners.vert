// A window corner's square (cpp/windowcorners.cpp): `from` is the distance from the corner's
// circle, in radii.
#version 440

layout(location = 0) in vec4 vertex;
layout(location = 1) in vec2 from;
layout(location = 0) out vec2 distance_;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
};

void main() {
    distance_ = from;
    gl_Position = qt_Matrix * vertex;
}
