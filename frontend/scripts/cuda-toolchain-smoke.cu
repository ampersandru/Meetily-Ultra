#include <cuda_runtime.h>
#include <cuda.h>
#include <cublas_v2.h>
#include <nvml.h>

// Compile/link only: hosted Windows runners need no GPU or display driver.
__global__ void smoke_kernel(float *value) { value[threadIdx.x] += 1.0f; }
int main() {
    cublasHandle_t handle;
    cuInit(0);
    cublasCreate(&handle);
    smoke_kernel<<<1, 1>>>(nullptr);
    return 0;
}
