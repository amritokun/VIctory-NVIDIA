export interface MenuItemSpec {
  varName: string;
  label: string;
  values: Array<{ value: string; label: string }>;
  live: boolean;
  about: [string, string, string];
  category: 'upscaling' | 'display' | 'input' | 'rendering' | 'submission';
}

export const MENU_ITEMS: MenuItemSpec[] = [
  {
    varName: 'VICTORY_ADVISOR',
    label: 'WHAT LIMITS FPS (F2)',
    values: [
      { value: '0', label: 'OFF' },
      { value: '1', label: 'ON' },
    ],
    live: true,
    category: 'display',
    about: [
      'A LINE AT THE TOP SAYS WHAT HOLDS THE FRAME RATE BACK',
      '(THE CARD, THE CPU, SHADERS STILL BEING MADE) AND WHAT',
      'MAY HELP. F2 TURNS IT ON OR OFF WHILE YOU PLAY.',
    ],
  },
  {
    varName: 'VICTORY_MENU_DLSS',
    label: 'DLSS',
    values: [
      { value: 'quality', label: 'QUALITY' },
      { value: 'balanced', label: 'BALANCED' },
      { value: 'performance', label: 'PERFORMANCE' },
      { value: 'ultraperformance', label: 'ULTRA PERFORMANCE' },
      { value: 'dlaa', label: 'DLAA (NATIVE)' },
      { value: 'off', label: 'OFF' },
    ],
    live: false,
    category: 'upscaling',
    about: [
      'NVIDIA DLSS: THE GAME DRAWS A SMALLER PICTURE AND DLSS',
      'UPSCALES IT. QUALITY LOOKS BEST, PERFORMANCE IS FASTER.',
      'NEEDS AN RTX CARD. OFF: THE PICTURE AS THE GAME DRAWS IT.',
    ],
  },
  {
    varName: 'VICTORY_MENU_FRAMEGEN',
    label: 'FRAME GENERATION',
    values: [
      { value: '2', label: '2X' },
      { value: '0', label: 'OFF' },
      { value: '3', label: '3X' },
      { value: '4', label: '4X' },
      { value: '5', label: '5X' },
      { value: '6', label: '6X (MOST)' },
    ],
    live: false,
    category: 'upscaling',
    about: [
      'ADDS FRAMES MADE BETWEEN THE GAME FRAMES: SMOOTHER',
      'MOTION, A LITTLE MORE DELAY ON YOUR INPUT. 2X SHOWS TWICE',
      'THE FRAMES. 3X AND MORE NEED AN RTX 50 CARD (OR A MOD).',
    ],
  },
  {
    varName: 'VICTORY_MENU_FG_TYPE',
    label: 'FRAME GEN TYPE',
    values: [
      { value: 'auto', label: 'AUTO' },
      { value: 'dlss', label: 'DLSS' },
      { value: 'fsr', label: 'FSR 3 (OLDER CARDS)' },
      { value: 'fsr4', label: 'FSR 4 (EXPERIMENTAL)' },
    ],
    live: false,
    category: 'upscaling',
    about: [
      'WHICH FRAME GENERATION: DLSS ON RTX 40 AND LATER, OR',
      'AMD FSR 3 ON OLDER CARDS (2X ONLY). AUTO PICKS THE ONE',
      'YOUR CARD RUNS.',
    ],
  },
  {
    varName: 'VICTORY_MOVIE_GATE',
    label: 'FRAME GEN PAUSED IN MOVIES',
    values: [
      { value: '', label: 'OFF' },
      { value: '1', label: 'ON' },
    ],
    live: false,
    category: 'upscaling',
    about: [
      'ON: FRAME GENERATION PAUSES WHILE THE GAME PLAYS A MOVIE.',
      'IN THE WORLD THE GAME WORKS ON A MOVIE NEARLY EVERY FRAME,',
      'SO ON MAY LEAVE FRAME GENERATION OFF THE WHOLE TIME.',
    ],
  },
  {
    varName: 'VICTORY_MFG_UNLOCKER',
    label: 'MFG UNLOCKER (MOD, RTX 20/30)',
    values: [
      { value: '', label: 'OFF' },
      { value: '1', label: 'ON' },
    ],
    live: false,
    category: 'upscaling',
    about: [
      'A MOD, NOT OURS: DLSS FRAME GEN ON RTX 20 AND 30 CARDS.',
      'ON: DOWNLOADED FROM ITS GITHUB, RUN WITH DLSS FRAME GEN.',
      'NVIDIA DOES NOT SUPPORT IT. IF THE GAME FAILS, TURN IT OFF.',
    ],
  },
  {
    varName: 'VICTORY_FORCE_MFG_RTX40',
    label: 'FORCE 3X ON RTX 40 (MOD)',
    values: [
      { value: '', label: 'OFF' },
      { value: '1', label: 'ON' },
    ],
    live: false,
    category: 'upscaling',
    about: [
      'RTX 40: 3X DLSS FRAME GEN THROUGH MFG UNLOCKER (A MOD).',
      'NO FLIP METERING ON RTX 40: PACING IS LESS EVEN THAN 2X.',
      'IF THE CARD GIVES FEWER, 2X STAYS. APPLIES AT NEXT START.',
    ],
  },
  {
    varName: 'VICTORY_MENU_FPS',
    label: 'FRAME RATE CAP',
    values: [
      { value: '1000', label: 'NONE' },
      { value: '120', label: '120' },
      { value: '60', label: '60' },
      { value: '30', label: '30 (THE GAME)' },
    ],
    live: false,
    category: 'display',
    about: [
      'THE MOST FRAMES A SECOND SHOWN. 30 IS WHAT THE GAME RUNS',
      'AT ON THE CONSOLE. A CAP KEEPS FRAMES EVEN AND THE CARD',
      'COOLER. NONE: AS MANY AS THE PC MAKES.',
    ],
  },
  {
    varName: 'VICTORY_FPS_LINE',
    label: 'FPS AT THE TOP',
    values: [
      { value: '1', label: 'ON' },
      { value: '0', label: 'OFF' },
    ],
    live: true,
    category: 'display',
    about: [
      'THE LINE AT THE TOP OF THE SCREEN WITH THE FRAME RATE',
      'AND THE TIME EACH FRAME TAKES.',
      '',
    ],
  },
  {
    varName: 'VICTORY_PANEL',
    label: 'STATS PANEL (F3)',
    values: [
      { value: '1', label: 'ON' },
      { value: '0', label: 'OFF' },
    ],
    live: true,
    category: 'display',
    about: [
      'A PANEL OF NUMBERS: FRAME TIMES, CARD AND MEMORY USE,',
      'WHAT WAS SKIPPED OR IS WAITED FOR. F3 TURNS IT ON OR',
      'OFF WHILE YOU PLAY.',
    ],
  },
  {
    varName: 'VICTORY_FULLSCREEN',
    label: 'FULLSCREEN (NO BORDER)',
    values: [
      { value: '', label: 'OFF' },
      { value: '1', label: 'ON' },
    ],
    live: false,
    category: 'display',
    about: [
      'ON: THE GAME FILLS THE SCREEN IN A WINDOW WITH NO BORDER.',
      'OFF: A NORMAL WINDOW YOU CAN MOVE AND RESIZE.',
      '',
    ],
  },
  {
    varName: 'VICTORY_CONTROLS',
    label: 'CONTROLS',
    values: [
      { value: '', label: 'AUTO' },
      { value: 'keyboard', label: 'KEYBOARD' },
      { value: 'gamepad', label: 'GAMEPAD' },
      { value: 'dualsense', label: 'DUALSENSE (NATIVE)' },
    ],
    live: false,
    category: 'input',
    about: [
      'AUTO: CONTROLLER PROMPTS, KEYBOARD ONES WHEN MOUSE AND',
      'KEYBOARD IS ON. GAMEPAD, DUALSENSE: CONTROLLERS ONLY.',
      'KEYBOARD: THE GAME ALWAYS SEES THE KEYBOARD AND MOUSE.',
    ],
  },
  {
    varName: 'VICTORY_MOUSE_CAPTURE',
    label: 'MOUSE CAPTURE',
    values: [
      { value: '', label: 'OFF' },
      { value: '1', label: 'ON' },
    ],
    live: false,
    category: 'input',
    about: [
      'ON: THE MOUSE STAYS IN THE GAME WINDOW AND ITS POINTER',
      'IS HIDDEN WHILE YOU PLAY. OFF: THE POINTER STAYS FREE.',
      '',
    ],
  },
  {
    varName: 'VICTORY_MNK',
    label: 'MOUSE AND KEYBOARD',
    values: [
      { value: '', label: 'OFF' },
      { value: '1', label: 'ON' },
    ],
    live: false,
    category: 'input',
    about: [
      'ON: PLAY WITH A KEYBOARD AND MOUSE (THE KEYS ARE IN KEY',
      'BINDINGS), AND THE GAME SHOWS KEYBOARD PROMPTS.',
      'OFF: CONTROLLERS ONLY, WITH CONTROLLER PROMPTS.',
    ],
  },
  {
    varName: 'VICTORY_VEHICLE_AUTO_CENTER',
    label: 'VEHICLE AUTO-CENTER',
    values: [
      { value: '', label: 'OFF' },
      { value: '1', label: 'ON' },
    ],
    live: true,
    category: 'input',
    about: [
      'ON: THE GAME SWINGS THE CAMERA BACK BEHIND A VEHICLE',
      'YOU DRIVE. OFF: THE CAMERA STAYS WHERE YOU TURNED IT.',
      '',
    ],
  },
  {
    varName: 'VICTORY_ADAPTER',
    label: 'GPU',
    values: [
      { value: '', label: 'AUTO' },
      { value: 'RTX 5090', label: 'RTX 5090 32 GB' },
      { value: 'RTX 4070 SUPER', label: 'RTX 4070 SUPER 12 GB' },
      { value: 'RTX 3080 Ti', label: 'RTX 3080 TI 12 GB' },
      { value: 'RX 7900 XTX', label: 'RADEON RX 7900 XTX 24 GB' },
    ],
    live: false,
    category: 'display',
    about: [
      'WHICH GRAPHICS CARD RUNS THE GAME, ON A PC WITH MORE',
      'THAN ONE. AUTO LETS WINDOWS AND THE GAME PICK.',
      '',
    ],
  },
  {
    varName: 'VICTORY_MENU_CONSOLE',
    label: 'CONSOLE',
    values: [
      { value: 'series-x', label: 'SERIES X' },
      { value: 'series-s', label: 'SERIES S (FASTER)' },
    ],
    live: false,
    category: 'display',
    about: [
      'WHICH CONSOLE THE GAME RUNS AS. SERIES X: MORE DETAIL AT',
      'A BIGGER SIZE. SERIES S: LESS DETAIL, SMALLER, FASTER ON',
      'SMALLER CARDS.',
    ],
  },
  {
    varName: 'VICTORY_MENU_RES',
    label: 'SERIES X PICTURE',
    values: [
      { value: '1440', label: '2560X1440' },
      { value: '1080to1440', label: '1080P TO 1440P' },
      { value: '4k', label: '3840X2160' },
    ],
    live: false,
    category: 'display',
    about: [
      'THE SIZE THE GAME DRAWS AT AS A SERIES X. SMALLER IS',
      'FASTER. 1080P TO 1440P: DRAWN AT 1080P, SHOWN AT 1440P.',
      '',
    ],
  },
  {
    varName: 'VICTORY_MENU_S_RES',
    label: 'SERIES S PICTURE',
    values: [
      { value: '720', label: '1280X720 (THE GAME)' },
      { value: '626', label: '1113X626' },
      { value: '540', label: '960X540' },
      { value: '360', label: '640X360 (FASTEST)' },
    ],
    live: false,
    category: 'display',
    about: [
      'THE SIZE THE GAME RENDERS AT. THE PICTURE IS 1920X1080.',
      'OTHER THAN 720 NEEDS DLSS: 720 QUALITY, 626 BALANCED, 540',
      'PERFORMANCE, 360 ULTRA PERF. NO DLAA: IT STOPS THE GAME.',
    ],
  },
  {
    varName: 'VICTORY_DLSS_PRESET',
    label: 'DLSS MODEL',
    values: [
      { value: '', label: 'DEFAULT' },
      { value: 'auto', label: 'AUTO (BY MODE)' },
      { value: 'k', label: 'K (TRANSFORMER)' },
      { value: 'j', label: 'J (TRANSFORMER)' },
      { value: 'm', label: 'M' },
      { value: 'l', label: 'L' },
    ],
    live: false,
    category: 'upscaling',
    about: [
      'THE DLSS MODEL THAT UPSCALES. DEFAULT: THE ONE THE GAME',
      'SHIPS WITH. AUTO: WHAT NVIDIA ADVISES FOR THE DLSS MODE.',
      'OR PICK ONE YOURSELF.',
    ],
  },
  {
    varName: 'VICTORY_AMBIENT',
    label: 'LIGHT ESTIMATE',
    values: [
      { value: '0.8', label: '0.8' },
      { value: '1', label: '1' },
      { value: '0.5', label: '0.5' },
      { value: '', label: 'OFF' },
    ],
    live: false,
    category: 'rendering',
    about: [
      'LIGHT FOR PLACES THE GAME LIGHTS WITH ITS RAY TRACING,',
      'MADE WITHOUT IT. HIGHER IS BRIGHTER IN SHADE.',
      'OFF: NONE, SO ROOMS AND SHADOWS ARE DARKER.',
    ],
  },
  {
    varName: 'VICTORY_SHADOW_LIFT',
    label: 'GRAY SHADOW LIFT',
    values: [
      { value: '0', label: '0% (OFF)' },
      { value: '0.06', label: '20%' },
      { value: '0.12', label: '40%' },
      { value: '0.18', label: '60%' },
      { value: '0.24', label: '80%' },
      { value: '0.3', label: '100% (MAX)' },
    ],
    live: true,
    category: 'rendering',
    about: [
      'BRIGHTENS DARK SCENE PIXELS BEFORE THE INTERFACE.',
      '0% IS OFF, 100% IS THE MAXIMUM GRAY LIFT.',
      'APPLIES LIVE AND SAVES WITHOUT RESTARTING.',
    ],
  },
  {
    varName: 'VICTORY_PROBE_NEUTRAL',
    label: 'NEUTRAL PROBE LIGHT',
    values: [
      { value: '0.3', label: 'ON' },
      { value: '0', label: 'OFF' },
    ],
    live: false,
    category: 'rendering',
    about: [
      'ON: PLAIN GRAY LIGHT WHERE THE LIGHT ESTIMATE HAS NONE,',
      'IN PLACE OF A COLOURED CAST. NO EFFECT WITH RAY TRACING',
      'ON OR LIGHT ESTIMATE OFF.',
    ],
  },
  {
    varName: 'VICTORY_AMBIENT_SPECULAR',
    label: 'REFLECTION ESTIMATE',
    values: [
      { value: '1', label: 'ON' },
      { value: '', label: 'OFF' },
    ],
    live: false,
    category: 'rendering',
    about: [
      'ON: REFLECTIONS GET A STAND-IN FOR WHAT THEY WOULD SHOW,',
      'IN PLACE OF THE SKY. IT CAN TAKE ODD COLOURS: OFF IF',
      'REFLECTIONS LOOK WRONG.',
    ],
  },
  {
    varName: 'VICTORY_BVH_BUILDER',
    label: 'RAY TRACING',
    values: [
      { value: '', label: 'OFF' },
      { value: '1', label: 'ON' },
    ],
    live: false,
    category: 'rendering',
    about: [
      'THE RAY TRACING OF THE GAME: LIGHT, SHADOWS, REFLECTIONS.',
      'LOOKS BEST, BUT SLOWER, AND IT NEEDS MORE CARD MEMORY.',
      'OFF: LIGHT ESTIMATE STANDS IN.',
    ],
  },
  {
    varName: 'VICTORY_LEAVE_OUT',
    label: 'FACE RELOCATION AND HEAT HAZE',
    values: [
      { value: '02384a60fda6f2d0,731a39171b568298', label: 'LEFT OUT' },
      { value: '', label: 'RUN (SLOWER, SMEARS)' },
    ],
    live: false,
    category: 'rendering',
    about: [
      'LEFT OUT: TWO STEPS OF THE GAME ARE SKIPPED, THE FACE',
      'RELOCATION AND THE HEAT HAZE. FASTER, AND THEY BROKE THE',
      'PICTURE ON SOME CARDS. RUN: THE GAME DOES BOTH.',
    ],
  },
  {
    varName: 'VICTORY_EARLY_DEPTH',
    label: 'EARLY DEPTH TEST',
    values: [
      { value: '1', label: 'ON' },
      { value: '', label: 'OFF' },
    ],
    live: false,
    category: 'rendering',
    about: [
      'ON: PIXELS HIDDEN BEHIND OTHERS ARE DROPPED BEFORE THEY',
      'ARE COLOURED, AS ON THE CONSOLE. FASTER. OFF IS FOR',
      'TESTS.',
    ],
  },
  {
    varName: 'VICTORY_WC_NO_BACK',
    label: 'SKIP BIG COPY-BACKS',
    values: [
      { value: '1', label: 'ON' },
      { value: '', label: 'OFF' },
    ],
    live: false,
    category: 'submission',
    about: [
      'ON: WHAT SHADERS WRITE INTO BIG BUFFERS STAYS ON THE',
      'CARD, NOT COPIED BACK TO THE PC EACH FRAME. FASTER.',
      'OFF ONLY TO TEST A MISSING PART OF THE PICTURE.',
    ],
  },
  {
    varName: 'VICTORY_SOFT_VIEWS',
    label: 'SOFT VIEWS (NO CUT FREEZES)',
    values: [
      { value: 'copies', label: 'ON' },
      { value: '', label: 'OFF' },
    ],
    live: false,
    category: 'submission',
    about: [
      'ON: MEMORY THE GAME MAPS TWICE IS KEPT AS COPIES, NOT',
      'AS WINDOWS VIEWS, WHICH FROZE THE GAME AT CUTS.',
      '',
    ],
  },
  {
    varName: 'VICTORY_RELAY',
    label: 'RELAY (SPEED, TRIANGLES)',
    values: [
      { value: '2', label: '2' },
      { value: '1', label: '1' },
      { value: '0', label: '0 OFF' },
    ],
    live: false,
    category: 'submission',
    about: [
      'OFFLOADS COMMAND LIST RECORDING TO BACKGROUND WORKER',
      'THREADS (STAGE 2 BATCHES TRIANGLE AND INDIRECT PASSES).',
      '0 OFF RUNS SYNCHRONOUSLY ON THE TITLE THREAD.',
    ],
  },
  {
    varName: 'VICTORY_THIN',
    label: 'THIN LISTS',
    values: [
      { value: '1', label: 'ON' },
      { value: '', label: 'OFF' },
    ],
    live: false,
    category: 'submission',
    about: [
      'RECORDS TITLE COMMAND LIST CALLS INTO COMPACT THIN',
      'BUFFERS BEFORE REPLAYING ON HOST D3D12 WORKER THREADS.',
      'FASTER ON MULTI-CORE CPUS; REQUIRED FOR INLINE FG.',
    ],
  },
  {
    varName: 'VICTORY_JOIN_PARTS',
    label: 'JOIN PARTS',
    values: [
      { value: '8', label: '8' },
      { value: '', label: '1 (OFF)' },
    ],
    live: false,
    category: 'submission',
    about: [
      'MERGES UP TO 8 ADJACENT COMMAND LIST SUBMISSIONS INTO',
      'A SINGLE EXECUTE_COMMAND_LISTS CALL TO REDUCE WDDM',
      'KERNEL SUBMISSION OVERHEAD.',
    ],
  },
];

export interface ShaderSample {
  hash: string;
  name: string;
  stage: 'CS (cs_6_6)' | 'PS (ps_6_6)' | 'MS (ms_6_6)' | 'VS (vs_6_6)';
  waveSize: 32 | 64;
  groupSize: string;
  rootUserDataDwords: number;
  status: 'cached' | 'translated' | 'skipped (VICTORY_LEAVE_OUT)';
  gfx10Asm: string[];
  ssaIr: string[];
  structuredIr: string[];
  dxilBitcode: string[];
  notes: string;
}

export const SHADER_SAMPLES: ShaderSample[] = [
  {
    hash: '8e41c92a70f1b304',
    name: 'WaterTileAppend_CS (Waterfall Descriptor Loop)',
    stage: 'CS (cs_6_6)',
    waveSize: 32,
    groupSize: '[numthreads(64, 1, 1)]',
    rootUserDataDwords: 14,
    status: 'cached',
    notes: 'Structuriser removes EXEC mask; resource::track lifts v_readfirstlane_b32 waterfall loop to NonUniformResourceIndex on SM 6.6 ResourceDescriptorHeap.',
    gfx10Asm: [
      '// Container: XDAT/FSSM (zlib compressed, 4,128 bytes)',
      's_load_dwordx4 s[4:7], s[0:1], 0x20',
      'v_lshlrev_b32 v2, 5, v0',
      's_mov_b32 s8, exec_lo',
      'BB0_1: // waterfall descriptor loop',
      '  v_readfirstlane_b32 s10, v2',
      '  v_cmp_eq_u32 vcc_lo, s10, v2',
      '  s_and_saveexec_b32 s9, vcc_lo',
      '  buffer_load_format_xyzw v[4:7], v1, s[12:15], 0 idxen',
      '  s_xor_b32 exec_lo, exec_lo, s9',
      '  s_cbranch_execnz BB0_1',
      's_mov_b32 exec_lo, s8',
      'buffer_store_dwordx4 v[4:7], v0, s[4:7], 0 idxen',
      's_endpgm',
    ],
    ssaIr: [
      '%root_tbl = user_data.load dword 2..5',
      '%lane_idx = v_lshlrev_b32 5, %tid.x',
      'loop.header %bb1 (exec_saved = %s8):',
      '  %first_desc = v_readfirstlane_b32 %lane_idx',
      '  %match_mask = v_cmp_eq_u32 %first_desc, %lane_idx',
      '  %active = exec.intersect %match_mask',
      '  %texel = tbuffer_load_format_xyzw %v1, desc_heap[%first_desc], fmt=R16G16B16A16_FLOAT',
      '  exec.mask_out %active',
      '  branch_if_exec_nz %bb1',
      'store.raw_uav desc_heap[%root_tbl], %tid.x, %texel',
    ],
    structuredIr: [
      '// EXEC mask eliminated -> per-lane SSA predicates',
      '// Waterfall loop collapsed via resource::track non-uniform index analysis',
      '%root_uav_idx = shr_u32 (user_data[2]), 5',
      '%per_lane_srv_idx = shr_u32 (v_lshlrev_b32 5, %tid.x), 5',
      '%srv_handle = resource_heap.non_uniform_at(%per_lane_srv_idx)',
      '%texel = typed_load.f32x4 %srv_handle, index=%v1',
      '%uav_handle = resource_heap.uniform_at(%root_uav_idx)',
      'raw_store.b128 %uav_handle, offset=(%tid.x * 16), %texel',
    ],
    dxilBitcode: [
      'target datalayout = "e-m:e-p:32:32-i1:32-i8:32-i16:32-i32:32-i64:64-f16:32-f32:32-f64:64-n8:16:32:64"',
      'target triple = "dxil-ms-dx"',
      '',
      'define void @main() #0 {',
      'entry:',
      '  %tid = call i32 @dx.op.threadId.i32(i32 93, i32 0)',
      '  %cb0 = call %dx.types.Handle @dx.op.createHandleForLib(i32 160, %dx.types.ResourceProperties { i32 13, i32 14 })',
      '  %ud2 = call %dx.types.CBufRet.i32 @dx.op.cbufferLoadLegacy.i32(i32 59, %dx.types.Handle %cb0, i32 0)',
      '  %srv_h = call %dx.types.Handle @dx.op.createHandleFromHeap(i32 218, i32 %tid, i1 false, i1 true) ; NonUniformResourceIndex',
      '  %val = call %dx.types.ResRet.f32 @dx.op.bufferLoad.f32(i32 68, %dx.types.Handle %srv_h, i32 %tid, i32 undef)',
      '  %uav_idx = lshr i32 %ud2.0, 5',
      '  %uav_h = call %dx.types.Handle @dx.op.createHandleFromHeap(i32 218, i32 %uav_idx, i1 false, i1 false)',
      '  call void @dx.op.rawBufferStore.f32(i32 140, %dx.types.Handle %uav_h, i32 %tid, i32 0, float %val.0, float %val.1, float %val.2, float %val.3, i8 15, i32 4)',
      '  ret void',
      '}',
      '!dx.shaderModel = !{!0} ; !0 = !{!"cs", i32 6, i32 6}',
    ],
  },
  {
    hash: '4b99d01f33a8e120',
    name: 'WorldCluster_MS (RDNA2 NGG Mesh Shader)',
    stage: 'MS (ms_6_6)',
    waveSize: 32,
    groupSize: '[numthreads(128, 1, 1)]',
    rootUserDataDwords: 10,
    status: 'cached',
    notes: 'Console NGG mesh program lowered to SM 6.6 ms_6_6 pipeline-state stream; tbuffer_load_format_xyz vertex fetch decoded from root SRV ByteAddressBuffer.',
    gfx10Asm: [
      '// Container: XBCH (NGG Mesh Stage, max_verts=64, max_prims=126)',
      's_load_dwordx2 s[2:3], s[0:1], 0x10',
      'tbuffer_load_format_xyz v[4:6], v0, s[4:7], 0 format:[BUF_FMT_10_10_10_2_SNORM] idxen',
      'v_mul_f32 v4, v4, s2',
      'ds_write_b128 v8, v[4:7] offset:0',
      's_barrier',
      'exp pos0, v4, v5, v6, v7 done',
      'exp prim, v10, off, off, off',
      's_endpgm',
    ],
    ssaIr: [
      '%vtx_raw = root_srv.load_u32 slot=1, byte_offset=(%tid.x * 4)',
      '%norm_xyz = unpack_snorm_10_10_10_2 %vtx_raw',
      '%pos = fmul %norm_xyz, %scale',
      'mesh.set_counts verts=64, prims=126',
      'mesh.export_pos %tid.x, %pos',
      'mesh.export_prim %tid.x, %packed_indices',
    ],
    structuredIr: [
      '// Lowered typed vertex fetch -> ByteAddressBuffer load + bitfield sign-extend',
      '%raw_word = root_srv[t1].Load(%tid.x << 2)',
      '%x = f32(sext_10(%raw_word & 0x3ff)) / 511.0',
      '%y = f32(sext_10((%raw_word >> 10) & 0x3ff)) / 511.0',
      '%z = f32(sext_10((%raw_word >> 20) & 0x3ff)) / 511.0',
      'SetMeshOutputCounts(64, 126)',
      'storeOutput(SV_Position, %tid.x, float4(%x, %y, %z, 1.0))',
    ],
    dxilBitcode: [
      'target triple = "dxil-ms-dx"',
      '',
      'define void @main() #0 {',
      '  call void @dx.op.setMeshOutputCounts(i32 168, i32 64, i32 126)',
      '  %srv1 = call %dx.types.Handle @dx.op.createHandle(i32 57, i8 0, i32 1, i32 1, i1 false)',
      '  %raw = call %dx.types.ResRet.i32 @dx.op.rawBufferLoad.i32(i32 139, %dx.types.Handle %srv1, i32 %byte_off, i32 undef, i8 1, i32 4)',
      '  call void @dx.op.storeVertexOutput.f32(i32 171, i32 0, i32 0, i8 0, float %px, i32 %vid)',
      '  call void @dx.op.emitIndices(i32 169, i32 %pid, i32 %i0, i32 %i1, i32 %i2)',
      '  ret void',
      '}',
      '!dx.shaderModel = !{!0} ; !0 = !{!"ms", i32 6, i32 6}',
    ],
  },
  {
    hash: 'c109e84b2290fa11',
    name: 'DeferredLighting_PS (Ambient GI & Specular Fallback)',
    stage: 'PS (ps_6_6)',
    waveSize: 32,
    groupSize: '[earlydepthstencil]',
    rootUserDataDwords: 22,
    status: 'translated',
    notes: 'DB_SHADER_CONTROL.DEPTH_BEFORE_SHADER mapped to [earlydepthstencil]; injects VICTORY_AMBIENT=0.8 & VICTORY_SHADOW_LIFT probe lighting when ray tracing is off.',
    gfx10Asm: [
      '// Container: XDAT (Pixel Stage, DB_SHADER_CONTROL = 0x1000)',
      's_load_dwordx8 s[8:15], s[0:1], 0x40',
      'image_sample_lz v[0:3], v[8:9], s[8:15], s[16:19] dmask:0xf',
      'v_max_f32 v0, v0, s4 ; ambient floor',
      'v_cvt_pkrtz_f16_f32 v0, v0, v1',
      'v_cvt_pkrtz_f16_f32 v1, v2, v3',
      'exp mrt0, v0, v0, v1, v1 done compr vm',
      's_endpgm',
    ],
    ssaIr: [
      '%gbuf_albedo = image_sample_lz %uv, desc_heap[%s8], static_sampler[s0]',
      '%gi_probe = ambient.estimate(%world_normal, %sky_vis, factor=0.8)',
      '%lit = fmad %gbuf_albedo, %gi_probe, %direct_sun',
      '%lifted = shadow_lift.apply(%lit, lift=VICTORY_SHADOW_LIFT)',
      'export.mrt0 %lifted',
    ],
    structuredIr: [
      '// Early depth-stencil attribute attached from DB_SHADER_CONTROL bit 12',
      '%tex_h = ResourceDescriptorHeap[user_data[4] >> 5]',
      '%samp_h = StaticSampler[s0]',
      '%sample = %tex_h.SampleLevel(%samp_h, %uv, 0.0)',
      '%out_rgba = max(%sample.rgb * 0.8 + %shadow_lift, 0.0)',
      'SV_Target0 = float4(%out_rgba, %sample.a)',
    ],
    dxilBitcode: [
      'target triple = "dxil-ms-dx"',
      '',
      'define void @main() #0 {',
      '  %tex = call %dx.types.Handle @dx.op.createHandleFromHeap(i32 218, i32 %heap_idx, i1 false, i1 false)',
      '  %smp = call %dx.types.Handle @dx.op.createHandle(i32 57, i8 3, i32 0, i32 0, i1 false)',
      '  %res = call %dx.types.ResRet.f32 @dx.op.sampleLevel.f32(i32 62, %dx.types.Handle %tex, %dx.types.Handle %smp, float %u, float %v, float undef, float undef, i32 0, i32 0, i32 undef, float 0.0)',
      '  call void @dx.op.storeOutput.f32(i32 5, i32 0, i32 0, i8 0, float %r_lifted)',
      '  ret void',
      '}',
      '!dx.shaderModel = !{!0} ; !0 = !{!"ps", i32 6, i32 6}',
    ],
  },
  {
    hash: '02384a60fda6f2d0',
    name: 'DecalHeapDefrag_CS (Face Relocation Pass)',
    stage: 'CS (cs_6_6)',
    waveSize: 64,
    groupSize: '[numthreads(64, 1, 1)]',
    rootUserDataDwords: 8,
    status: 'skipped (VICTORY_LEAVE_OUT)',
    notes: 'Listed in default VICTORY_LEAVE_OUT=02384a60fda6f2d0,731a39171b568298. Elided at dispatch time to save 5.6 ms/frame of GPU copy-back traffic and avoid face vertex corruption.',
    gfx10Asm: [
      '// Container: XDAT (Wave64 Compute, 5.6 ms/frame on Xbox Series X)',
      's_bfe_u64 s[4:5], exec, 0x400000',
      'v_mbcnt_lo_u32_b32 v2, s4, 0',
      'v_mbcnt_hi_u32_b32 v2, s5, v2',
      'buffer_atomic_add v3, v0, s[8:11], 0 idxen glc',
      's_endpgm',
    ],
    ssaIr: [
      '%lane_prefix = wave64.mbcnt(%exec_lo, %exec_hi)',
      '%dst_slot = buffer_atomic_add desc_heap[%s8], %v0, 1',
    ],
    structuredIr: [
      '// Folded wave64 -> wave32 two-pass emulation (docs/wave64-folded.md)',
      '// Dispatch elided when hash matches VICTORY_LEAVE_OUT',
      '%prefix = WavePrefixCountBits(true)',
      'if (VICTORY_LEAVE_OUT.contains(0x02384a60fda6f2d0)) return;',
    ],
    dxilBitcode: [
      '; Elided at command-list dispatch by VICTORY_LEAVE_OUT filter',
      '; Hash: 02384a60fda6f2d0 (Face Relocation / Decal Heap Defragmentation)',
    ],
  },
];

export interface HleModuleSummary {
  dllPattern: string;
  crateModule: string;
  resolution: 'victory-hle' | 'HostPolicy (Win32)' | 'Title DLL' | 'Stub';
  implementedCount: number;
  totalImports: number;
  keyExports: string[];
  description: string;
}

export const HLE_MODULES: HleModuleSummary[] = [
  {
    dllPattern: 'd3d12_x.dll / d3d12.dll',
    crateModule: 'victory_hle::modules::d3d12x',
    resolution: 'victory-hle',
    implementedCount: 48,
    totalImports: 48,
    keyExports: [
      'D3D12CreateDevice',
      'D3D12XCreateDevice',
      'D3D12GetDebugInterface',
      'D3D12SerializeVersionedRootSignature',
    ],
    description: 'Binds console D3D12.X repr(C) function pointer tables directly to victory-gpu object model and host D3D12 agility runtime.',
  },
  {
    dllPattern: 'xgameruntime.dll',
    crateModule: 'victory_hle::modules::xgameruntime',
    resolution: 'victory-hle',
    implementedCount: 112,
    totalImports: 112,
    keyExports: [
      'QueryApiImpl',
      'XGameRuntimeInitialize',
      'XTaskQueueCreate',
      'XTaskQueueDispatch',
      'XUserAddAsync',
      'XGameSaveInitializeProvider',
    ],
    description: 'Dispatches provider GUIDs via QueryApiImpl to xasync, xuser, xgamesave (under VICTORY_DATA_DIR), xstore, and xpackage.',
  },
  {
    dllPattern: 'GameInput.dll',
    crateModule: 'victory_hle::modules::gameinput',
    resolution: 'victory-hle',
    implementedCount: 19,
    totalImports: 19,
    keyExports: [
      'GameInputCreate',
      'IGameInput::GetCurrentReading',
      'IGameInputReading::GetGamepadState',
      'IGameInputReading::GetMouseState',
    ],
    description: 'Polls XInput, generic HID gamepads, DualSense, Stadia, and injects 1:1 mousehook camera delta + bindings.ini M&K mapping.',
  },
  {
    dllPattern: 'dstorage_x.dll',
    crateModule: 'victory_hle::modules::dstorage',
    resolution: 'victory-hle',
    implementedCount: 14,
    totalImports: 14,
    keyExports: [
      'DStorageGetFactory',
      'IDStorageQueueX::EnqueueRequest',
      'IDStorageQueueX::Submit',
      'BCPackDecompress',
    ],
    description: 'Streams compressed title chunks from host NVMe SSD, running BCPack texture and zlib decompression on background worker threads.',
  },
  {
    dllPattern: 'xmem.dll / api-ms-win-core-memory-l1-*',
    crateModule: 'victory_hle::modules::xmem',
    resolution: 'victory-hle',
    implementedCount: 27,
    totalImports: 27,
    keyExports: [
      'XMemVirtualAlloc',
      'XMemAlloc',
      'VirtualAlloc2',
      'MapViewOfFile3',
    ],
    description: 'Unified 16 GB / 10 GB console physical/virtual address space emulation, write-watch tracking, and VICTORY_SOFT_VIEWS alias copies.',
  },
  {
    dllPattern: 'acp_hal.dll / xaudio2_9.dll',
    crateModule: 'victory_hle::modules::apu + xaudio2',
    resolution: 'victory-hle',
    implementedCount: 31,
    totalImports: 31,
    keyExports: [
      'ApuCreateHeap',
      'ApuAlloc',
      'XAudio2Create',
      'XmaDecodeFrame',
    ],
    description: 'Decodes Xbox XMA2 hardware audio streams in software (victory-formats::xma) and outputs multi-channel PCM via host XAudio2.',
  },
  {
    dllPattern: 'kernel32.dll / api-ms-win-core-file-*',
    crateModule: 'victory_hle::modules::files + kernel',
    resolution: 'victory-hle',
    implementedCount: 94,
    totalImports: 94,
    keyExports: [
      'CreateFile2',
      'CreateFileW',
      'GetVolumePathNameW',
      'SetThreadAffinityMask',
      'TlsGetValue',
    ],
    description: 'Redirects console virtual drives (T:\\, G:\\, D:\\) to game_dir and VICTORY_DATA_DIR, and patches static TLS slot 0 loads.',
  },
  {
    dllPattern: 'ntdll.dll / ucrtbase.dll / ws2_32.dll',
    crateModule: 'victory_hle::host::HostPolicy',
    resolution: 'HostPolicy (Win32)',
    implementedCount: 318,
    totalImports: 318,
    keyExports: [
      'RtlInitializeCriticalSection',
      'RtlCaptureStackBackTrace',
      'malloc / free / memcpy',
      'WaitOnAddress',
    ],
    description: 'Safe user-mode Windows APIs passed straight through to host Windows 10/11 system DLLs under HostPolicy allowlist.',
  },
  {
    dllPattern: 'bink2x64.dll / amd_fidelityfx_*.dll',
    crateModule: 'victory_hle::modules::bink + fidelityfx',
    resolution: 'Title DLL',
    implementedCount: 42,
    totalImports: 42,
    keyExports: [
      'BinkDoFrameAsyncMulti',
      'BinkSetSoundSystem2',
      'ffxFsr2ContextDispatch',
    ],
    description: 'PE images shipped beside game_scarlett_master.exe; mapped by victory-loader with movie-gate & DLSS/Streamline upscale hooks.',
  },
];
