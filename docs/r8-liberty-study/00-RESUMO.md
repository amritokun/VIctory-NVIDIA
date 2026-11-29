# R8 · Specialized graphics architecture

The Android fork is the strongest reference for eliminating work in the graphics bridge. Its recorder pipeline is specialized for known GTA IV hooks and command state. VIctory already has overlapping list recording and ordered submission. The case for replacing that architecture is unsupported. The strongest adaptations fit inside existing stages and remove work before it reaches them.

1. **Build one ordered submission summary.** Reuse its binding, resource and dirty-range classifications across consumers. Keep ordering boundaries explicit.
2. **Cache prepared bindings across compatible draws.** Use descriptor content and lifetime generations, including the host heap epoch.
3. **Derive bounded constant footprints from DXIL lowering inputs.** Reduce eligible snapshots and refresh coverage while retaining a conservative full-range route.
4. **Transport deltas and reuse storage.** Compact dead state writes and recycle command/scratch storage where current counters prove churn.
5. **Specialize stable command runs.** Amortize invariant helper work across existing batches. Preserve draw boundaries and use actual merging only with a stronger proof.

No RTX 4070 gain has been measured for these proposals. The 30 FPS gap and unresolved GPU slow mode from the preceding audit still apply. Android's reported improvement combines multiple changes on a different CPU, GPU and workload, including quality controls elsewhere in its defaults.

## Revisions and licensing

| ID | Exact revision | License evidence |
| --- | --- | --- |
| Android | [bc5e88607636a96f7c4ab6244b6f96e215fc384d](https://github.com/niezov/LibertyRecompAndroid/tree/bc5e88607636a96f7c4ab6244b6f96e215fc384d) | Root COPYING, GPLv3 text |
| Desktop | [516c4b8f7dd890e0b0fc4f7aaec3c05d346ef2cf](https://github.com/OZORDI/LibertyRecomp/tree/516c4b8f7dd890e0b0fc4f7aaec3c05d346ef2cf) | Root COPYING, GPLv3 text |
| Mac | [38bb5ef47a7544fb490499b43e7d9cc0f0c79bb2](https://github.com/Awis13/liberty-pro-max/tree/38bb5ef47a7544fb490499b43e7d9cc0f0c79bb2) | Root LICENSE, GPLv3 text |
| Lifter | [94d677cb5347886ca95f2a0b63f505468d90b2ab](https://github.com/Awis13/x86recomp/tree/94d677cb5347886ca95f2a0b63f505468d90b2ab), branch liberty | Root LICENSE, MIT. Mac X86RECOMP pins this revision. |

The external checkouts are under the system temporary directory. This study describes mechanisms in original prose. Individual vendored components may carry separate notices. No external code or game data is included. VIctory branch docs/rtx4070-findings was at 6ce37af5d22b090f006e9b1a52ed343b9c6a5365. The twelve untracked study documents were used as local context. No baseline settings, caches, source, builds or runtime experiments were changed.

[Primary Android port notes](https://github.com/niezov/LibertyRecompAndroid/blob/bc5e88607636a96f7c4ab6244b6f96e215fc384d/docs/android/PORTING.md) · [RTX 4070 report](../findings-rtx4070.md) · [Previous audit](../research/rtx4070-30fps/00-RESUMO-EXECUTIVO.md) · [R8 proposals](08-PROPOSTAS-IMPLEMENTACAO.md)
