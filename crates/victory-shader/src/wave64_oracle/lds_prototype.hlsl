// Explicitly synchronized LDS fixture, independent of the guest shaders.
groupshared uint payload[2];

[WaveSize(32)]
[numthreads(64, 1, 1)]
void main(uint lane : SV_GroupIndex)
{
    if (lane == 0)
    {
        payload[0] = 1;
        payload[1] = 99;
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0 || lane == 32)
    {
        InterlockedOr(payload[0], lane == 0 ? 2 : 4);
        InterlockedMin(payload[1], lane == 0 ? 40 : 12);
    }
    GroupMemoryBarrierWithGroupSync();
    RWByteAddressBuffer result = ResourceDescriptorHeap[0];
    result.Store2(lane * 8, uint2(payload[0], payload[1]));
}
