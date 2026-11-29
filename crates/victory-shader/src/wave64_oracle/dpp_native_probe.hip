// Standalone native probe. Dispatch exactly one 64-thread block in Wave64
// mode. Host must allocate 128 dwords and guard device execution externally.
#include <hip/hip_runtime.h>
#include <cstdio>
#include <cstdlib>

extern "C" __global__ __launch_bounds__(64)
void wave64_dpp_edge(unsigned *out) {
    const unsigned lane = threadIdx.x;
    const unsigned value = 100 + lane;
    unsigned same_register, distinct_register = 999;
    // Original two words force the exact v_add_nc_u32 v2,v2,v2 form.
    asm volatile("v_mov_b32 v2, %1\n\t"
                 ".long 0x4a0404fa, 0xff091102\n\t"
                 "v_mov_b32 %0, v2"
                 : "=v"(same_register) : "v"(value) : "v2");
    const unsigned addend = 200 + 3 * lane;
    asm volatile("v_add_nc_u32 %0, %1, %2 row_shr:1 row_mask:0xf bank_mask:0xf bound_ctrl:1"
                 : "+v"(distinct_register) : "v"(value), "v"(addend));
    out[2 * lane] = warpSize == 64 ? same_register : ~0u;
    out[2 * lane + 1] = warpSize == 64 ? distinct_register : ~0u;
}

static void check(hipError_t status) {
    if (status != hipSuccess) {
        std::fprintf(stderr, "%s\n", hipGetErrorString(status));
        std::exit(1);
    }
}

int main() {
    unsigned *device = nullptr;
    unsigned observed[128] = {};
    check(hipMalloc(&device, sizeof(observed)));
    hipLaunchKernelGGL(wave64_dpp_edge, dim3(1), dim3(64), 0, 0, device);
    check(hipGetLastError());
    check(hipMemcpy(observed, device, sizeof(observed), hipMemcpyDeviceToHost));
    check(hipFree(device));
    if (observed[0] == ~0u) {
        std::fputs("Wave64 required\n", stderr);
        return 2;
    }
    for (unsigned row = 0; row < 4; ++row) {
        const unsigned lane = 16 * row;
        std::printf("lane=%u in_place=%u distinct=%u control_neighbor=%u\n",
                    lane, observed[2 * lane], observed[2 * lane + 1], observed[2 * lane + 3]);
    }
}
