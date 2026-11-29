// Own transport memory, separate from the two guest LDS dwords.
cbuffer Inputs : register(b0) { uint testCase; uint3 pad; }
groupshared uint guestLds[2];
groupshared uint4 tags[2];
groupshared uint present[2], complete[2], status;

[WaveSize(32)]
[numthreads(64,1,1)]
void main(uint index : SV_GroupIndex)
{
    uint halfId = WaveActiveMin(index) == 0 ? 0 : 1;
    bool leader = WaveIsFirstLane();
    uint lane = halfId * 32 + WaveGetLaneIndex();
    uint epochs = testCase == 4 || testCase == 7 || testCase == 11 ? 2 : 1;
    uint2 readback = 0;
    uint accepted = 0;
    if (lane == 0)
        status = 0;
    GroupMemoryBarrierWithGroupSync();
    for (uint epoch = 0; epoch < epochs; ++epoch)
    {
        for (uint phase = 0; phase < 2; ++phase)
        {
            // Fixture-only perturbation of issue order. Both waves always
            // execute both rendezvous, including an EXEC-empty guest half.
            uint first = (testCase == 1 || testCase == 2) ? 1 : 0;
            for (uint turn = 0; turn < 2; ++turn)
            {
                bool concurrent = phase == 1 && (testCase == 9 || testCase == 11);
                if (leader && (concurrent ? turn == 0 : halfId == (first ^ turn)) && status == 0)
                {
                    if (phase == 0 && halfId == 0)
                    {
                        guestLds[0] = 1;
                        guestLds[1] = 99;
                    }
                    if (phase == 1 && !(testCase == 6 && halfId == 1))
                    {
                        InterlockedOr(guestLds[0], halfId == 0 ? 2 : 4);
                        InterlockedMin(guestLds[1], halfId == 0 ? 40 : 12);
                    }
                }
                GroupMemoryBarrierWithGroupSync();
            }
            // Completion/visibility is supplied by the uniform group sync
            // above, never by the following mailbox stores or by atomics.
            uint4 want = uint4(0x2fc + 4*phase, 0x2f8 + 4*phase, epoch, phase);
            for (uint publication = 0; publication < 2; ++publication)
            {
                bool delayed = testCase == 2 && halfId == 1;
                if (leader && publication == uint(delayed))
                {
                    uint4 tag = want;
                    bool inject = halfId == 1 && phase == 1;
                    if (inject && testCase == 4 && epoch != 0) tag.z -= 1;
                    if (inject && testCase == 5) tag.y ^= 4;
                    if (inject && testCase == 12) tag.x ^= 4;
                    if (inject && testCase == 13) tag.w ^= 1;
                    tags[halfId] = tag;
                    present[halfId] = !(inject && testCase == 3);
                    complete[halfId] = !(inject && testCase == 10);
                }
                GroupMemoryBarrierWithGroupSync();
            }
            if (lane == 0 && status == 0)
            {
                if (!(present[0] && present[1])) status = 1;
                else if (any(tags[0] != want) || any(tags[1] != want)) status = 2;
                else if (!(complete[0] && complete[1])) status = 3;
                // Inject a missing visibility certificate, not an actual race.
                else if (phase == 1 && testCase == 14) status = 4;
            }
            GroupMemoryBarrierWithGroupSync();
            if (phase == 1 && status == 0 && lane == 32)
            {
                readback = uint2(guestLds[0], guestLds[1]);
                accepted = epoch + 1;
            }
            // Finish the READ before a new epoch can reuse its address.
            GroupMemoryBarrierWithGroupSync();
        }
    }
    if (lane == 32)
    {
        RWByteAddressBuffer output = ResourceDescriptorHeap[0];
        output.Store4(0, status == 0 ? uint4(0, readback, accepted) : uint4(status,0,0,0));
    }
}
