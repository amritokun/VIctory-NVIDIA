#if LAYOUT % 3 == 0
#define SHAPE 64,1,1
#elif LAYOUT % 3 == 1
#define SHAPE 4,4,4
#else
#define SHAPE 8,8,1
#endif
#if LAYOUT >= 3
[WaveSize(32)]
#endif
[numthreads(SHAPE)]
void main(uint flat : SV_GroupIndex)
{
    uint first = WaveActiveMin(flat);
    RWByteAddressBuffer result = ResourceDescriptorHeap[0];
    result.Store4(16 * flat, uint4(flat, first, WaveGetLaneIndex(), WaveGetLaneCount()));
}
