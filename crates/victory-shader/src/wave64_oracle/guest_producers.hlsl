// Independent host projection of the guest mask-chain fixture.
// DPP edge values are explicit hypotheses, never native AMD observations.
cbuffer Inputs : register(b0) { uint2 inputExec; uint flags; uint spare; }
groupshared uint vote[64];

[WaveSize(32)]
[numthreads(64,1,1)]
void main(uint lane : SV_GroupIndex)
{
    uint local = WaveGetLaneIndex();
    uint addend = 200 + 3 * lane;
    uint input = 100 + lane;
    uint previous = WaveReadLaneAt(input, (local & ~15u) | ((local - 1) & 15));
    uint clamped = WaveReadLaneAt(input, local & ~15u);
    bool boundary = (lane & 15) == 0;
    bool active = ((inputExec[lane >> 5] >> (lane & 31)) & 1) != 0;
    vote[lane] = uint(active && float(lane) > 31.5)
        | (uint(active) << 4) | ((lane & 3) << 8);
    GroupMemoryBarrierWithGroupSync();
    RWByteAddressBuffer result = ResourceDescriptorHeap[0];
    if (boundary)
    {
        uint index = 64 + 16 * (lane >> 4);
        // zero, clamp, row wrap, preserve old destination.
        result.Store4(index, uint4(addend, addend + clamped, addend + previous, 999));
    }
    if (lane == 0)
    {
        uint2 vcc = 0;
        for (uint i = 0; i < 32; ++i)
        {
            vcc.x |= (vote[i] & 1) << i;
            vcc.y |= (vote[i + 32] & 1) << i;
        }
        uint2 selected = (flags & 0x200) == 0 ? inputExec : uint2(0,0);
        vcc ^= selected;
        uint2 narrowed = inputExec & vcc;
        bool nonempty = any(narrowed);
        uint first = narrowed.x != 0 ? firstbitlow(narrowed.x)
            : narrowed.y != 0 ? 32 + firstbitlow(narrowed.y) : ~0u;
        uint2 cmpx = 0;
        if (nonempty)
            cmpx[first >> 5] = 1u << (first & 31);
        result.Store4(0, uint4(vcc, narrowed));
        result.Store4(16, uint4(nonempty, !nonempty, first, cmpx.x));
        result.Store4(32, uint4(cmpx.y, inputExec, nonempty));
        result.Store4(48, uint4(vcc, 0, 0));
        uint rounds = 0, trace = 0;
        for (uint iteration = 0; iteration < 4; ++iteration)
        {
            uint survivors = 0;
            for (uint i = 0; i < 64; ++i)
                survivors += uint((vote[i] & 16) != 0 && (vote[i] >> 8) > iteration);
            ++rounds;
            trace = (trace << 8) | survivors;
            if (survivors == 0)
                break;
        }
        result.Store4(128, uint4(rounds, trace, inputExec));
    }
}
