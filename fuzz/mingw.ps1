# Run from the project root with MinGW-w64 on PATH.
# GCC lacks MSVC alternatename pragmas and Clang's function_start.
# Keep the counter sentinels ordered and compare actual callback addresses.
$previous = $env:CXXFLAGS
try {
    $env:CXXFLAGS='-fno-toplevel-reorder -fno-data-sections -D__pragma(x)=__attribute__((weak)) -D__builtin_function_start(x)=([](){void*volatile/**/p=(void*)(&x);return/**/p;}())'
    cargo +nightly fuzz run parse --sanitizer none -- -runs=1000000
    if ($LASTEXITCODE) { throw "cargo-fuzz failed" }
} finally {
    $env:CXXFLAGS = $previous
}
