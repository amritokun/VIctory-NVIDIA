//! Candidate transport for an already-proven, uniform guest wait site.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Tag {
    pc: u32,
    pred: u32,
    epoch: u32,
    phase: u32,
}

#[derive(Clone, Copy, Default)]
struct Packet {
    tag: Option<Tag>,
    complete: bool,
}

fn authorize(packets: [Packet; 2], want: Tag, visible: bool) -> Result<(), u32> {
    if packets.iter().any(|p| p.tag.is_none()) {
        return Err(1);
    }
    if packets.iter().any(|p| p.tag != Some(want)) {
        return Err(2);
    }
    if packets.iter().any(|p| !p.complete) {
        return Err(3);
    }
    if !visible {
        return Err(4);
    }
    Ok(())
}

pub(super) fn run(case: u32) -> [u32; 4] {
    let epochs = if matches!(case, 4 | 7 | 11) { 2 } else { 1 };
    let mut output = [0; 4];
    for epoch in 0..epochs {
        let mut lds = [0, 99];
        for phase in 0..2 {
            let want = Tag {
                pc: 0x2fc + 4 * phase,
                pred: 0x2f8 + 4 * phase,
                epoch,
                phase,
            };
            let mut packets = [Packet::default(); 2];
            let order = if case == 1 || case == 2 {
                [1, 0]
            } else {
                [0, 1]
            };
            for half in order {
                // EXEC-empty high half still publishes. Its DS effect is empty.
                if phase == 0 && half == 0 {
                    lds = [1, 99];
                }
                if phase == 1 && !(case == 6 && half == 1) {
                    lds[0] |= if half == 0 { 2 } else { 4 };
                    lds[1] = lds[1].min(if half == 0 { 40 } else { 12 });
                }
                let mut tag = want;
                if half == 1 && phase == 1 {
                    if case == 4 && epoch != 0 {
                        tag.epoch = epoch - 1;
                    }
                    if case == 5 {
                        tag.pred ^= 4;
                    }
                    if case == 12 {
                        tag.pc ^= 4;
                    }
                    if case == 13 {
                        tag.phase ^= 1;
                    }
                }
                if !(half == 1 && phase == 1 && case == 3) {
                    packets[half] = Packet {
                        tag: Some(tag),
                        complete: !(case == 10 && phase == 1 && half == 1),
                    };
                }
            }
            // Logical publication is independent from proof of memory visibility.
            if let Err(status) = authorize(packets, want, !(case == 14 && phase == 1)) {
                return [status, 0, 0, 0];
            }
        }
        output = [0, lds[0], lds[1], epoch + 1];
    }
    output
}

#[test]
fn adversarial_wait_protocol() {
    let want = Tag {
        pc: 7,
        pred: 5,
        epoch: 12,
        phase: 1,
    };
    let done = Packet {
        tag: Some(want),
        complete: true,
    };
    for half in 0..2 {
        let mut packets = [Packet::default(); 2];
        packets[half] = done;
        assert_eq!(authorize(packets, want, true), Err(1)); // delayed partner
        packets[1 - half] = done;
        assert_eq!(authorize(packets, want, false), Err(4)); // local completion without visibility proof
        assert_eq!(authorize(packets, want, true), Ok(()));
    }
    let expected = [
        [0, 7, 12, 1],
        [0, 7, 12, 1],
        [0, 7, 12, 1],
        [1, 0, 0, 0],
        [2, 0, 0, 0],
        [2, 0, 0, 0],
        [0, 3, 40, 1],
        [0, 7, 12, 2],
        [0, 7, 12, 1],
        [0, 7, 12, 1],
        [3, 0, 0, 0],
        [0, 7, 12, 2],
        [2, 0, 0, 0],
        [2, 0, 0, 0],
        [4, 0, 0, 0],
    ];
    for (case, expected) in expected.into_iter().enumerate() {
        assert_eq!(run(case as u32), expected, "case {case}");
    }
}

#[cfg(windows)]
#[test]
#[ignore = "requires DXC and a Wave32 GPU"]
fn wait_protocol_gpu_watchdog() {
    super::guarded_gpu_test(
        "wait_protocol.hlsl",
        "wave64_oracle::cfg_prototype::cfg_gpu_worker",
        &["-D", "WAIT_PROTOCOL=1"],
    );
}
