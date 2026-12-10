cmake_minimum_required(VERSION 3.24)
project(meetily_cohere_helper LANGUAGES C CXX)
include(FetchContent)
set(TRANSCRIBE_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(TRANSCRIBE_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
set(TRANSCRIBE_BUILD_TOOLS OFF CACHE BOOL "" FORCE)
set(TRANSCRIBE_BUILD_SHARED OFF CACHE BOOL "" FORCE)
set(GGML_NATIVE OFF CACHE BOOL "" FORCE)
set(GGML_METAL_EMBED_LIBRARY ON CACHE BOOL "" FORCE)
# A separate process isolates this ggml version from whisper.cpp/llama.cpp.
FetchContent_Declare(transcribe
  GIT_REPOSITORY https://github.com/handy-computer/transcribe.cpp.git
  GIT_TAG fcdf11ce393741db1bf7a84c9d3b6d74c6684866)
FetchContent_MakeAvailable(transcribe)
# Pinned upstream uses CMAKE_SOURCE_DIR for this include, which points to
# Meetily when consumed as a subdirectory rather than built standalone.
target_include_directories(transcribe PUBLIC "${transcribe_SOURCE_DIR}/include")
add_executable(cohere-helper main.cpp)
target_compile_features(cohere-helper PRIVATE cxx_std_17)
target_link_libraries(cohere-helper PRIVATE transcribe)
install(TARGETS cohere-helper RUNTIME DESTINATION .)
