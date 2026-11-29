// NVIDIA/DXIL host mapping probe, not execution of AMD native opcodes.
// One physical Wave32 carries two virtual VGPR slots. No barriers or LDS.
[WaveSize(32)]
[numthreads(32, 1, 1)]
void main()
{
    uint lane = WaveGetLaneIndex();
    uint low = 100 + lane;
    uint high = 132 + lane;
    uint2 exec = uint2(0, WaveActiveBallot(lane >= 15).x);
    uint2 vcc = uint2(0, WaveActiveBallot(lane == 7).x);
    uint2 empty = uint2(0, 0);

    uint first = exec.x != 0
        ? WaveReadLaneAt(low, firstbitlow(exec.x | uint(exec.x == 0)))
        : WaveReadLaneAt(high, firstbitlow(exec.y));
    uint emptyFirst = WaveReadLaneAt(low, empty.x == 0 && empty.y == 0 ? 0 : 31);
    uint half32 = WaveReadLaneAt(low, (128 >> 2) & 31);
    uint mod64 = WaveReadLaneAt(high, (128 >> 2) & 31);
    uint half32Upper = WaveReadLaneAt(high, 0);
    uint mod64Upper = WaveReadLaneAt(low, 0);
    uint permlane = WaveReadLaneAt(low, (lane & 16) | ((lane ^ 1) & 15));
    uint permlanex = WaveReadLaneAt(low, ((lane & 16) ^ 16) | ((lane ^ 1) & 15));
    uint path = (exec.x | exec.y) == 0 ? 1 : 2;
    path += (vcc.x | vcc.y) == 0 ? 4 : 8;
    // Match the CPU's branch on an SCC supplied by the producer test fixture.
    path += first == 147 ? 32 : 16;

    if (lane == 31)
    {
        RWByteAddressBuffer result = ResourceDescriptorHeap[0];
        result.Store4(0, uint4(exec.y, vcc.y, first, emptyFirst));
        result.Store4(16, uint4(half32, mod64, half32Upper, mod64Upper));
        result.Store4(32, uint4(permlane, permlanex, path, WaveGetLaneCount()));
        // Explicit FI=0 hypotheses, not AMD observations. The fixture has
        // inactive sources 30 and 14 and an old destination of 999.
        result.Store4(48, uint4(999, 0, permlane, permlane));
        result.Store4(64, uint4(999, 0, permlanex, permlanex));
        result.Store(80, half32Upper); // Readlane from lane 32 outside the logical EXEC above.
    }
}
