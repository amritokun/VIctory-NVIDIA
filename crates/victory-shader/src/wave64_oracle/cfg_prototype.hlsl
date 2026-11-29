// One 64-thread workgroup, exactly two physical Wave32s. Group memory is a
// test transport, not an implementation of guest LDS. All barriers are uniform.
#if SHAPE == 0
#define GRID 64, 1, 1
#elif SHAPE == 1
#define GRID 4, 4, 4
#else
#define GRID 8, 8, 1
#endif

cbuffer Inputs : register(b0) { uint2 initialExec; uint sourceLane; uint fault; }
groupshared uint pc, predecessor, errorCode, iteration;
groupshared uint2 exec64, vcc64;
groupshared uint scalarRead, scalarFirst, scalarPhi, scc;
groupshared uint path[3];
groupshared uint published[2], packetPc[2], packetPred[2], packetExec[2], packetVcc[2];
groupshared uint source[64], accumulators[64], votes[64];

[WaveSize(32)]
[numthreads(GRID)]
void main(uint groupIndex : SV_GroupIndex)
{
    // Multidimensional dispatches need not pack flattened thread IDs in
    // Wave32 lane order. The wave containing group index 0 is the low half.
    uint halfId = WaveActiveMin(groupIndex) == 0 ? 0 : 1;
    uint lane = halfId * 32 + WaveGetLaneIndex();
    bool validLayout = WaveGetLaneCount() == 32 && WaveActiveCountBits(true) == 32;
    uint own = 100 + lane;
    uint perm = 999, rank = 0, accumulator = 0;
    source[lane] = own;
    if (lane == 0)
    {
        pc = 0; predecessor = ~0u; errorCode = 0; iteration = 0;
        exec64 = initialExec; vcc64 = 0;
        scalarRead = 0; scalarFirst = 0; scalarPhi = 0; scc = 0;
        path[0] = 0; path[1] = 0; path[2] = 0;
    }
    GroupMemoryBarrierWithGroupSync();
    for (uint tick = 0; tick < 24; ++tick)
    {
        uint current = pc;
        uint incoming = predecessor;
        if (current == 11 || errorCode != 0)
            break;
        bool active = ((exec64[halfId] >> (lane & 31)) & 1) != 0;
        if (current == 9)
        {
            // The fixture first applies FI=0 with EXEC full. Then it applies
            // FI=1 to the odd rows while their paired even rows are inactive.
            uint peerRow = (lane & ~15u) ^ 16;
            perm = source[peerRow + (((lane & 16) != 0) ? 15 : 0)];
            rank = countbits((1u << (lane & 31)) - 1) + 32 * halfId;
        }
        if (current == 10 && active)
            ++accumulator;
        accumulators[lane] = accumulator;
        votes[lane] = uint(active && (current != 10 || (lane & 3) > iteration))
            | (uint(active && own < 999) << 1);
        GroupMemoryBarrierWithGroupSync();
        // Use the two fixed group-index representatives even on layout failure.
        if ((lane & 31) == 0)
        {
            published[halfId] = validLayout && !(fault == 1 && current == 0 && halfId == 1);
            packetPc[halfId] = current;
            packetPred[halfId] = incoming ^ uint(fault == 2 && current == 3 && halfId == 1);
            uint localExec = 0, localVcc = 0;
            for (uint bit = 0; bit < 32; ++bit)
            {
                uint vote = votes[lane + bit];
                localExec |= (vote & 1) << bit;
                localVcc |= (vote >> 1) << bit;
            }
            packetExec[halfId] = localExec;
            packetVcc[halfId] = localVcc;
        }
        GroupMemoryBarrierWithGroupSync();
        if (lane == 0)
        {
            if (!(published[0] && published[1]))
                errorCode = 1;
            else if (packetPc[0] != current || packetPc[1] != current ||
                     packetPred[0] != incoming || packetPred[1] != incoming)
                errorCode = 2;
            else
            {
                uint next = current + 1;
                uint2 combined = uint2(packetExec[0], packetExec[1]);
                switch (current)
                {
                case 0: next = any(combined) ? 2 : 1; break;
                case 1: case 2: path[0] = current; next = 3; break;
                case 3:
                    scalarPhi = incoming == 1 ? 10 : 20;
                    vcc64 = uint2(packetVcc[0], packetVcc[1]);
                    next = any(vcc64) ? 5 : 4;
                    break;
                case 4: case 5: path[1] = current; next = 6; break;
                case 6:
                    scalarPhi += incoming == 4 ? 100 : 200;
                    scalarRead = source[sourceLane];
                    scc = scalarRead >= 132;
                    next = scc != 0 ? 8 : 7;
                    break;
                case 7: case 8: path[2] = current; next = 9; break;
                case 9:
                    scalarPhi += incoming == 7 ? 1000 : 2000;
                    scalarFirst = source[combined.x != 0 ? firstbitlow(combined.x)
                        : combined.y != 0 ? 32 + firstbitlow(combined.y) : 0];
                    exec64 = ~0u;
                    break;
                case 10:
                    if (incoming != (iteration == 0 ? 9 : 10))
                        errorCode = 2;
                    else
                    {
                        ++iteration;
                        exec64 = combined;
                        scc = any(combined);
                        next = scc != 0 ? 10 : 11;
                    }
                    break;
                }
                if (errorCode == 0)
                {
                    predecessor = current;
                    pc = next;
                }
            }
        }
        GroupMemoryBarrierWithGroupSync();
    }
    RWByteAddressBuffer result = ResourceDescriptorHeap[0];
    uint status = errorCode != 0 ? errorCode : pc != 11 ? 3 : 0;
    if (lane < 16)
    {
        uint header[16] = { status, path[0], path[1], path[2], scalarPhi, scalarRead,
            scalarFirst, iteration, accumulators[sourceLane], predecessor,
            vcc64.x, vcc64.y, scc, 0, 0, 0 };
        result.Store(4 * lane, status != 0 && lane != 0 ? 0 : header[lane]);
    }
    result.Store4(64 + 16 * lane, status != 0 ? uint4(0, 0, 0, 0)
        : uint4(own, perm, rank, accumulator));
}
