# CMake toolchain file for release builds on Windows. Manifold (C++) has to use
# the same static C++ runtime as Rust's +crt-static, so shim.exe doesn't need the
# Visual C++ Redistributable (msvcp140.dll), which a clean Windows doesn't have.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded")
