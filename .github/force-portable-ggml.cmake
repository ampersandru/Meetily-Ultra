# Based on Zackriya-Solutions/meetily 41daaa5 (MIT).
# whisper-rs-sys 0.11.1 forwards CMAKE_* variables, not plain GGML_* env vars.
# project() runs before ggml options/FindSIMD; cover nested projects and stale caches.
if(NOT CMAKE_SYSTEM_NAME STREQUAL "Windows")
    return()
endif()
if(NOT CMAKE_SYSTEM_PROCESSOR MATCHES "^(AMD64|amd64|x86_64|X86_64)$")
    return()
endif()
set(GGML_NATIVE OFF CACHE BOOL "Disable build-host CPU specialization" FORCE)
foreach(flag AVX AVX2 FMA F16C)
    set(GGML_${flag} ON CACHE BOOL "Windows AVX2 baseline" FORCE)
endforeach()
foreach(flag AVX512 AVX512_VBMI AVX512_VNNI AVX512_BF16 AVX_VNNI AVX_VNNI_INT8 AVX_NE_CONVERT AMX_TILE AMX_INT8 AMX_BF16 AMX)
    set(GGML_${flag} OFF CACHE BOOL "Exclude instructions beyond the Windows AVX2 baseline" FORCE)
endforeach()
# Do not change GGML_CUDA/VULKAN or GPU architecture selection.
set(MEETILY_WINDOWS_CPU_BASELINE "avx2-v1" CACHE STRING "Portable native policy receipt" FORCE)
