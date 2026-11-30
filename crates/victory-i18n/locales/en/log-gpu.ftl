log-gpu-ahead-lowspec-ahead-pool-pressure-bytes = lowspec ahead pool pressure (bytes)
log-gpu-ahead-no-thread-for-the-buffers-made-ahead = no thread for the buffers made ahead: each is made when it is asked for
log-gpu-ahead-textures-uploaded-ahead-of-the-lists-victory = textures uploaded ahead of the lists (VICTORY_UPLOAD_AHEAD=1), since the start: { $n }, { $value1 } MB, { $value2 } ms from the asking until they were there, the longest { $value3 }; { $value4 } turned down, { $value5 } waited for by lists
log-gpu-ahead-uploads-ahead-did-not-run = uploads ahead did not run
log-gpu-alias-rt-alias-rt-failed-to-create-tier-2 = alias_rt: failed to create Tier-2 heap chunk
log-gpu-alias-rt-alias-rt-heap-chunk-failed-residency = alias_rt: heap chunk failed residency
log-gpu-alias-rt-alias-rt-tile-count-exceeds-xbox-pages = alias_rt: tile count exceeds xbox pages by >32, falling back to committed
log-gpu-alias-rt-alias-rt-updatetilemappings-failed-falling-back-to = alias_rt: UpdateTileMappings failed, falling back to committed
log-gpu-alias-rt-physical-page-transient-rt-aliasing-active = physical-page transient RT aliasing active
log-gpu-alias-rt-physical-page-transient-rt-aliasing-victory-alias = physical-page transient RT aliasing (VICTORY_ALIAS_TARGETS=0: off)
log-gpu-ambient-a-stand-in-for-reflections-without-the = a stand-in for reflections without the scene's depth (VICTORY_AMBIENT_SPECULAR_BOUND=1)
log-gpu-ambient-a-stand-in-for-the-indirect-light = a stand-in for the indirect light
log-gpu-ambient-neutral-probe-replacement-recorded-victory-probe-neutral = neutral probe replacement recorded (VICTORY_PROBE_NEUTRAL)
log-gpu-ambient-neutral-probe-replacement-unavailable = neutral probe replacement unavailable
log-gpu-ambient-no-stand-in-for-reflections-without-the = no stand-in for reflections without the scene's depth
log-gpu-ambient-no-stand-in-for-the-indirect-light = no stand-in for the indirect light
log-gpu-ambient-no-thread-to-make-the-stand-in = no thread to make the stand-in for the indirect light
log-gpu-ambient-the-passes-of-the-stand-in-for = the passes of the stand-in for the indirect light are made
log-gpu-ambient-the-stand-in-keeps-the-traced-indirect = the stand-in keeps the traced indirect light in a band (VICTORY_AMBIENT_RT)
log-gpu-ambient-victory-ambient-rt-is-not-least-most = VICTORY_AMBIENT_RT is not <least>,<most>: no band
log-gpu-ambient-victory-ambient-rt-needs-victory-ambient-share = VICTORY_AMBIENT_RT needs VICTORY_AMBIENT=<share> (the estimate): no band
log-gpu-ambient-victory-ambient-rt-only-least-most-are = VICTORY_AMBIENT_RT: only <least>,<most> are taken
log-gpu-awake-the-card-is-kept-awake-by-turns = the card is kept awake, by turns
log-gpu-awake-the-card-is-not-kept-awake = the card is not kept awake
log-gpu-behind-a-present-went-past-work-whose-parts = a present went past work whose parts are not known yet: the frame is shown without its draws
log-gpu-behind-a-queue-still-stood-at-a-wait = a queue still stood at a wait at a present: it was not met
log-gpu-behind-no-thread-to-prepare-submissions-the-threads = no thread to prepare submissions: the threads that make them do
log-gpu-behind-slow-submission-worker-job = slow submission worker job
log-gpu-behind-submissions-are-prepared-and-sent-by-a = submissions are prepared and sent by a thread of ours, not by the thread that submits (VICTORY_ASYNC_SUBMIT=1)
log-gpu-behind-submissions-prepared-by-a-thread-of-ours = submissions prepared by a thread of ours, per frame (VICTORY_ASYNC_SUBMIT): { $value1 } in { $value2 } presents, { $value3 } in the line when one was added (at most { $value4 }); that thread worked { $value5 } ms, and { $value6 } ms more taking translated lists out of the line (under its lock); threads of the title waited { $value7 } ms for room in the line, { $value8 } ms at presents, { $value9 } ms in { $value10 } drains; waits not met at a present { $value11 }; { $value12 } of the submissions were prepared together with the one before them (VICTORY_JOIN_PARTS)
log-gpu-behind-victory-async-submit-1-needs-the-relay = VICTORY_ASYNC_SUBMIT=1 needs the relay and lists cut at their waits: submissions are prepared by the thread that makes them
log-gpu-book-slot-check-a-round-of-the-view = slot check: a round of the view heap in { $value1 } s: { $value2 } slots, { $value3 } null, { $value4 } textures, { $value5 } buffers; { $value6 } name what is gone, { $value7 } what the book never had; the book has { $live } things alive and { $gone } gone; textures without an address { $unknown }
log-gpu-book-slot-check-view-slot-slot-names-part = slot check: view slot { $slot } names { $part } { $base } ({ $value1 }), { $text }; seen since { $value2 } s; { $value3 }
log-gpu-camera-fsr-4-decoded-first-velocity-pass-camera = FSR 4: decoded first velocity-pass camera
log-gpu-capture-24-bit-depth-plane-values-value-texels = 24-bit depth plane values (value, texels)
log-gpu-capture-capture-request-could-not-be-consumed = capture request could not be consumed
log-gpu-capture-capturing-the-requested-frame = capturing the requested frame
log-gpu-capture-f9-this-frame-and-its-targets-are = F9: this frame and its targets are captured
log-gpu-capture-frame-not-saved = frame not saved
log-gpu-capture-frame-not-saved-not-8-bit-color = frame not saved: not 8-bit color
log-gpu-capture-frame-saved = frame saved
log-gpu-capture-stencil-plane-values-value-texels = stencil plane values (value, texels)
log-gpu-capture-target-not-dumped-format = target not dumped: format
log-gpu-capture-target-texel = target texel
log-gpu-capture-target-values = target values
log-gpu-capture-target-values-as-packed-light = target values as packed light
log-gpu-capture-target-values-as-words = target values as words
log-gpu-capture-the-first-frame-of-500-draws-or = the first frame of 500 draws or more: frames { $value1 } and { $value2 } are captured
log-gpu-card-steps-a-fill-put-off-to-the-card = a fill put off to the card's turn failed: the card runs its submission anyway
log-gpu-card-steps-card-steps-copies-done-on-the-card = card steps, copies done on the card read before they landed, per frame (VICTORY_CARD_FORWARD={ $value1 }): { $value2 }              submissions refused for a refresh of another host copy, { $value3 } for a read on the CPU; { $value4 } brought into the              other host copy on the card, { $value5 } KB
log-gpu-card-steps-card-steps-the-title-wrote-a-constant = card steps: the title wrote a constant buffer after the submission that reads it was sent; fills there wait from now on
log-gpu-card-steps-done-on-the-card-per-frame-n = done on the card, per frame: { $n } fills of { $len } bytes from the host copy of { $value1 }+{ $value2 } (last { $src })
log-gpu-card-steps-done-on-the-card-per-frame-n-2 = done on the card, per frame: { $n } copies of { $len } bytes from the host copy of { $value1 }+{ $value2 } (last { $src }) to that of { $value3 }+{ $value4 } (last { $dst })
log-gpu-card-steps-fills-behind-a-copy-at-its-place = fills behind a copy at its place shown that copy's bytes on the card, per frame (VICTORY_PLACED_FILLS=1): { $served }
log-gpu-card-steps-fills-on-learned-pages-are-done-when = fills on learned pages are done when the card gets to their submission (VICTORY_LATE_FILLS=1)
log-gpu-card-steps-no-thread-for-fills-put-off-to = no thread for fills put off to the card's turn: they are done when prepared
log-gpu-card-steps-steps-done-on-the-card-instead-of = steps done on the card instead of waiting for flights, per frame (VICTORY_CARD_STEPS={ $value1 }): { $value2 } fills, { $value3 } buffer copies, { $value4 } KB in { $value5 } copies into the buffer between (VICTORY_CARD_STEPS_JOIN={ $value6 }); { $value7 } submissions refused and waited; { $value8 } fills read where a copy at its place takes its bytes from (VICTORY_PLACED_READS)
log-gpu-card-steps-submissions-refused-for-the-card-s-steps = submissions refused for the card's steps, per frame: { $value1 }
log-gpu-cardmeter-card-6-2-ms-a-frame-in = { "\u0020\u0020" }card { $value1 } ms a frame in { $value2 } lists: { $name }
log-gpu-cardmeter-card-time-by-pipeline-from-where-it = card time by pipeline (from where it is bound to where the next is), per frame over { $value1 } frames: { $value2 } ms in { $value3 } bindings of { $value4 } pipelines; the largest follow
log-gpu-cardmeter-card-time-of-the-title-s-lists = card time of the title's lists by what they bind, per frame over { $value1 } frames: { $value2 } ms in { $value3 } lists of { $value4 } kinds; the largest follow
log-gpu-cardmeter-pipeline-6-2-ms-a-frame-in = { "\u0020\u0020" }pipeline { $value1 } ms a frame in { $value2 } bindings ({ $value3 } us each): { $name }
log-gpu-cardmeter-the-card-s-time-is-measured-by = the card's time is measured by kind of list, a timestamp where each list begins and ends (VICTORY_CARD_METER=0: not)
log-gpu-cardmeter-the-card-s-time-per-frame-by = the card's time per frame by kind of list (card meter, read a second after the frames): { $value1 } ms in the title's { $value2 } lists and our present copies, { $value3 } ms in { $value4 } of our lists that bring the card's copies up to date, { $value5 } ms in { $value6 } of our compare lists
log-gpu-combined-combined-sr-readback-beginning-outside-measured-presents = combined SR readback beginning (outside measured presents)
log-gpu-combined-combined-sr-readback-complete-including-cpu-reference = combined SR readback complete (including CPU reference inspection)
log-gpu-compilemem-compile-memory-a-driver-compile-starts-only = compile memory: a driver compile starts only while the PC's commit, less what the compiles running are expected to take (first guess { $value1 } MB each, then learned), stays over the commit floor; under the soft floor of free memory they go one at a time (VICTORY_COMPILE_MEMORY=0 turns it off)
log-gpu-compilemem-compile-memory-process-mb-private-mb-in = compile memory: process { $value1 } MB private, { $value2 } MB in memory; the PC has { $value3 } MB free and { $value4 } MB left to commit; buffer mirror span { $value5 } MB, texture staging { $value6 } MB; compiles: { $running } running (most at once { $concurrent }), { $started } started, { $finished } finished, { $waiting } waited to start ({ $waitMs } ms in all), { $deferred } put off after waiting; one is expected to take { $estimate } MB (first guess { $initial } MB; learned from { $samples }: the mean { $average } MB, the biggest lately { $peak } MB); biggest measured: { $measured ->
        [none] none yet
       *[present] { $largest }
    }
log-gpu-compilemem-no-compile-memory-sampler = no compile memory sampler
log-gpu-copystat-barriers-in-groups-1-a-frame-of = { "\u0020\u0020" }barriers in groups: { $value1 } a frame of kind { $kind } (0 global, 1 texture, 2 buffer), sync { $sync_before } -> { $sync_after }, access { $before } -> { $after }
log-gpu-copystat-copied-from-src-x-len-x-memory = { "\u0020\u0020" }copied from { $src }+{ $len } (memory { $kind }): { $value1 }x/frame, { $value2 } MB/frame, { $value3 } ms/frame
log-gpu-copystat-copied-whole-from-src-x-len-x = { "\u0020\u0020" }copied whole from { $src }+{ $len }: { $value1 }x/frame, { $value2 } MB/frame, { $value3 } ms/frame
log-gpu-copystat-copied-whole-memory-not-watched-1-ms = { "\u0020\u0020" }copied whole (memory not watched): { $value1 } ms per frame in { $value2 } ranges; the largest follow
log-gpu-copystat-guards-over-several-views-of-a-page = guards over several views of a page, since the start: { $together } blocks guarded with their other views, { $written } views opened by a write through another, { $mapped } ranges opened because a view of them was mapped
log-gpu-copystat-host-memory-reclamation-since-the-start-copies = host memory reclamation since the start: { $copies } unmapped texture copies let go under host pressure ({ $value1 } MB); { $blocks } empty pool blocks let go to Windows ({ $value2 } MB)
log-gpu-copystat-list-calls-by-method-all-threads-victory = { "\u0020\u0020" }list calls by method, all threads (VICTORY_CALL_STATS=1): { $value1 }
log-gpu-copystat-list-calls-by-thread-threads = { "\u0020\u0020" }list calls by thread: { $value1 } threads; { $value2 }
log-gpu-copystat-memory-in-blocks-victory-texture-pool-0 = memory in blocks (VICTORY_TEXTURE_POOL=0 turns them off): { $textures } MB of textures, { $staging } MB of their staging buffers
log-gpu-copystat-memory-kept-beside-the-lines-below-shader = memory kept beside the lines below: { $value1 } shader containers { $value2 } MB, { $value3 } translations { $value4 } MB; the pipeline library's file { $value5 } MB (its last save wrote { $value6 } MB)
log-gpu-copystat-memory-let-go-since-the-start-windows = memory let go since the start: { $value1 } windows outside buffers { $value2 } MB, { $value3 } staging buffers { $value4 } MB; of the windows alive, { $value5 } MB lie between the lowest and highest address asked for in each
log-gpu-copystat-memory-map-other-private-allocations-by-size = memory map, other private allocations by size, the { $value1 } biggest groups of { $total } (committed, in memory): { $value2 }
log-gpu-copystat-memory-map-regions-ms = memory map ({ $value1 } regions, { $value2 } ms): { $value3 }
log-gpu-copystat-memory-map-the-title-s-heaps-by = memory map, the title's heaps by maker: write-watched (the title's allocations, our arenas) { $ours } allocations, { $value1 } MB; others { $value2 } allocations, { $value3 } MB, by size and protection, the { $shown } biggest groups of { $kinds }: { $by_size }; the biggest: { $value4 }
log-gpu-copystat-memory-map-the-title-s-heaps-not = memory map, the title's heaps not write-watched since the last map: { $value1 } allocations came, { $value2 } MB ({ $came_by_size }); { $grew } grew by { $value3 } MB; { $went } went, { $value4 } MB
log-gpu-copystat-memory-of-streamed-out-textures-host-copies = memory of streamed-out textures: host copies of placed textures the title fills whose memory is not mapped now { $value1 } MB, of them { $value2 } MB still shown by a slot (estimates from every 16th); since the start the sweep let go { $value3 } such copies first ({ $value4 } MB; VICTORY_SWEEP_UNMAPPED=0: not); slots given up as streamed out { $value5 } shown the neutral texture, { $value6 } of them put first in the queue when their memory came back (VICTORY_GONE_NEUTRAL=0: null, as before)
log-gpu-copystat-memory-of-textures-title-textures-have-no = memory of textures: { $value1 } title textures have no host copy yet ({ $value2 } MB of title memory); host copies the host renders to or writes: { $value3 } alive { $value4 } MB; host copies the title fills: { $value5 } alive { $value6 } MB ({ $value7 } of them placed), { $value8 } let go { $value9 } MB and { $value10 } made again { $value11 } MB since the start; { $value12 } host copies made in all; passes that made none for lack of room: { $value13 }; the card: { $value14 } MB in use of a budget of { $value15 } MB, { $value16 } MB of the PC's memory shared with it in use
log-gpu-copystat-memory-placed-textures-of-them-were-asked = memory, placed textures: { $value1 } of them were asked for again with other filler words in their description          (one resource and host copy each since the filler left the key; VICTORY_PLACED_FILLER=1 keeps it)
log-gpu-copystat-root-srv-tables-per-frame-0-bytes = { "\u0020\u0020" }root SRV tables, per frame: { $value1 } bytes of host copy asked, { $value2 } of them left out as an earlier tail covered them (VICTORY_ROOT_TAILS)
log-gpu-copystat-sweeps-with-a-limit-since-the-start = sweeps with a limit since the start (card over its line): { $value1 }, asked to let go { $value2 } MB, let go { $value3 } MB, { $value4 } old enough copies looked at
log-gpu-copystat-table-entries-not-made-afresh-per-frame = { "\u0020\u0020" }table entries not made afresh, per frame: { $value1 }, { $value2 } of them left as they were (VICTORY_TABLE_SAME)
log-gpu-copystat-tables-with-no-room-that-read-the = { "\u0020\u0020" }tables with no room that read the same records' run of another table, per frame: { $value1 }, { $value2 } slots
log-gpu-copystat-texture-blocks-by-how-full-they-are = texture blocks by how full they are (VICTORY_POOL_FULLEST=0: pieces from the first block with room): under 25 % { $q0 }, 25-50 % { $q1 }, 50-75 % { $q2 }, 75 % and more { $q3 }
log-gpu-copystat-texture-memory-kept-soft-budget-victory-texture = texture memory kept: soft budget { $value1 } (VICTORY_TEXTURE_SOFT_MB), sweeps past it { $value2 }; empty texture blocks kept now at most { $value3 } (VICTORY_SPARE_BLOCKS)
log-gpu-copystat-the-card-s-time-by-command-timing = { "\u0020\u0020" }the card's time by command (timing run), all { $value1 } kinds together: { $value2 } ms a frame; by first word: { $value3 }
log-gpu-copystat-the-card-s-time-by-command-timing-2 = { "\u0020\u0020" }the card's time by command (timing run): { $value1 } ms a frame in { $value2 } commands a frame, the longest { $value3 } ms: { $what }
log-gpu-copystat-the-card-s-time-by-what-ran = { "\u0020\u0020" }the card's time by what ran: { $value1 } ms a frame in { $value2 } submissions a frame: { $value3 }
log-gpu-copystat-the-title-s-barrier-group-calls-per = { "\u0020\u0020" }the title's barrier group calls, per frame: { $value1 } end an unordered access, { $value2 } only begin one, { $value3 } name none
log-gpu-copystat-the-title-s-writes-beside-the-guards = the title's writes beside the guards, since the start: { $copies } copies (VICTORY_COPY_BESIDE=1), { $blocks } blocks, { $opened } opened; { $stores } stores (VICTORY_STORE_BESIDE=1), { $unknown } not understood, { $full } blocks opened for too many; left out for changing nothing: { $stayed } stores, { $copied_same } parts of copies, { $records } copies of descriptors; the busiest stores (left out/changed): { $value1 }
log-gpu-copystat-thread-id-submitted-1-x-frame-between = { "\u0020\u0020" }thread { $id } submitted { $value1 }x/frame: between its submissions { $value2 } ms (running { $value3 } ms user + { $value4 } ms kernel; { $value5 } ms in list calls), in them running { $value6 } ms user + { $value7 } ms kernel, { $value8 } ms waiting for the submission lock
log-gpu-copystat-waiting-for-the-card-per-frame-1 = { "\u0020\u0020" }waiting for the card per frame: { $value1 } submissions under 2 ms ({ $value2 } ms), { $value3 } of 2-8 ms ({ $value4 } ms), { $value5 } of 8-32 ms ({ $value6 } ms), { $value7 } longer ({ $value8 } ms); { $value9 } submissions hand nothing back to the title ({ $value10 } ms of the waiting); the longest since the last line: { $value11 } ms, { $value12 }
log-gpu-copystat-waits-for-every-earlier-shader-write-per = { "\u0020\u0020" }waits for every earlier shader write, per frame: { $value1 } for the title's barrier groups, { $value2 } for its barriers on buffers; { $value3 } indirect commands bounded (a dispatch of ours between two such waits each), { $value4 } batched clamps ended by a record written since the last; { $value5 } of all these after nothing that writes; barrier experiment { $value6 }
log-gpu-copystat-waits-for-the-write-trackers-locks-per = waits for the write trackers' locks per frame, all threads (number, time): { $value1 }
log-gpu-cores-a-physical-core-kept-for-the-submitting = a physical core kept for the submitting thread alone, every other thread off it (VICTORY_SUBMIT_CORE_ALONE=1)
log-gpu-cores-could-not-pin-submitting-thread-to-dedicated = could not pin submitting thread to dedicated core
log-gpu-cores-cpu-name-1-ms-0-on-the = cpu { $name } { $value1 } ms, { $value2 }% on the fast cores: { $value3 }
log-gpu-cores-list-translator-priority-victory-list-priority = list translator priority (VICTORY_LIST_PRIORITY)
log-gpu-cores-long-pipelines-are-kept-on-the-fast = long pipelines are kept on the fast cores
log-gpu-cores-no-core-kept-for-the-submitting-thread = no core kept for the submitting thread: fewer than six cores, or no SMT
log-gpu-cores-no-core-kept-for-the-submitting-thread-2 = no core kept for the submitting thread: the process's sets were refused
log-gpu-cores-no-larger-cache-on-a-part-of = no larger cache on a part of 16 logical processors or more: the process is not placed
log-gpu-cores-submitting-thread-placed-on-dedicated-core-victory = submitting thread placed on dedicated core (VICTORY_SUBMIT_CORE)
log-gpu-cores-the-pipeline-worker-s-processors-could-not = the pipeline worker's processors could not be set
log-gpu-cores-the-process-could-not-be-put-on = the process could not be put on the larger cache's processors
log-gpu-cores-the-process-is-not-put-on-the = the process is not put on the logical processors under the larger cache (VICTORY_CACHE_CORES=1: it is)
log-gpu-cores-the-process-runs-on-the-logical-processors = the process runs on the logical processors under the larger cache, pipeline makers, DirectStorage and the runtime's background compiles on the others (VICTORY_CACHE_CORES=1)
log-gpu-cores-the-process-was-started-with-an-affinity = the process was started with an affinity mask: it is not placed
log-gpu-cores-the-process-was-started-with-an-affinity-2 = the process was started with an affinity mask: no core kept for the submitting thread
log-gpu-cores-the-runtime-s-background-compiles-run-on = the runtime's background compiles run on the half the frames' are not on
log-gpu-cores-the-runtime-s-background-compiles-stay-on = the runtime's background compiles stay on the frames' cores
log-gpu-cores-the-thread-could-not-be-kept-off = the thread could not be kept off the frames' cores
log-gpu-cores-the-thread-could-not-be-kept-on = the thread could not be kept on the fast cores
log-gpu-cores-the-thread-is-kept-on-the-fast = the thread is kept on the fast cores (VICTORY_FAST_CORES=0: not)
log-gpu-cores-the-thread-s-priority-victory-helper-priority = the thread's priority (VICTORY_HELPER_PRIORITY)
log-gpu-descriptor-descriptor-heap = descriptor heap
log-gpu-descriptor-descriptor-records-the-title-copied-into-its = descriptor records the title copied into its heap as bytes (VICTORY_HEAP_SYNC=0: not looked for): per frame { $value1 } changed heap pages, { $value2 } slots looked at, { $value3 } whose record was new and was mirrored, { $value4 } new ones of draws' tables left to the draws, { $value5 } that waited for a draw first, { $value6 } ms ({ $value7 } ms waited for); of the mirrored { $value8 } no views (with those of slots that show none), { $value9 } of objects, { $value10 } others, { $value11 } samplers, { $value12 } that waited and no draw came; { $value13 } of the pages guarded views, { $value14 } MB read; { $value15 } ms asking, { $value16 } reading and comparing, { $value17 } making
log-gpu-descriptor-host-copies-made-for-small-unordered-access = host copies made for small unordered-access textures when their views were written into the view heap, since the start (VICTORY_UNORDERED_NOW_KB)
log-gpu-descriptor-placed-view-shapes-distinct-values-per-word = placed view shapes, distinct values per word (0 unordered, 1-14 the resource, 15-24 the view's words 0-9, 25-28 its words 12-15): { $value1 }; the last: { $value2 }
log-gpu-descriptor-raw-twins-of-buffer-views-made-per = raw twins of buffer views made per frame (VICTORY_RAW_VIEWS=0: none): { $value1 }, of them { $value2 } that do not begin on 16 bytes ({ $value3 } null)
log-gpu-descriptor-the-heaps-records-read-where-they-are = the heaps' records read where they are (VICTORY_SYNC_IN_PLACE=1): { $value1 } pages per frame, { $short } of them not all there since the last line
log-gpu-descriptor-writes-of-view-slots-per-frame-victory = writes of view slots per frame (VICTORY_SPANS_QUICK=1): { $value1 } leaving the placed views' spans alone, { $value2 } under their lock; the heaps' records in jobs of { $value3 } pages (VICTORY_SYNC_FINE)
log-gpu-device-a-pipeline-made-from-loose-parts = a pipeline made from loose parts
log-gpu-device-d3d12-x-device = D3D12.X device
log-gpu-device-device-asked-for-a-feature-level-above = device asked for a feature level above ours
log-gpu-device-device-created-as-an-unknown-interface = device created as an unknown interface
log-gpu-device-device-feature-query-not-implemented = device feature query not implemented
log-gpu-device-device-layouts-were-checked-against-checked-version = device layouts were checked against { $CHECKED_VERSION } only
log-gpu-device-format-support-asked = format support asked
log-gpu-device-graphics-virtual-memory = graphics virtual memory
log-gpu-device-list-and-queue-layouts = list and queue layouts
log-gpu-draw-a-decoration-bake-s-source-was-not = a decoration bake's source was not brought up to date: { $why }; { $text }
log-gpu-draw-a-decoration-bake-s-sources-were-not = a decoration bake's sources were not what title memory holds: brought up to date before the bake (VICTORY_BAKE_SOURCES=0: not)
log-gpu-draw-a-draw-of-the-title-s-decoration = a draw of the title's decoration bake: textures picked by index are uploaded synchronously first (VICTORY_BAKE_TEXTURES_MS=0: not)
log-gpu-draw-a-first-host-texture-was-admitted-just = a first host texture was admitted just over the room line (black face fix)
log-gpu-draw-a-list-ran-again-after-its-descriptor = a list ran again after its descriptor tables were given back
log-gpu-draw-a-shader-reads-a-texture-the-title = a shader reads a texture the title fills
log-gpu-draw-a-shader-takes-the-address-of-a = a shader takes the address of a buffer view that is not there: it reads 0
log-gpu-draw-a-texture-already-on-the-card-is = a texture already on the card is brought up to date although the card has no room for new ones
log-gpu-draw-a-texture-picked-by-index-changed-after = a texture picked by index changed after its upload with nothing to tell of it: uploaded again
log-gpu-draw-buffer-views-of-the-heap-made-ready = buffer views of the heap made ready for shaders that pick them by index
log-gpu-draw-decoration-bakes-sources-since-the-start = decoration bakes' sources, since the start
log-gpu-draw-flushed-deferred-texture-stand-ins-before-decoration = flushed deferred texture stand-ins before decoration bake
log-gpu-draw-no-host-list-for-synchronous-bake-uploads = no host list for synchronous bake uploads
log-gpu-draw-reflections-stand-in-a-miss-program-whose = reflections stand-in: a miss program whose rays' image or depth was not found
log-gpu-draw-reflections-stand-in-the-picture-s-depth = reflections stand-in: the picture's depth taken from the frame's table, a place the miss program does not read (counted once)
log-gpu-draw-stand-in-the-depth-place-names-a = stand-in: the depth place names a stencil plane; another depth view of the tables is taken (counted once)
log-gpu-draw-the-frontend-s-legacy-4k-projection-drawn = the frontend's legacy 4K projection drawn on the 1440p target
log-gpu-draw-the-host-device-went-while-buffer-views = the host device went while buffer views of the heap were made
log-gpu-draw-the-host-device-went-while-textures-picked = the host device went while textures picked by index were made ready; last: { $text }
log-gpu-draw-walls-trace-the-frame-s-main-pass = walls trace: the frame's main pass by scissor rectangle, and its culling dispatches
log-gpu-dxgi-display-mode-reported-to-the-title = display mode reported to the title
log-gpu-dxgi-display-refresh-rates-reported-to-the-title = display refresh rates reported to the title
log-gpu-dxgi-victory-display-refresh-outside-61-240-ignored = VICTORY_DISPLAY_REFRESH outside 61..=240: ignored
log-gpu-facewatch-face-buffer-the-writes-their-copy-back = face buffer: the writes, their copy back, and the copies that read them (VICTORY_FACE_WATCH)
log-gpu-facewatch-face-buffers-ranges-the-face-programs-write = face buffers: ranges the face programs write, refreshes of other copies over them, and those that differ from title memory after it (VICTORY_FACE_WATCH)
log-gpu-facewatch-the-face-programs-buffers-are-watched-a = the face programs' buffers are watched, a line a frame (VICTORY_FACE_WATCH=1)
log-gpu-faultbook-book-of-faults-not-written = book of faults not written
log-gpu-faultbook-book-of-faults-written = book of faults written
log-gpu-fence-a-blocking-fence-wait-is-still-waiting = a blocking fence wait is still waiting
log-gpu-fence-blocking-fence-wait-gave-up-victory-fence = blocking fence wait gave up (VICTORY_FENCE_WAIT_MS)
log-gpu-fence-blocking-fence-wait-not-met-what-queues = blocking fence wait not met: what queues hold runs now, as at a present
log-gpu-fence-blocking-fence-wait-without-a-host = blocking fence wait without a host
log-gpu-fence-fence = fence
log-gpu-fetchmem-fetch-memory-no-memory-to-fetch-what = fetch memory: NO MEMORY TO FETCH what shaders wrote to the card's memory: the fetch is skipped and the title goes on; those bytes in title memory stay as they were until the next fetch of the pieces
log-gpu-fg-fg-probe-warm-up-over-measuring = FG probe: warm-up over, measuring
log-gpu-fg-rect-fsr-3-frame-generation-generation-rectangle-left = FSR 3 frame generation: generation rectangle (left, top, width, height)
log-gpu-fg-rect-fsr-3-frame-generation-generation-rectangle-switches = FSR 3 frame generation: generation rectangle switches
log-gpu-fg-rect-victory-fg-rect-ignored-why = VICTORY_FG_RECT ignored: { $why }
log-gpu-fill-wait-fills-waited-for-under-flights-writes-victory = fills waited for under flights' writes (VICTORY_FILL_WAIT_CHECK), per frame: { $value1 } read, { $value2 } the same after the wait; { $value3 }
log-gpu-font-hud-text-renderer-failed = HUD text renderer failed
log-gpu-frame-frame-interval = frame interval
log-gpu-frame-frame-interval-of-ours-in-place-of = frame interval of ours in place of the title's (VICTORY_FRAME_INTERVAL_MS)
log-gpu-frame-frame-pacing-times-between-frame-beginnings-bands = frame pacing: times between frame beginnings (bands <12, <20, <28, <38, <55, <70, more ms)
log-gpu-frame-frame-wait = frame wait
log-gpu-frame-frame-waits-in-the-last-5-s = frame waits in the last 5 s: { $list }
log-gpu-frame-log-cannot-create-frame-csv = cannot create frame CSV
log-gpu-frame-victory-frame-interval-ms-expected-milliseconds-from = VICTORY_FRAME_INTERVAL_MS: expected milliseconds from 0 to 1000; the title's interval kept
log-gpu-frame-victory-frame-interval-us-frame-interval-overridden = VICTORY_FRAME_INTERVAL_US: frame interval overridden
log-gpu-fsr-fidelityfx-could-not-drain-generation-keeping-its = FidelityFX could not drain generation; keeping its context alive
log-gpu-fsr-fidelityfx-frame-generation-signed-sdk-libraries-loaded = FidelityFX frame generation: signed SDK libraries loaded
log-gpu-fsr-fsr-3-frame-generation-destroyed-the-diagnostic = FSR 3 frame generation: destroyed the diagnostic's swap chain context
log-gpu-fsr-fsr-3-frame-generation-fidelityfx-did-not = FSR 3 frame generation: FidelityFX did not make the swap chain; made as before, frame generation off
log-gpu-fsr-fsr-3-frame-generation-fidelityfx-swap-chain = FSR 3 frame generation: FidelityFX swap chain creation failed
log-gpu-fsr-fsr-3-frame-generation-its-context-goes = FSR 3 frame generation: its context goes with the swap chain's buffers
log-gpu-fsr-fsr-3-frame-generation-its-context-is = FSR 3 frame generation: its context is made again for other sizes
log-gpu-fsr-fsr-3-frame-generation-its-context-was = FSR 3 frame generation: its context was retired for a movie present
log-gpu-fsr-fsr-3-frame-generation-its-context-was-2 = FSR 3 frame generation: its context was made
log-gpu-fsr-fsr-3-frame-generation-its-context-was-3 = FSR 3 frame generation: its context was not made; presents stay plain
log-gpu-fsr-fsr-3-frame-generation-our-swap-chain = FSR 3 frame generation: our swap chain is FidelityFX's frame interpolation swap chain
log-gpu-fsr-fsr-3-frame-generation-stays-off-dlss = FSR 3 frame generation stays off: DLSS Frame Generation runs on this card
log-gpu-fsr-fsr-3-frame-generation-streamline-s-dxgi = FSR 3 frame generation: Streamline's DXGI factory was refused; retrying with the native factory
log-gpu-fsr-fsr-3-frame-generation-switched = FSR 3 frame generation switched
log-gpu-fsr-fsr-3-frame-generation-the-display-swap = FSR 3 frame generation: the display swap chain was created through Streamline's DXGI factory
log-gpu-fsr-fsr-3-frame-generation-the-swap-chain = FSR 3 frame generation: the swap chain has no IDXGISwapChain3
log-gpu-fsr-fsr-3-frame-generation-why-it-stays = FSR 3 frame generation: { $why }; it stays off
log-gpu-fsr-fsr-4-frame-generation-fidelityfx-confirmed-generator = FSR 4 frame generation: FidelityFX confirmed generator provider 4.0.2
log-gpu-fsr-fsr-4-frame-generation-fidelityfx-confirmed-swap = FSR 4 frame generation: FidelityFX confirmed swap-chain provider 4.0.0
log-gpu-fsr-fsr-4-frame-generation-no-matching-velocity = FSR 4 frame generation: no matching velocity-pass camera; using ordinary presents
log-gpu-fsr-fsr-4-frame-generation-only-the-donor = FSR 4 frame generation: only the donor's SDR swap-chain format is supported; using ordinary presents
log-gpu-fsr-fsr-4-frame-generation-proxy-presentation-counters = FSR 4 frame generation: proxy presentation counters
log-gpu-fsr-fsr-4-frame-generation-the-adapter-does = FSR 4 frame generation: the adapter does not expose both the 4.0.2 generator and 4.0.0 swap chain; using ordinary presents
log-gpu-fsr-fsr-4-frame-generation-the-created-generator = FSR 4 frame generation: the created generator did not confirm provider 4.0.2; using ordinary presents
log-gpu-fsr-fsr-4-frame-generation-the-created-proxy = FSR 4 frame generation: the created proxy did not confirm provider 4.0.0; using ordinary presents
log-gpu-gaps-graphics-queue-gap-window-microseconds = graphics queue gap window (microseconds)
log-gpu-gpudetile-the-texture-detile-shader = the texture detile shader: { $value1 }
log-gpu-gpudetile-title-textures-are-detiled-on-the-card = title textures are detiled on the card (VICTORY_GPU_DETILE)
log-gpu-gpudetile-title-textures-made-from-now-on-are = title textures made from now on are detiled { $value1 } (VICTORY_GPU_DETILE=alt)
log-gpu-gpudetile-victory-gpu-detile-the-detile-shader-could = VICTORY_GPU_DETILE: the detile shader could not be made; textures are detiled on the PC
log-gpu-heap-hooks-heap-hooks-a-view-heap-that-does = heap hooks: a view heap that does not begin on 64 KiB, synced by its pages as before
log-gpu-heap-hooks-heap-hooks-a-write-into-the-hooked = heap hooks: a write into the hooked view heap that no hook took{ $through }; the process stops (VICTORY_HEAP_HOOKS=1: hook this writer, or turn the hooks off)
log-gpu-heap-hooks-heap-hooks-another-placed-view-heap-synced = heap hooks: another placed view heap, synced by its pages as before
log-gpu-heap-hooks-heap-hooks-off-for-this-executable-the = heap hooks: off for this executable, the view heap is synced by its pages (VICTORY_HEAP_HOOKS=1)
log-gpu-heap-hooks-heap-hooks-the-hooked-view-heap-went = heap hooks: the hooked view heap went
log-gpu-heap-hooks-heap-hooks-the-title-s-stores-into = heap hooks: the title's stores into its view heap are hooked; the heap's memory is guarded, a write no hook takes is traced (VICTORY_HEAP_HOOKS; VICTORY_HEAP_HOOKS_STRICT=1 stops the process there)
log-gpu-heap-hooks-heap-hooks-the-title-s-view-heap = heap hooks: the title's view heap is synced by what its hooked writers note, not by its pages; its memory stays guarded (VICTORY_HEAP_HOOKS)
log-gpu-heap-hooks-heap-hooks-the-writers-trace-could-not = heap hooks: the writers' trace could not be written
log-gpu-heap-hooks-heap-hooks-victory-heap-hooks-1-not = heap hooks (VICTORY_HEAP_HOOKS=1): not working, the title's stores were not hooked (the launcher's log says why)
log-gpu-heap-hooks-heap-hooks-victory-heap-hooks-1-per = heap hooks (VICTORY_HEAP_HOOKS=1) per frame: slots taken { $value1 } records, { $value2 } no records, { $value3 } given back; { $value4 } blocks in { $value5 } runs, { $value6 } takings; { $value7 } blocks guarded again, { $value8 } ranges changed by others; { $value9 } records of ours, { $value10 } title copies into the heap; { $value11 } ways to our view found, { $value12 } not; { $value13 } blocks told to the watch
log-gpu-heap-hooks-heap-hooks-writes-no-hook-took-1 = heap hooks: writes no hook took, { $value1 } per frame, taken and traced (VICTORY_HEAP_HOOKS_STRICT=1: stop instead): { $writers }
log-gpu-heap-marks-the-heaps-records-asked-for-at-the = the heaps' records asked for at the title's submit, per frame (VICTORY_HEAP_SYNC_AT_SUBMIT=1): the submitting thread waited { $value1 } ms in { $value2 } preparings; { $value3 } rounds asked for at a submit, { $value4 } preparings found theirs asked earlier, { $value5 } asked it at the preparing, { $value6 } had no mark; { $value7 } preparings wrote a heap's memory
log-gpu-hlsl-name-compiled-by-dxc = { $name }: compiled by DXC
log-gpu-hlsl-name-dxc = { $name }: DXC: { $value1 }
log-gpu-hlsl-name-dxc-failed-too-victory-dxc-names = { $name }: DXC failed too (VICTORY_DXC names dxcompiler.dll or its folder)
log-gpu-hlsl-name-entry-compiled-by-dxc-as-six = { $name } ({ $entry }): compiled by DXC as { $six }
log-gpu-hlsl-name-entry-dxc-failed-too-victory-dxc = { $name } ({ $entry }): DXC failed too (VICTORY_DXC names dxcompiler.dll or its folder)
log-gpu-hlsl-name-entry-target-the-system-s-hlsl = { $name } ({ $entry }, { $target }): the system's HLSL compiler refused it ({ $value1 }); trying DXC
log-gpu-hlsl-name-the-system-s-hlsl-compiler-refused = { $name }: the system's HLSL compiler refused it ({ $value1 }); trying DXC
log-gpu-hooks-the-timeline-s-wrappers-are-in-victory = the timeline's wrappers are in (VICTORY_TIMELINE)
log-gpu-host-a-pipeline-enables-the-depth-bounds-test = a pipeline enables the depth bounds test, which the host GPU does not support: its draws pass at every depth
log-gpu-host-a-placed-texture-view-makes-older-views = a placed texture view makes older views of other memory stale
log-gpu-host-a-present-shown-at-once-was-refused = a present shown at once was refused; presenting at the next refresh for the rest of the run
log-gpu-host-a-present-was-refused-logged-once = a present was refused (logged once)
log-gpu-host-a-wait-for-landings-found-the-line = a wait for landings found the line empty and its wait not met; given up (counted in idle waits)
log-gpu-host-an-upload-buffer-refused-for-want-of = an upload buffer refused for want of memory (0x8007000E) was made once the spares were freed
log-gpu-host-asked-early-by-a-thread-of-its = asked early by a thread of its own per frame: { $value1 } pieces of 2 MiB, { $value2 } ms (VICTORY_ASK_EARLY)
log-gpu-host-bytes-of-submissions-own-sent-up-per = bytes of submissions' own sent up per frame (VICTORY_SEND_OWN): { $value1 } MB in { $value2 } runs, { $value3 } words in scatters; { $value4 } ms taking them out of the CPU sides
log-gpu-host-cannot-present-this-format = cannot present this format
log-gpu-host-cannot-present-this-format-without-the-compositor = cannot present this format without the compositor
log-gpu-host-card-memory-shaders-use-every-frame-kept = card memory shaders use every frame kept on the card before textures (VICTORY_RESIDENCY_HIGH), since the start: { $n } allocations, { $value1 } refused
log-gpu-host-card-memory-the-cpu-maps = card memory the CPU maps
log-gpu-host-could-not-record-display-composite-presenting-the = could not record display composite; presenting the base plane
log-gpu-host-could-not-record-the-single-plane-draw = could not record the single-plane draw; frame not shown
log-gpu-host-cpu-mirrors-in-pageable-process-memory = CPU mirrors in pageable process memory
log-gpu-host-crash-tracing-asked-for-and-not-there = crash tracing asked for and not there: no device-removed data settings
log-gpu-host-crash-tracing-on-device-removed-data = crash tracing on (device-removed data)
log-gpu-host-cs-defragheap-computerelocations-counters = CS_DefragHeap_ComputeRelocations counters
log-gpu-host-cs-defragheap-computerelocations-counters-no-device-to = CS_DefragHeap_ComputeRelocations counters, no device to read the waits
log-gpu-host-cs-defragheap-computerelocations-since-start = CS_DefragHeap_ComputeRelocations since start
log-gpu-host-d3d12-text = D3D12: { $text }
log-gpu-host-d3d12createdevice-selected-adapter-fl-12-0-id3d12device = D3D12CreateDevice(selected adapter, FL 12_0, ID3D12Device) failed
log-gpu-host-device-removed-data = device-removed data{ $value1 }
log-gpu-host-display-output-compositing-the-planes-an-overlay = display output: compositing the planes (an overlay, or part of a plane or a place on the screen)
log-gpu-host-dropped-1-frame-without-a-host-pipeline = dropped { $value1 }/frame without a host pipeline: { $why }
log-gpu-host-dxgi-did-not-identify-the-warp-adapter = DXGI did not identify the WARP adapter as software; refusing device
log-gpu-host-exact-texture-refreshes-uploads-before-a-bake = exact texture refreshes (uploads before a bake) that found title memory being remapped, per frame: { $read } read whole through the kernel without waiting, { $waited } waited (a page was not there) (VICTORY_EXACT_NO_WAIT=0: all wait)
log-gpu-host-fetched-pieces-checked-per-frame-victory-fetch = fetched pieces checked per frame (VICTORY_FETCH_CHECK): { $value1 }, of which { $value2 } were not what their flight ended                  with (caught while a later flight was at them, or title bytes went up meanwhile); { $value3 } were found whole when                  fetched again
log-gpu-host-fills-made-beside-submissions = fills made beside submissions
log-gpu-host-fills-of-upload-memory-that-wait-for = fills of upload memory that wait for flights are made beside the submission (VICTORY_TEAM_FAST=1)
log-gpu-host-first-frame-presented = first frame presented
log-gpu-host-first-host-textures-admitted-just-over-the = first host textures admitted just over the room line in the last 5 seconds: { $first_full }; first-upload room decisions: { $allow } allowed, { $explicit } refused by an explicit byte limit, { $no_memory } without memory info, { $allowance_off } with the allowance off, { $filled } at the texture-copy ceiling, { $whole } at the whole-card budget
log-gpu-host-frame-memory-sample = frame memory sample
log-gpu-host-frame-times-frames-in-seconds-1-s = frame times: { $value1 } frames in { $seconds } s ({ $lost } not kept): shortest { $value2 } ms, median { $value3 }, longest { $value4 }; each (0.1 ms): { $value5 }
log-gpu-host-frame-times-frames-median-1-ms-p95 = frame times: { $value1 } frames, median { $value2 } ms, p95 { $value3 }, p99 { $value4 }, longest { $value5 }; { $value6 } over 50 ms, { $value7 } over 100 ms
log-gpu-host-gpu-based-validation-on = GPU-based validation on
log-gpu-host-host-copies-in-the-card-s-memory = host copies in the card's memory: { $value1 } copies { $value2 } MB, their bytes from before { $value3 } MB; per frame: { $value4 } MB sent up in { $value5 } ranges, { $value6 } pieces compared on the card, { $value7 } of them fetched ({ $value8 } MB) with { $value9 } more waits for the card ({ $value10 } ms)
log-gpu-host-host-d3d12-device-ready = host D3D12 device ready
log-gpu-host-host-depth-bounds-support = host depth bounds support
log-gpu-host-host-descriptor-heap = host descriptor heap
log-gpu-host-host-descriptor-heap-made-null = host descriptor heap made null
log-gpu-host-host-descriptor-heap-not-made-null = host descriptor heap not made null
log-gpu-host-host-device-on-the-card-the-monitor = host device on the card the monitor is on, else the one with the most memory of its own (VICTORY_ADAPTER names another)
log-gpu-host-host-device-on-the-software-adapter-warp = host device on the software adapter (WARP)
log-gpu-host-host-graphics-state = host graphics state
log-gpu-host-host-mesh-pipeline = host mesh pipeline
log-gpu-host-host-mesh-shader-support = host mesh shader support
log-gpu-host-host-pipeline = host pipeline
log-gpu-host-host-pipeline-refused-with-the-rectangle-geometry = host pipeline refused with the rectangle geometry stage
log-gpu-host-host-shader-model = host shader model
log-gpu-host-host-shader-model-below-6-6-no = host shader model below 6.6: no translated shader can run here. On Windows 10, `victory play` fetches Microsoft's newer Direct3D 12 runtime (D3D12\D3D12Core.dll beside victory.exe); otherwise update the graphics driver
log-gpu-host-host-submission-not-waited-for = host submission not waited for
log-gpu-host-host-view-heap-capped-at-size-fitted = host view heap capped at { $size } ({ $fitted } title + { $extra } dynamic slots); views past { $fitted } read a null slot
log-gpu-host-host-view-heaps-hold-views-views-view = host view heaps hold { $views } views; view indices are clamped to the null slot at the end from the first shader on
log-gpu-host-host-wave-lanes = host wave lanes
log-gpu-host-indirect-mesh-dispatches-the-largest-group-count = indirect mesh dispatches: the largest group count asked for { $mesh_largest } (run: at most 65535), { $mesh_groups } groups asked per frame; { $refused } indirect records a frame ran empty for want of their list's budget (2^27), the largest cost of one { $biggest } (0: under 2^22)
log-gpu-host-joined-submissions-cut-before-a-part-that = joined submissions cut before a part that waits for flights, per frame (VICTORY_CUT_WAITING=1): { $value1 }
log-gpu-host-made-aside = made aside
log-gpu-host-makewindowassociation-no-alt-enter-failed = MakeWindowAssociation(NO_ALT_ENTER) failed
log-gpu-host-memory-now-committed-mb-the-card-s = memory now: committed { $value1 } MB, the card's own { $value2 } MB in use of a budget of { $value3 } MB, the PC's shared with the card { $value4 } MB in use
log-gpu-host-mesh-signature-link-failed = mesh signature link failed
log-gpu-host-new-card-memory-waited-for-until-it = new card memory waited for until it is mapped (VICTORY_WAIT_RESIDENT=0: not), since the start: { $n } times, { $value1 } ms, the longest { $value2 } ms
log-gpu-host-new-host-lists-for-the-title-s = new host lists for the title's lists left open per frame (VICTORY_FRESH_OPEN=0: closed at once): { $open }, { $kept } resets of the title found them so and had nothing to undo, { $closed } closed after all
log-gpu-host-new-memory-asked-to-be-resident-where = new memory asked to be resident where it is made (VICTORY_RESIDENT_LATER=1), since the start: { $value1 } times, { $value2 } ms asking; waited for before a descriptor slot { $n } times, { $value3 } ms with the mapping, the longest { $value4 } ms; queues waited on the card { $value5 } times
log-gpu-host-new-memory-not-waited-for-until-it = new memory not waited for until it is mapped
log-gpu-host-new-memory-waited-for-victory-wait-resident = new memory waited for (VICTORY_WAIT_RESIDENT=0: not), since the start: { $n } times, { $value1 } ms, the longest { $value2 } ms
log-gpu-host-no-buffer-in-card-memory-the-cpu = no buffer in card memory the CPU maps
log-gpu-host-no-copy-queue-what-shaders-wrote-to = no copy queue: what shaders wrote to the card's memory is fetched on the drawing queue
log-gpu-host-no-descriptor-heap-for-a-depth-plane = no descriptor heap for a depth-plane twin
log-gpu-host-no-enqueuemakeresident-new-memory-is-waited-for = no EnqueueMakeResident: new memory is waited for where it is made
log-gpu-host-no-event-for-the-thread-that-settles = no event for the thread that settles submissions sent ahead
log-gpu-host-no-fence-for-fills-beside-submissions-they = no fence for fills beside submissions: they wait as before
log-gpu-host-no-free-dynamic-descriptor-slots-a-table = no free dynamic descriptor slots: a table is not made
log-gpu-host-no-heap-to-make-views-in-they = no heap to make views in: they are made in place
log-gpu-host-no-host-copies-in-the-card-s = no host copies in the card's memory: the compare could not be made
log-gpu-host-no-host-d3d12-device-command-lists-will = no host D3D12 device; command lists will not run
log-gpu-host-no-host-descriptor-heap = no host descriptor heap
log-gpu-host-no-host-list-for-a-prelude = no host list for a prelude
log-gpu-host-no-host-pipeline-reason-logged-once = no host pipeline: { $reason } (logged once)
log-gpu-host-no-host-view-heap = no host view heap
log-gpu-host-no-pipeline-to-draw-a-depth-plane = no pipeline to draw a depth plane from its twin: such planes stay as they are
log-gpu-host-no-read-back-buffer = no read-back buffer
log-gpu-host-no-rectangle-geometry-stage = no rectangle geometry stage
log-gpu-host-no-shared-buffer = no shared buffer
log-gpu-host-no-swap-chain = no swap chain
log-gpu-host-no-thread-for-fills-beside-submissions-they = no thread for fills beside submissions: they wait as before
log-gpu-host-no-thread-for-the-card-s-clock = no thread for the card's clock: the frame line's idle times stay 0
log-gpu-host-no-thread-to-settle-submissions-sent-ahead = no thread to settle submissions sent ahead: they are settled by the calls that follow
log-gpu-host-no-unordered-access-buffer = no unordered-access buffer
log-gpu-host-no-upload-buffer = no upload buffer
log-gpu-host-no-window-of-the-title-s-among = no window of the title's among ours: presenting to the first with a client area, if any
log-gpu-host-of-the-title-memory-read-wait-per = of the title memory read wait, per frame, by what was read: { $value1 } ({ $value2 } in all, against { $value3 } ms for why read)
log-gpu-host-of-the-waiting-for-the-card-in = of the waiting for the card in settles, per frame, by what settled: a synchronous submission or present { $value1 } ms, the card had run them { $value2 }, a wait for a memory value { $value3 }, title memory changed under shader writes { $value4 }, title memory read { $value5 }, a step of ours { $value6 }, lists in the air { $value7 }, bottom-of-pipe writes { $value8 }, a blocking fence wait { $value9 }, a reason with no place of its own: { $value10 } and { $value11 } (a wait that landed outside the WHY_ places above; they were counted in the total but never named until now)
log-gpu-host-our-passes-over-copies-in-the-card = our passes over copies in the card's memory per frame: { $passes } hash passes over { $pieces } pieces after ranges were sent up (VICTORY_CARD_REHASH_RUNS=1 joins them: now { $value1 }), { $compares } compare passes; { $wc_left } MB declared written in write-combined memory left on the card (VICTORY_WC_NO_BACK); { $gpu_ro_left } MB declared written in GPU-read-only memory clipped (VICTORY_GPU_RO_SKIP)
log-gpu-host-pixel-signature-link-failed = pixel signature link failed
log-gpu-host-placed-texture-view-not-mirrored-null-resource = placed texture view not mirrored (null): resource { $resource }, view { $value1 }
log-gpu-host-placed-texture-views-writes-of-another-view = placed texture views: { $value1 } writes of another view of the texture a slot showed (it kept the old view until the new was made)
log-gpu-host-present = present
log-gpu-host-present-budget-window-window-intervals-elapsed-ns = present budget: window={ $window } intervals={ $value1 } elapsed_ns={ $value2 } over_60hz={ $value3 } over_30hz={ $value4 } attempts={ $value5 } refused_attempts={ $value6 } retried={ $value7 } accepted={ $value8 } status={ $value9 } failed={ $value10 }
log-gpu-host-present-intervals-ns-window-window-samples = present intervals ns: window={ $window } { $samples }
log-gpu-host-presenting-to-a-window = presenting to a window
log-gpu-host-refreshes-among-the-steps-per-frame-flushes = refreshes among the steps per frame, flushes of many: { $value1 } ms sifting, { $value2 } asking the write watch ahead over { $value3 }          ranges, { $value4 } copying on the threads (VICTORY_FLUSH_SIFT is { $value5 })
log-gpu-host-refreshes-in-front-of-submissions-per-frame = refreshes in front of submissions per frame: { $value1 } ms sifting, { $value2 } asking the write watch ahead over { $value3 } ranges, { $value4 }          copying on the threads (VICTORY_FRONT_SIFT is { $value5 })
log-gpu-host-root-signature = root signature: { $value1 }
log-gpu-host-screenshot-not-taken-no-read-back-buffer = screenshot not taken: no read-back buffer
log-gpu-host-shader-view-of-a-depth-stencil-texture = shader view of a depth-stencil texture
log-gpu-host-slots-of-textures-made-while-lists-sent = slots of textures made while lists sent before them ran, shown once those had run (VICTORY_SHOW_NEW_LATER=1), since the start: { $value1 }
log-gpu-host-slots-shown-after-their-texture-s-upload = slots shown after their texture's upload (VICTORY_SHOW_AFTER=1), since the start: { $n }, { $value1 } frames after they were asked for, the longest { $most }; the neutral texture meanwhile in { $value2 }; { $value3 } not shown any more by then
log-gpu-host-slots-that-showed-a-texture-and-were = slots that showed a texture and were written with another, since the start: { $value1 } of the same kind elsewhere, { $value2 } of another size, { $value3 } others, { $value4 } of another dimension; { $value5 } of them kept what they showed meanwhile (VICTORY_KEEP_SHOWN); moved ones checked: { $value6 } with the same bytes kept, { $value7 } with other bytes shown neutral (VICTORY_KEEP_SHOWN=checked)
log-gpu-host-slots-that-went-on-showing-another-texture = slots that went on showing another texture until the new one came, since the start: of one of the same kind elsewhere { $value1 } had the new one's bytes, { $value2 } others, { $value3 } not known; of others { $value4 }, { $value5 }, { $value6 }
log-gpu-host-slow-host-list = slow host list
log-gpu-host-slow-host-submission = slow host submission
log-gpu-host-slow-list-command-ms-1-ms-op = slow list command, { $ms } ms: { $op }
log-gpu-host-slow-relay-fence-wait = slow relay fence wait
log-gpu-host-slow-relay-landing = slow relay landing
log-gpu-host-slow-retirement = slow retirement
log-gpu-host-stopped-writing-frame-csv = stopped writing frame CSV
log-gpu-host-submissions-are-sent-by-a-thread-of = submissions are sent by a thread of their own, the next one prepared meanwhile (VICTORY_SUBMIT_SPLIT)
log-gpu-host-submissions-are-sent-to-the-card-without = submissions are sent to the card without a wait for each (VICTORY_LATE_WAIT=1)
log-gpu-host-submissions-sent-ahead-not-waited-for = submissions sent ahead not waited for
log-gpu-host-swap-chain-frames-shown-as-soon-as = swap chain: frames shown as soon as presented (VICTORY_TEARING=0: at the next refresh)
log-gpu-host-swap-chain-has-no-parent-factory-alt = swap chain has no parent factory; Alt+Enter not taken from DXGI
log-gpu-host-swap-chain-not-resized = swap chain not resized
log-gpu-host-sweeps-behind-flights = sweeps behind flights
log-gpu-host-texture-refreshes-per-frame-all-threads-all = texture refreshes per frame, all threads: { $all } ms, of them { $own } ms waiting for a texture another thread is refreshing, { $asking } ms asking the write watch and the guards, { $still } ms waiting for title memory to hold still (the runtime remapping it); the rest is reading, hashing and detiling
log-gpu-host-texture-refreshes-that-did-not-wait-for = texture refreshes that did not wait for title memory to hold still, per frame (VICTORY_TEXTURE_NO_WAIT=1): { $through } read through the kernel, { $left } left for the next refresh (a page was not there), { $filled } first fillings from the pages there (VICTORY_TEXTURE_FILL=0: left empty), { $short } of them with less than was mapped (looked at again)
log-gpu-host-textures-picked-by-index-served-for-the = textures picked by index served for the first time in the last 5 seconds: { $value1 } at their first look, { $value2 } frames after they were due ({ $value3 } at most: the pass's own lateness), { $value4 } after their memory was found not there, { $value5 } frames after their write ({ $value6 } at most)
log-gpu-host-textures-picked-by-index-the-queue-queued = textures picked by index, the queue: { $queued } slots, { $due } of them due (the oldest not uploaded yet written { $oldest } frames ago), { $away } waiting for their memory, { $partly } uploaded in part, { $again } uploaded whole and waiting to be looked at again; since the start: { $value1 } slots found uploaded already by the draws that read them through tables, { $value2 } writes of tables' slots (due some frames later), { $value3 } slots taken out as read through a table, { $parts } uploads of textures not all mapped ({ $tails } of them without their first page), { $same } looks that found no more mapped; { $value4 } slots made stale by a newer view of other memory there, { $value5 } ranges of memory mapped, unmapped or written under texture views ({ $value6 } evicted from history), { $value7 } slots made due by them, { $value8 } made slots found unmapped and made null
log-gpu-host-the-card-s-clock-per-frame-nothing = the card's clock per frame: nothing of ours queued { $idle } ms (the card about { $value1 }% busy by this count), { $behind } ms of that while the submitting thread was working (the card idle behind us), the rest outside marked submit work; the submitting thread stood waiting for the card { $stood } ms
log-gpu-host-the-driver-s-shader-cache-could-not = the driver's shader cache could not be switched off
log-gpu-host-the-heaps-records-begun-as-a-submission = the heaps' records begun as a submission took the lock, per frame (VICTORY_HEAP_SYNC_FIRST=1): { $first }, and { $again } begun again after a wait for flights
log-gpu-host-the-pass-over-textures-picked-by-index = the pass over textures picked by index, in the last 5 seconds: { $all } ms in all, of them { $looks } ms looking again at slots uploaded whole, { $mapped } ms asking what of a texture's memory is mapped, { $same } ms asking whether a host copy holds what memory holds, { $made } ms making host copies (creation and residency), { $views } ms making the slots' views, { $staged } ms staging uploads, { $value1 } ms the rest; uploaded since the start: { $value2 } textures, { $value3 } MB
log-gpu-host-the-pass-over-textures-picked-by-index-3 = the pass over textures picked by index, its parts in the last 5 seconds: slots shown: { $value1 } ms made at once ({ $made }), { $value2 } ms shown after their upload ({ $after }), { $value3 } ms flipped ({ $flipped }); nothing to bring up to date: { $value4 } views of textures the host writes, { $value5 } without a texture, { $value6 } the host's own texture, { $value7 } of them made at once; before the loops: { $due_by_memory } ms making slots due, { $remade } ms views made again and slots flipped, { $due_list } ms taking the slots due, { $value8 } ms the rest
log-gpu-host-the-pass-over-the-heap-s-views = the pass over the heap's views per frame: { $value1 } ms looking at slots, { $value2 } their copies' spans and refreshes, { $value3 } textures; the first two beside the recording (VICTORY_HEAP_PASS_ASIDE), { $value4 } ms waited for at the lists' close (or submission)
log-gpu-host-the-relay-per-frame-victory-relay-1 = the relay per frame (VICTORY_RELAY=1): { $value1 } flights landed in { $value2 } landings by the thread that copies back, beside the submitting thread; that thread waited { $value3 } ms for the card with nothing to land and { $value4 } ms for fetches of card copies' pieces, and was { $value5 } ms landing in all (the frame line's "copying back" is its time; "settles" above are waits of other threads for it)
log-gpu-host-the-sending-thread-s-part-of-the = the sending thread's part of the preparing per frame (VICTORY_SUBMIT_SPLIT): { $value1 } ms recording what goes up to copies in the card's memory, { $value2 } ms until the heaps' records were made (and the slots after them), { $value3 } ms putting the lists on the queue
log-gpu-host-the-swap-chain-s-buffers-were-made = the swap chain's buffers were made again for another size or format
log-gpu-host-the-system-changed-the-budget-of-the = the system changed the budget of the card's memory from { $value1 } MB to { $value2 } MB (frame { $value3 }); at the last look { $value4 } MB of the card's and { $value5 } MB of the PC's shared memory were in use
log-gpu-host-the-thread-that-sends-prepared-submissions-per = the thread that sends prepared submissions, per frame (VICTORY_SUBMIT_SPLIT): { $value1 } sent, it worked { $value2 } ms, { $value3 } of them waiting for landings; other submissions waited { $value4 } ms for it
log-gpu-host-title-buffer-copies-at-their-place-in = title buffer copies at their place in the lists, per frame (VICTORY_COPIES_IN_PLACE): { $value1 } of { $value2 } KB, { $value3 } of them out of what shaders wrote; { $value4 } copies into textures out of what shaders wrote; { $constants } constants read in place; { $value6 } fills that took a copy's bytes (VICTORY_FORWARD_PLACED={ $value7 })
log-gpu-host-title-buffer-copies-recorded-per-frame-copies = title buffer copies recorded per frame: { $copies }, of them { $joined } continue the one before (VICTORY_JOIN_COPIES=1 makes those one copy with it: now { $value1 })
log-gpu-host-title-bytes-put-in-under-flights-shader = title bytes put in under flights' shader writes per frame (VICTORY_LATE_WAIT=2): { $pages } pages looked at, { $runs } changed runs, { $value1 } MB
log-gpu-host-title-slot-past-the-host-heap = title slot past the host heap
log-gpu-host-two-plane-composer-not-made-after-resize = two-plane composer not made after resize; showing base plane only
log-gpu-host-two-plane-composer-not-made-showing-base = two-plane composer not made; showing base plane only
log-gpu-host-unordered-access-view-of-a-depth-texture = unordered access view of a depth texture
log-gpu-host-victory-dynamic-slots-capped-within-portable-views = VICTORY_DYNAMIC_SLOTS capped within PORTABLE_VIEWS to preserve title descriptor slots
log-gpu-host-victory-gpu-ro-check-gpu-compare-saw = VICTORY_GPU_RO_CHECK: GPU compare saw changed bytes inside a GPU-read-only region
log-gpu-host-video-memory-as-the-system-counts-it = video memory as the system counts it, { $when }: the card's own: budget { $value2 } MB, in use { $value3 } MB, { $value4 } MB could still be reserved, { $value5 } MB reserved; the PC's shared with the card: budget { $value6 } MB, in use { $value7 } MB, { $value8 } MB could still be reserved, { $value9 } MB reserved (the layer reserves none)
log-gpu-host-waits-for-landings-given-up-with-nothing = waits for landings given up with nothing left to land: { $idle } since the start
log-gpu-host-walls-trace-a-read-back-lands-in = walls trace: a read-back lands in title memory
log-gpu-host-what-shaders-wrote-is-copied-back-by = what shaders wrote is copied back by a thread of its own, beside the submitting thread (VICTORY_RELAY=1)
log-gpu-host-what-shaders-wrote-put-into-title-memory = what shaders wrote put into title memory per frame (VICTORY_EXACT_BACK): { $value1 } pieces in { $value2 } writes, { $value3 } MB; { $value4 } pieces joined over gaps
log-gpu-host-when-the-host-device-went = when the host device went: { $value1 }
log-gpu-host-write-back-scratch-default = write-back scratch default
log-gpu-host-write-back-upload-buffer-failed-falling-back = write-back upload buffer failed; falling back to upload heap
log-gpu-host-write-back-upload-memory-unsupported-using-upload = write-back upload memory unsupported; using upload heap
log-gpu-host-write-watch-askings-of-a-millisecond-or = write-watch askings of a millisecond or more: { $value1 } a frame, { $value2 } ms a frame; the longest asking { $value3 } ms
log-gpu-host-writes-behind-the-guards-since-the-start = writes behind the guards, since the start: { $writes } DirectStorage writes into physical pages at addresses the                      title had mapped ({ $value1 } MB); { $guarded } guarded 64 KiB blocks of host copies lay under them ({ $value2 }); { $plain } reads to                      plain addresses finished ({ $value3 }); { $kept } ranges under texture views kept for the texture pass ({ $dropped } dropped);                      { $slots } slots of placed textures held their bytes, { $uploaded } of them uploaded before the write ({ $value4 })                      (VICTORY_PAGE_WRITES: unset or guards opens the guarded blocks, 0 counts only, 1, slots, all)
log-gpu-hot-hot-ab-segment-frames-median-median-1 = hot-ab: segment { $value1 } ({ $value2 }) frames { $value3 } median { $median } ms p90 { $p90 } ms
log-gpu-hot-hot-ab-segment-starts-frame = hot-ab: segment { $value1 } starts: { $value2 } (frame { $value3 })
log-gpu-indirect-argument-clamp-no-compiler-took-it = argument clamp: no compiler took it
log-gpu-indirect-argument-clamps-made-early = argument clamps made early
log-gpu-indirect-no-argument-clamp-indirect-execution-dropped = no argument clamp: indirect execution dropped
log-gpu-indirect-no-batched-argument-clamp-records-are-clamped = no batched argument clamp: records are clamped one at a time
log-gpu-inplace-in-place-probe-line = in place probe: { $line }
log-gpu-inplace-in-place-probe-took-0-ms = in place probe: took { $value1 } ms
log-gpu-inplace-no-view-of-the-title-s-pages = no view of the title's pages beside its own
log-gpu-inplace-title-memory-in-place-windows-mb-title = title memory in place: { $value1 } windows { $value2 } MB, { $value3 } title buffers { $value4 } MB (no copy, no refresh, no copy-back); turned down: { $value5 } view memory or not private memory committed whole, { $value6 } refused by the host, { $value7 } over VICTORY_INPLACE_MB; { $value8 } let go because their memory changed
log-gpu-inplace-title-memory-not-opened-in-place-a = title memory not opened in place: a copy instead
log-gpu-known-title-pipelines-known-from-earlier-runs = title pipelines known from earlier runs
log-gpu-known-title-pipelines-not-written-down = title pipelines not written down
log-gpu-known-title-pipelines-written-down = title pipelines written down
log-gpu-land-blocks-landed-in-beside-the-guards-per = blocks landed in beside the guards per frame: { $value1 }, { $value2 } of them held by the copy they were landed through, which takes them no more (VICTORY_LAND_TAKEN={ $value3 })
log-gpu-land-landed-per-frame-0-pieces-0-with = landed per frame: { $value1 } pieces, { $value2 } with a new byte; of their { $value3 } pages of 4 KiB { $value4 } with a new byte ({ $value5 } MB), { $value6 } MB in blocks of 32 bytes with one, { $value7 } MB put as dwords; { $value8 } pieces through a view of ours (VICTORY_LAND_BESIDE={ $value9 }), { $value10 } through the title's; { $value11 } pages not there; asked for twice in a landing { $value12 } MB; held already by an earlier fetch { $value13 } pieces { $value14 } MB (VICTORY_LAND_SKIP={ $value15 })
log-gpu-land-landing-per-frame-victory-land-threads-which = landing per frame (VICTORY_LAND={ $value1 }, { $value2 } threads): which pieces to fetch { $value3 } ms, then the fetches (the relay's line); looking through copies in the PC's memory { $value4 } ms beside them and { $value5 } ms more; merging what was fetched { $value6 } ms ({ $value7 } ms on all threads, { $value8 } jobs), merging the others { $value9 } ms ({ $value10 } on all threads); of the threads' time { $value11 } ms waiting for the title's bytes going in, { $value12 } ms opening or noting guards; then ranges done with { $value13 } ms, read-backs and lists { $value14 }, the title told { $value15 }, the rest { $value16 }
log-gpu-lazy-copies-in-the-card-s-memory-this = copies in the card's memory this large are compared only where written lately, before a send, and in a sweep (VICTORY_LAZY_COMPARE_MB)
log-gpu-lazy-flights-writes-to-big-card-copies-count = flights' writes to big card copies count only where written lately (VICTORY_LAZY_NARROW)
log-gpu-lazy-lazy-compares-in-the-last-5-s = lazy compares in the last 5 s (VICTORY_LAZY_COMPARE_MB): pieces compared as written lately, before a send, in the sweep; left out; found written; written lately now
log-gpu-leave-pieces-left-on-the-card-per-frame = pieces left on the card per frame (VICTORY_LAND_LEAVE): { $value1 }, { $value2 } MB not fetched or landed
log-gpu-leave-victory-land-leave-list-not-read-nothing = VICTORY_LAND_LEAVE: list not read, nothing left on the card: { $e }
log-gpu-leave-victory-land-leave-ranges-1-mb-of = VICTORY_LAND_LEAVE: { $value1 } ranges, { $value2 } MB of title memory left on the card
log-gpu-lib-the-world-the-first-frame-of-500 = the world: the first frame of 500 draws or more
log-gpu-library-a-copy-of-the-host-pipeline-library = a copy of the host pipeline library was refused: fewer shards
log-gpu-library-host-pipeline-library-loaded = host pipeline library loaded
log-gpu-library-host-pipeline-library-not-rebuilt-saved-whole = host pipeline library not rebuilt; saved whole
log-gpu-library-host-pipeline-library-not-rebuilt-this-run = host pipeline library not rebuilt: this run used too few pipelines
log-gpu-library-host-pipeline-library-not-saved = host pipeline library not saved
log-gpu-library-host-pipeline-library-not-saved-this-time = host pipeline library not saved this time: another run is saving it
log-gpu-library-host-pipeline-library-not-serialised = host pipeline library not serialised
log-gpu-library-host-pipeline-library-rebuilt-with-the-pipelines = host pipeline library rebuilt with the pipelines this run used (VICTORY_LIBRARY_KEEP_MB=0: never)
log-gpu-library-host-pipeline-library-rejected-starting-an-empty = host pipeline library rejected; starting an empty one
log-gpu-library-host-pipeline-library-saved = host pipeline library saved
log-gpu-library-host-pipeline-library-shard-loads = host pipeline library shard loads
log-gpu-library-host-pipeline-library-shards-made-victory-library = host pipeline library shards made (VICTORY_LIBRARY_SHARDS)
log-gpu-library-no-host-pipeline-library-pipelines-are-not = no host pipeline library: pipelines are not kept
log-gpu-library-no-host-pipeline-library-yet-starting-an = no host pipeline library yet; starting an empty one
log-gpu-library-pipeline-library-slow-load = pipeline library: slow load
log-gpu-library-the-host-pipeline-library-saved-last-could = the host pipeline library saved last could not take the old one's place
log-gpu-library-title-pipelines-to-start-early = title pipelines to start early
log-gpu-list-a-clear-of-a-buffer-s-unordered = a clear of a buffer's unordered access view: not done
log-gpu-list-a-clear-of-an-unordered-access-view = a clear of an unordered access view not recorded here: not done
log-gpu-list-a-clear-the-host-never-did = a clear the host never did
log-gpu-list-a-copy-between-two-title-textures-that = a copy between two title textures that share one host texture is left out: the first one
log-gpu-list-a-list-is-cut-at-a-wait = a list is cut at a wait for a memory value
log-gpu-list-a-list-named-twice-by-a-submission = a list named twice by a submission that waits for memory values runs once
log-gpu-list-a-list-s-put-pointer-or-limit = a list's put pointer or limit is not zero
log-gpu-list-a-list-waits-for-a-memory-value = a list waits for a memory value
log-gpu-list-a-pipeline-sync = a pipeline sync
log-gpu-list-a-sample-mask-that-leaves-samples-out = a sample mask that leaves samples out: masked draws discard those pixels
log-gpu-list-a-slow-texture-copy = a slow texture copy
log-gpu-list-a-texture-to-buffer-copy-a-read = a texture to buffer copy (a read back)
log-gpu-list-clears-of-unordered-access-views-no-heap = clears of unordered access views: no heap for their views
log-gpu-list-command-list = command list
log-gpu-list-console-command-list = console command list
log-gpu-list-copy-between-a-stand-in-target-and = copy between a stand-in target and title-format texels skipped
log-gpu-list-copy-outside-its-buffer = copy outside its buffer
log-gpu-list-indirect-execution-dropped-first-time-for-this = indirect execution dropped (first time for this signature)
log-gpu-list-indirect-mesh-dispatches-dropped = indirect mesh dispatches dropped
log-gpu-list-no-host-command-list = no host command list
log-gpu-list-no-host-list-for-the-part-after = no host list for the part after a wait: the wait moves to the part's start
log-gpu-list-rssetshadingrate-a-shading-rate-the-host-does = RSSetShadingRate: a shading rate the host does not apply
log-gpu-list-setpixelshaderdepthforcezorderx-a-depth-order-the-host-does = SetPixelShaderDepthForceZOrderX: a depth order the host does not apply
log-gpu-loose-trace-container-pso-creation = container PSO creation
log-gpu-loose-trace-container-pso-first-bind = container PSO first bind
log-gpu-loose-trace-loose-pso-identity-trace-enabled-records-per = loose PSO identity trace enabled (records per method)
log-gpu-loose-trace-loose-pso-rejected = loose PSO rejected
log-gpu-loose-trace-loose-pso-trace-coverage = loose PSO trace coverage
log-gpu-make-a-frame-held-past-victory-held-frame = a frame held past VICTORY_HELD_FRAME_MS: its draws do not wait for pipelines until the next present
log-gpu-make-a-pass-over-the-screen-dropped-after = a pass over the screen dropped after its wait is drawn
log-gpu-make-a-pass-over-the-screen-ran-out = a pass over the screen ran out its wait: later frames draw without it until it is made (VICTORY_SCREEN_WAIT_ONCE)
log-gpu-make-a-pass-over-the-screen-was-waited = a pass over the screen was waited for (VICTORY_SCREEN_WAIT_MS=0: dropped past half a second a frame)
log-gpu-make-compute-pipelines-this-frame-waited-its-most = compute pipelines: this frame waited its most for them; the rest are made by the workers
log-gpu-make-draws-dropped-for-pipelines-not-made-yet = draws dropped for pipelines not made yet
log-gpu-make-host-pipeline-build-panicked = host pipeline build panicked
log-gpu-make-host-pipeline-not-made-the-pc-is = host pipeline not made: the PC is short of memory (memory guard); it is tried again { $RETRY_AFTER_MS } ms later, its draws are dropped until then
log-gpu-make-host-pipeline-wait-budget-per-frame = host pipeline wait budget per frame
log-gpu-make-host-pipelines-all-made = host pipelines all made
log-gpu-make-no-pipeline-library-saver = no pipeline library saver
log-gpu-make-no-pipeline-worker = no pipeline worker
log-gpu-make-opt-in-ray-tracing-compute-pass-skipping = opt-in ray-tracing compute pass skipping enabled while BVH builder is off
log-gpu-make-pipeline-library-also-saved-on-a-timer = pipeline library also saved on a timer
log-gpu-make-pipeline-waits-stop-once-a-frame-is = pipeline waits stop once a frame is held this long
log-gpu-make-pipeline-workers = pipeline workers
log-gpu-make-skinned-pipelines-waited-for-as-passes-over = skinned pipelines, waited for as passes over the screen (VICTORY_CHARACTER_WAIT)
log-gpu-make-the-early-list-s-pipelines-started-from = the early list's pipelines started from the book (VICTORY_PIPELINE_PREFETCH=0: not)
log-gpu-make-workers-for-compute-pipelines-no-draw-asked = workers for compute pipelines no draw asked for (VICTORY_COMPUTE_KEEP)
log-gpu-memguard-memory-guard-a-compile-is-put-off = memory guard: a compile is put off (it is made again later; the process goes on)
log-gpu-memguard-memory-guard-a-driver-compile-starts-one = memory guard: a driver compile starts one at a time while free physical memory is under the first floor, and is put off while it would leave commit under the second (VICTORY_MEMORY_FLOOR_MB, VICTORY_COMMIT_FLOOR_MB; 0 turns a check off)
log-gpu-memory-bvh-trace-text = bvh trace: { $text }
log-gpu-memory-submissions-that-ask-for-structures-sizes-waited = submissions that ask for structures' sizes, waited for
log-gpu-memory-title-memory-by-address-a-shader-reads = title memory by address: a shader reads or writes through raw addresses
log-gpu-memory-title-memory-by-address-no-more-pages = title memory by address: no more pages are taken; others read zeros
log-gpu-memory-title-memory-by-address-no-number-left = title memory by address: no number left for another copy; its pages read zeros
log-gpu-memory-title-memory-by-address-no-other-arena = title memory by address: no other arena ({ $value1 }); none tried again this frame
log-gpu-memory-title-memory-by-address-shaders-touched-pages = title memory by address: shaders touched pages that had no copy (those accesses read 0 or were dropped); those that are the title's are there now
log-gpu-memory-title-memory-by-address-the-arenas-are = title memory by address: the arenas are written out
log-gpu-memory-title-memory-by-address-the-structure-builder = title memory by address: the structure builder may store in a title buffer
log-gpu-memprobe-memory-probe-at-0-s-victory-mem = memory probe at { $value1 } s (VICTORY_MEM_PROBE): shared with the card read { $sr } GB/s, write { $sw } GB/s, { $sf } faults; plain read { $pr } GB/s, write { $pw } GB/s, { $pf } faults; the process took { $value2 } page faults since the last probe; on CPU { $cpu }
log-gpu-memprobe-victory-mem-probe-no-shared-buffer = VICTORY_MEM_PROBE: no shared buffer
log-gpu-menu-first-start-of-this-victory-exe-warmed = first start of this victory.exe: warmed up; the game starts again
log-gpu-menu-first-start-the-warmed-mark-could-not = first start: the warmed mark could not be written; the game goes on, no restart
log-gpu-menu-settings-menu-not-saved = settings menu: not saved
log-gpu-menu-settings-menu-restart-failed = settings menu: restart failed
log-gpu-menu-settings-menu-restarting = settings menu: restarting
log-gpu-menu-settings-menu-save-exported = settings menu: save exported
log-gpu-menu-settings-menu-save-import-not-staged = settings menu: save import not staged
log-gpu-menu-settings-menu-save-import-staged-put-in = settings menu: save import staged; put in place at the next start
log-gpu-menu-settings-menu-save-not-exported = settings menu: save not exported
log-gpu-menu-settings-menu-saved = settings menu: saved
log-gpu-menu-settings-menu-saved-closing-game = settings menu: saved, closing the game
log-gpu-merge-bases-of-merged-copies = bases of merged copies
log-gpu-merge-indirect-executions-per-frame-all-0-joins = indirect executions per frame: { $all }, { $joins } could join the one before them in one execution (VICTORY_INDIRECT_MERGE=1 joins them: now { $value1 }), { $joined } joined; of the others { $first } first on their list, { $between } after a title call that records, { $counted } with a count buffer or more records (theirs or the one's before), { $alone } kept alone, { $differs } of another kind or pipeline, { $clamped } clamped by a pass of their own, { $rebound } after the title changed their binding, { $constants } after it changed root constants only, { $unsettled } after a binding that changed the list, { $apart } with their record apart
log-gpu-mesh-rest-mesh-pipelines-are-unbound-before-other-work = mesh pipelines are unbound before other work (VICTORY_MESH_REST)
log-gpu-mesh-rest-mesh-pipelines-per-frame-victory-mesh-rest = mesh pipelines per frame (VICTORY_MESH_REST={ $value1 }): { $mesh } bound, { $rests } rest pipelines bound in their place before other work ({ $draws } with a draw)
log-gpu-mesh-rest-no-rest-pipeline-mesh-pipelines-stay-bound = no rest pipeline: mesh pipelines stay bound
log-gpu-mirror-a-mirror-s-view-is-given-the = a mirror's view is given the light around (VICTORY_MIRROR_AMBIENT)
log-gpu-mirror-no-light-for-mirrors-views = no light for mirrors' views
log-gpu-mirror-no-pipeline-to-light-a-mirror-s = no pipeline to light a mirror's view of this format
log-gpu-object-method-not-implemented = method not implemented
log-gpu-object-named = named
log-gpu-object-unknown-interface = unknown interface
log-gpu-pairmiss-pair-exchanges-that-ran-out-total-this = pair exchanges that ran out: { $total } this frame, by program hash: { $value1 } (waves of console programs on a 32-lane card that waited their bound for the other half while it was still running; their groups left the program without storing more, so that output is missing for the frame, never stale; a program that stays in this line has halves that meet a different number of times: VICTORY_WAVE_PAIR_NOT=<hash> keeps it out of the form)
log-gpu-picked-a-buffer-is-written-through-views-picked = a buffer is written through views picked from the heap: { $start }+{ $len } (first seen at +{ $at }; VICTORY_PICKED_WRITES=1): declared with every submission that may write it from here on
log-gpu-picked-a-shader-stores-through-views-it-picks = a shader stores through views it picks from the heap (VICTORY_PICKED_WRITES=1)
log-gpu-picked-views-picked-from-the-heap-per-frame = views picked from the heap, per frame (VICTORY_PICKED_WRITES=1): { $declared } MB declared for them, { $looked } MB looked at in turn; unordered views of { $shown } buffers on the card, { $found } of them found written
log-gpu-pipeline-deserializecomputepipelinestatex-a-part-is-missing = DeserializeComputePipelineStateX: a part is missing
log-gpu-pipeline-deserializecomputepipelinestatex-the-program-does-not-read = DeserializeComputePipelineStateX: the program does not read
log-gpu-pipeline-first-bind = first bind
log-gpu-pipeline-getinformationx-the-console-shader-s-information-is = GetInformationX: the console shader's information is not known here
log-gpu-pipeline-pipeline-state = pipeline state
log-gpu-pipeline-pipeline-subobject-of-unknown-size-the-rest = pipeline subobject of unknown size; the rest is ignored
log-gpu-pipeline-shader-does-not-translate-its-pipelines-draws = shader does not translate; its pipelines' draws are dropped
log-gpu-pipeline-shader-translated = shader translated
log-gpu-pipeline-the-ray-tracing-structure-builder-rests-for = the ray-tracing structure builder rests for this frame and the next: its stages run all or none
log-gpu-pipeline-the-ray-tracing-structure-builder-runs-all = the ray-tracing structure builder runs: all of its programs have host pipelines
log-gpu-pipeline-the-ray-tracing-structure-builder-stays-off = the ray-tracing structure builder stays off: not all of its programs have a host pipeline, and its stages run all or none
log-gpu-pipeline-truncated-pipeline-subobject-the-rest-is-ignored = truncated pipeline subobject; the rest is ignored
log-gpu-pipeline-victory-skip-pipelines-expects-16-digit-shader = VICTORY_SKIP_PIPELINES expects 16-digit shader hashes
log-gpu-place-narrow-barriers-per-frame-victory-narrow-barriers = narrow barriers per frame (VICTORY_NARROW_BARRIERS mask={ $mask }): place { $value1 } narrowed; groups { $value2 } skipped, { $value3 } narrowed, { $value4 } global; legacy_buf { $value5 } skipped, { $value6 } narrowed, { $value7 } global; sync { $value8 } skipped, { $value9 } global
log-gpu-play-contents-of-first-count-bytes = contents of { $value1 } ({ $value2 }): first { $value3 } count { $value4 } bytes { $len }
log-gpu-play-copies-of-what-the-frame-changes = copies of what the frame changes
log-gpu-play-incomplete-replay-command-list = incomplete replay command list
log-gpu-play-recreating-non-resident-allocations-as-resident = recreating non-resident allocations as resident
log-gpu-play-replay-gpu-page-fault = replay GPU page fault
log-gpu-play-resource-not-made-e-r = resource { $value1 } not made: { $e }: { $r }
log-gpu-play-root-signature-id-not-made-bytes-e = root signature { $id } not made ({ $value1 } bytes): { $e }
log-gpu-play-the-adapter-recorded-on-is-not-here = the adapter recorded on ({ $value1 }) is not here: the default one is used
log-gpu-pool-a-block-of-buffers-is-not-resident = a block of buffers is not resident
log-gpu-pool-a-block-of-texture-memory-is-not = a block of texture memory is not resident
log-gpu-pool-no-block-of-buffers = no block of buffers
log-gpu-pool-no-block-of-texture-memory = no block of texture memory
log-gpu-pool-pool-a-texture-s-first-level-lies = pool: a texture's first level lies past its piece's start
log-gpu-pool-pool-the-card-reads-a-pooled-texture = POOL: the card reads a pooled texture's first level past the end of the piece it was placed in
log-gpu-pool-textures-cut-from-blocks-made-while-lists = textures cut from blocks made while lists ran that still run: { $n }
log-gpu-popwatch-pop-watch-frame-at-2-s-blips = pop watch: frame { $value1 } at { $value2 } s: { $blips } blips, { $steps } steps, lone blocks { $lone }; in the two frames before it [made null for another texture, kept, neutral, stale] { $since }
log-gpu-popwatch-pop-watch-since-the-start-a-b = pop watch, since the start, A/B VICTORY_KEEP_SHOWN { $value1 } VICTORY_UPLOAD_AHEAD { $value2 }: { $value3 } frames, blips in { $value4 } of them ({ $value5 } blocks of 16x16), { $value6 } frames whose picture stood still with { $value7 } blocks stepped, lone blocks in { $value8 } frames ({ $value9 } blocks)
log-gpu-port-cbv-renderer-port-5-victory-port-cbv-1 = renderer port 5 (VICTORY_PORT_CBV=1) per frame: { $value1 } tables' constant buffers read by the card in place ({ $value2 } KB not copied, no step at submission); copied as before: { $value3 } not in place, { $value4 } not on 16 bytes; { $value5 } title slots' constant buffers with a raw twin
log-gpu-port-renderer-port-1-a-stretch-of-the = renderer port 1: a stretch of the title's graphics memory opened as a host heap through a view of ours
log-gpu-port-renderer-port-1-title-memory-in-place = renderer port 1: title memory in place, read and written by the card where the title has it
log-gpu-port-renderer-port-1-title-memory-not-in = renderer port 1: title memory not in place, a copy as before
log-gpu-port-renderer-port-1-victory-port-constants-1 = renderer port 1 (VICTORY_PORT_CONSTANTS=1): { $value1 } regions of the title's graphics memory in place ({ $value2 } MB), { $value3 } title buffers and windows placed in them (no host copy, nothing sent up or fetched back for them); per frame on the CPU: { $value4 } fills read out of them ({ $value5 } KB), { $value6 } buffer copies touching them ({ $value7 } KB); since the start refused: { $value8 } not one stretch of a section, { $value9 } not committed, { $value10 } by the host, { $value11 } no buffer; { $value12 } regions forgotten (other pages mapped there)
log-gpu-query-query-heap = query heap
log-gpu-queue-a-black-frame-after-a-frame-that = a black frame after a frame that was not
log-gpu-queue-a-page-mapping-failed = a page mapping failed
log-gpu-queue-a-present-runs-what-queues-held-since = a present runs what queues held since the present before (their waits were not met)
log-gpu-queue-a-queue-is-told-to-wait-for = a queue is told to wait for a fence
log-gpu-queue-a-queue-still-held-a-submission-at = a queue still held a submission at a present: its fence was not reached
log-gpu-queue-a-queue-waits-for-a-fence-not = a queue waits for a fence not reached yet
log-gpu-queue-a-submission-is-given-to-its-queue = a submission is given to its queue part by part (its lists wait for memory values)
log-gpu-queue-a-submission-is-held-for-a-memory = a submission is held for a memory value
log-gpu-queue-a-wait-for-a-memory-value-was = a wait for a memory value was not met at a present: the queue runs on
log-gpu-queue-black-frame-frame-d = black frame { $frame }: { $d }
log-gpu-queue-command-lists-submitted-no-host-gpu-runs = command lists submitted; no host GPU runs them
log-gpu-queue-command-queue = command queue
log-gpu-queue-console-command-queue = console command queue
log-gpu-queue-frame-presented-since-the-last-line-draws = frame presented (since the last line: draws and dispatches, and those run on the host)
log-gpu-queue-frames-with-dropped-draws-are-held-after = frames with dropped draws are held after a whole one
log-gpu-queue-frames-with-dropped-draws-held = frames with dropped draws held
log-gpu-queue-frames-with-dropped-draws-held-to-the = frames with dropped draws held to the limit; shown again as they are
log-gpu-queue-levels-after-the-black-frame = levels after the black frame
log-gpu-queue-lists-of-a-submission-are-held-for = lists of a submission are held for a memory value
log-gpu-queue-pixel-programs-translated-so-far-whose-console = pixel programs translated so far whose console code tests depth before them: given the host's early test (VICTORY_EARLY_DEPTH=1), left with the late test (switch off), left with it as they write depth or stencil
log-gpu-queue-shaders-from-the-cache-and-translated-so = shaders from the cache and translated so far
log-gpu-queue-slow-page-mapping-copy = slow page-mapping copy
log-gpu-queue-the-title-makes-a-queue-all-run = the title makes a queue (all run on our one direct queue)
log-gpu-queue-the-title-resumes-a-queue = the title resumes a queue
log-gpu-queue-the-title-s-present-passes-another-number = the title's present passes another number of planes (only the first plane's first resource is shown)
log-gpu-queue-the-title-s-queues-per-frame-victory = the title's queues per frame (VICTORY_QUEUE_CENSUS=1): { $value1 }
log-gpu-queue-the-title-suspends-a-queue = the title suspends a queue
log-gpu-reads-landed-mib-never-touched-by-other-code = landed MiB never touched by other code since the start (VICTORY_LAND_READS=1): { $left } of { $all } pages watched ({ $value3 }%),          biggest (range, landed in again untouched/watched): { $value4 }; most watched of the touched: { $value5 }
log-gpu-record-a-hang-will-not-write-the-timeline = a hang will not write the timeline
log-gpu-record-frame-recorder-not-started = frame recorder not started
log-gpu-record-frame-recorder-on = frame recorder on
log-gpu-record-frame-recorder-what = frame recorder: { $what }
log-gpu-record-no-present-the-timeline-is-written-as = no present: the timeline is written as it stands
log-gpu-record-no-thread-to-write-the-timeline = no thread to write the timeline
log-gpu-record-the-timeline-begins-victory-timeline = the timeline begins (VICTORY_TIMELINE)
log-gpu-record-the-timeline-is-without-samples-of-the = the timeline is without samples of the title's threads
log-gpu-recycle-a-list-s-buffers-taken-again-instead = a list's buffers taken again instead of made (VICTORY_BUFFER_POOL=1)
log-gpu-refused-host-pipeline-failed-logged-once-per-key = host pipeline failed (logged once per key)
log-gpu-refused-host-pipeline-made-on-the-retry-without = host pipeline made on the retry without the pipeline library
log-gpu-refused-host-pipeline-refused-on-the-retry-too = host pipeline refused on the retry too
log-gpu-refused-host-shader-caps = host shader caps
log-gpu-refused-pipeline-failures-failed-host-pipelines-failed-untranslated = pipeline failures: { $failed } host pipelines failed ({ $value1 }), { $untranslated } shaders do not translate
log-gpu-report-the-timeline-could-not-be-written = the timeline could not be written
log-gpu-report-the-timeline-is-written = the timeline is written
log-gpu-residency-host-memory-pressure-cleared = host memory pressure cleared
log-gpu-residency-host-memory-pressure-limiting-texture-prefetch-and = host memory pressure: limiting texture prefetch and idle upload storage
log-gpu-residency-pagefiles-commit-can-grow-beyond-the-limit = pagefiles: commit can grow beyond the limit of the moment (VICTORY_COMMIT_GROWTH=0: not counted)
log-gpu-residency-small-shared-gpu-memory-budget-windows-and = small shared GPU memory budget: windows and sends go to card memory (VICTORY_WINDOWS_BAR_MB=0, VICTORY_SEND_BAR=0 to opt out)
log-gpu-resource-a-gpu-address-above-40-bits = a GPU address above 40 bits
log-gpu-resource-a-host-texture-is-not-resident = a host texture is not resident
log-gpu-resource-a-placed-texture-lies-where-a-texture = a placed texture lies where a texture the host writes does, and is not like it (width, height, format of each): { $pair }, levels { $value1 } and { $value2 }, layers { $value3 } and { $value4 }
log-gpu-resource-a-title-texture-was-released-while-a = a title texture was released while a list not yet reset names its host copy
log-gpu-resource-a-view-in-another-format-than-its = a view in another format than its typed host texture
log-gpu-resource-allocation-info = allocation info
log-gpu-resource-committed-resource = committed resource
log-gpu-resource-depth-texture-with-unordered-access-lazy-twin = depth texture with unordered access (lazy twin)
log-gpu-resource-hard-flush-f7-also-staged-texture-staging = hard flush (F7): also { $staged } texture staging buffers ({ $value1 } MB) let go and spare scratch chunks trimmed; working set given back: { $emptied }
log-gpu-resource-heap = heap
log-gpu-resource-host-format-casting = host format casting
log-gpu-resource-memory-for-the-title-from-our-allocator = memory for the title from our allocator (a heap or a descriptor heap)
log-gpu-resource-no-colour-twin-for-a-depth-texture = no colour twin for a depth texture
log-gpu-resource-no-footprint-for-this-resource = no footprint for this resource
log-gpu-resource-no-host-texture = no host texture
log-gpu-resource-no-size-for-this-resource = no size for this resource
log-gpu-resource-no-twin-for-a-depth-plane = no twin for a depth plane
log-gpu-resource-page-pool = page pool
log-gpu-resource-placed-resource-does-not-fit = placed resource does not fit
log-gpu-resource-placed-texture-from-a-view = placed texture from a view
log-gpu-resource-reclaimed-unmapped-idle-render-targets = reclaimed unmapped idle render targets
log-gpu-resource-resource-at-an-address = resource at an address
log-gpu-resource-room-for-textures-by-what-lies-free = room for textures by what lies free in texture blocks alone: the card's memory in use is at its budget (VICTORY_ROOM_REAL, on unless =0, says no room then)
log-gpu-resource-texture-flush-host-copies-let-go-mb = texture flush ({ $value1 }): { $value2 } host copies let go, { $value3 } MB: { $went } held by their texture alone ({ $value4 } MB), { $slot_went } shown by slots ({ $value5 } MB); the card used { $value6 } MB of a budget of { $value7 } MB before it
log-gpu-resource-the-host-does-not-render-to-this = the host does not render to this format: a stand-in is used
log-gpu-root-console-root-signature-flags-dropped = console root signature flags dropped
log-gpu-root-no-host-d3d12-dll-to-deserialize-root = no host d3d12.dll to deserialize root signatures
log-gpu-root-no-host-d3d12-dll-to-serialize-root = no host d3d12.dll to serialize root signatures
log-gpu-root-no-host-d3dcompiler-47-dll-to-make = no host d3dcompiler_47.dll to make blobs
log-gpu-root-root-signature = root signature
log-gpu-sampled-could-not-map-sampled-marks-readback-buffer = could not map sampled marks readback buffer
log-gpu-sampled-texture-slots-shaders-sample-are-marked-in = texture slots shaders sample are marked in VRAM DEFAULT heap (VICTORY_SAMPLED_MARKS=1)
log-gpu-samplers-a-root-signature-of-the-host-s = a root signature of the host's own was not read: its static samplers are not in the list
log-gpu-samplers-a-static-sampler-of-the-list-was = a static sampler of the list was refused
log-gpu-samplers-static-samplers-made-in-the-order-of = static samplers made in the order of the cache's list
log-gpu-samplers-the-list-of-static-samplers-could-not = the list of static samplers could not be opened; their order is this process's own
log-gpu-samplers-the-list-of-static-samplers-was-not = the list of static samplers was not written
log-gpu-save-share-save-import-could-not-be-applied = save import could not be applied
log-gpu-save-share-save-import-put-in-place-the-save = save import: put in place; the save it replaced was zipped first
log-gpu-screenshot-screenshot-not-saved = screenshot not saved
log-gpu-screenshot-screenshot-not-saved-the-frame-is-not = screenshot not saved: the frame is not 8- or 10-bit colour
log-gpu-screenshot-screenshot-not-saved-the-read-back-buffer = screenshot not saved: the read-back buffer did not map
log-gpu-screenshot-screenshot-saved = screenshot saved
log-gpu-send-the-pass-for-changed-words-is-made = the pass for changed words is made (VICTORY_SEND_PASS_AWAY)
log-gpu-shader-cache-lds-bounds-kept = LDS bounds kept
log-gpu-shader-cache-no-shader-cache = no shader cache
log-gpu-shader-cache-shader-cache-entry-carries-slot-sampled-while = shader cache entry carries SLOT_SAMPLED while VICTORY_SAMPLED_MARKS=0; translating again
log-gpu-shader-cache-shader-from-the-cache = shader from the cache
log-gpu-shader-cache-shader-translated-and-cached = shader translated and cached
log-gpu-shader-cache-shader-translated-cache-write-failed = shader translated, cache write failed
log-gpu-shader-cache-translations-at-once-on-the-pipeline-workers = translations at once on the pipeline workers
log-gpu-shader-cache-victory-early-depth-1-pixel-programs-whose = VICTORY_EARLY_DEPTH=1: pixel programs whose console code tests depth before them get the host's early depth-stencil test
log-gpu-shader-cache-victory-shader-loop-limit-translated-loops-stop = VICTORY_SHADER_LOOP_LIMIT: translated loops stop sooner
log-gpu-shadow-a-buffer-s-host-copy-is-in = a buffer's host copy is in the card's memory
log-gpu-shadow-a-host-copy-of-title-memory-is = a host copy of title memory is stale after its refresh, three times in a row:                                  the memory changed with nothing to tell of it (VICTORY_REFRESH_CHECK=1)
log-gpu-shadow-a-write-combined-buffer-s-host-copy = a write-combined buffer's host copy is in card memory the CPU maps
log-gpu-shadow-buffer-copied-to-the-host = buffer copied to the host
log-gpu-shadow-buffer-views-off-their-copy-s-elements = buffer views off their copy's elements (they were refused and read zeros; VICTORY_VIEW_BYTES=0 refuses them again): { $value1 } asked for per frame, { $value2 } new + { $value3 } recycled copies per frame, { $kept } kept ({ $quarantined } quarantined, { $value4 } MiB pooled)
log-gpu-shadow-card-buffer-limits = card buffer limits
log-gpu-shadow-card-room-for-windows = card room for windows
log-gpu-shadow-gpu-read-only-title-memory-noted-victory = GPU-read-only title memory noted (VICTORY_GPU_RO_SKIP={ $value1 })
log-gpu-shadow-large-buffer-copied-to-the-host = large buffer copied to the host
log-gpu-shadow-loose-memory-copied-to-the-host = loose memory copied to the host
log-gpu-shadow-memory-a-copy-found-not-write-watched = memory a copy found not write-watched (copied whole at every refresh)
log-gpu-shadow-no-card-copy-for-a-title-buffer = no card copy for a title buffer of { $value1 } KiB: the card has { $value2 } MB in use of a budget of { $value3 } MB and a copy is made up to { $value4 } MB; the copies made hold { $value5 } MB of at most { $value6 } MB; { $n } buffers turned down so far ({ $value8 } MB), frame { $value9 }
log-gpu-shadow-refreshes-of-copies-go-to-the-kept = refreshes of copies go to the kept threads several at a time (VICTORY_WIDE_CHUNK)
log-gpu-shadow-shader-uav-write-clipped-gpu-read-only = shader UAV write clipped GPU-read-only prefix/sub-range (VICTORY_GPU_RO_SKIP=0 disables)
log-gpu-shadow-shader-writes-looked-for-on-the-cpu = shader writes looked for on the CPU per frame: { $value1 } MB compared in { $value2 } ranges of windows outside buffers ({ $value3 } MB snapshotted), { $value4 } MB in { $value5 } ranges of title buffers' copies ({ $value6 } MB snapshotted), of them { $value7 } MB in copies of 1 MiB or more (VICTORY_CARD_BUFFERS_MIN_MB=1 would have the card look there)
log-gpu-shadow-the-thread-that-spreads-work-over-helpers = the thread that spreads work over helpers waits awake for the last of it (VICTORY_WAIT_SPIN)
log-gpu-shadow-threads-kept-for-refreshes-on-several-threads = threads kept for refreshes on several threads (VICTORY_WIDE_THREADS)
log-gpu-shadow-victory-gpu-ro-check-gpu-write-merged = VICTORY_GPU_RO_CHECK: GPU write merged into a GPU-read-only region
log-gpu-shadow-walls-trace-shader-written-card-buffers-merged = walls trace: shader-written card buffers merged into title memory in this frame
log-gpu-shadow-write-combined-title-memory-what-shaders-write = write-combined title memory: what shaders write in its copy is not copied back (VICTORY_WC_NO_BACK)
log-gpu-signature-command-signature = command signature
log-gpu-snap-frame-recorder-lists-are-recorded-from-now = frame recorder: lists are recorded from now on
log-gpu-snap-frame-recorder-n = frame recorder: { $n }
log-gpu-snap-frame-recorder-the-capture-failed-e = frame recorder: the capture failed: { $e }
log-gpu-snap-frame-recorder-the-frame-is-captured = frame recorder: the frame is captured
log-gpu-snap-frame-recorder-the-next-frame-is-captured = frame recorder: the next frame is captured
log-gpu-spans-a-gpu-timestamp-of-the-title = a GPU timestamp of the title
log-gpu-spans-a-viewport-of-the-title = a viewport of the title
log-gpu-spans-gpu-timestamps-the-title-asked-for-per = GPU timestamps the title asked for per frame: { $value1 }, in { $value2 } groups written at one time
log-gpu-spans-no-stamps-around-submissions = no stamps around submissions
log-gpu-spans-the-card-s-own-stamps-per-frame = the card's own stamps per frame: { $value1 } submissions, working inside their brackets { $value2 } ms, between brackets { $value3 } ms (includes unmeasured helpers and idle), the longest { $value4 } ms, { $value5 } samples skipped
log-gpu-stamps-the-timeline-is-without-the-card-s = the timeline is without the card's times
log-gpu-streamline-dlss-frame-generation-colour-without-the-interface = DLSS Frame Generation, colour without the interface, last ten lines: { $copies } copies in front of the title's interface composite, { $tagged } presents tagged with one, { $missing } presents with frame generation on had none; { $composites } interface composite draws into a presented texture ({ $again } after a copy in their list), { $others } draws of other pipelines into one
log-gpu-streamline-dlss-frame-generation-more-frames-asked-than = DLSS Frame Generation: more frames asked than this card generates
log-gpu-streamline-dlss-frame-generation-needs-the-line-of = DLSS Frame Generation needs the line of submissions (VICTORY_THIN=1 or VICTORY_ASYNC_SUBMIT=1): frame generation stays off
log-gpu-streamline-dlss-frame-generation-showed-one-frame-a = DLSS Frame Generation showed one frame a present that long with more asked (status 0): switched off to be asked on again
log-gpu-streamline-dlss-frame-generation-sldlssggetstate-after-the-present = DLSS Frame Generation: slDLSSGGetState after the present
log-gpu-streamline-dlss-frame-generation-status-changed-0-ok = DLSS Frame Generation status changed (0 ok, 1 output too small, 2 Reflex not seen, 4 HDR format, 8 constants invalid, 16 back buffer index not asked)
log-gpu-streamline-dlss-frame-generation-stays-off-the-device = DLSS Frame Generation stays off: the device hand-over to Streamline did not complete
log-gpu-streamline-dlss-frame-generation-still-showed-one-frame = DLSS Frame Generation still showed one frame a present after being switched again that many times in a row (the title's window without focus does so too): left as it is until it shows more again
log-gpu-streamline-dlss-frame-generation-switched = DLSS Frame Generation switched
log-gpu-streamline-dlss-frame-generation-this-pipeline-draws-into = DLSS Frame Generation: this pipeline draws into the texture the title presents (the scene's composite does; an interface drawn here before the interface composite would be in the colour without the interface)
log-gpu-streamline-dlss-frame-generation-time-per-frame-the = DLSS Frame Generation, time per frame: the presenting thread { $value1 } ms before the present call, { $value2 } ms in it (the longest { $value3 } ms), { $value4 } ms after it; of those { $value5 } ms in the latency markers and { $value6 } ms asking frame generation's state; an upscaling recorded in { $value7 } ms ({ $value8 } ms of it waiting for the lock it shares with the present); the copy of the colour without the interface recorded in { $value9 } ms
log-gpu-streamline-dlss-per-frame-2-upscalings-by-dlss = DLSS per frame: { $value1 } upscalings by DLSS, { $value2 } failed, { $value3 } left to the title's FidelityFX ({ $value4 } by DLSS so far){ $value5 }
log-gpu-streamline-dlss-streamline-recorded-an-upscaling-with-the = DLSS: Streamline recorded an upscaling with the card's memory past its budget (warning: out of VRAM, 39): DLSS goes on, and the frame-rate lines count them. Frame generation with fewer frames, or a smaller DLSS mode, leaves the card room
log-gpu-streamline-dlss-the-driver-refused-nearly-every-upscaling = DLSS: the driver refused nearly every upscaling, which leaves the picture black; DLSS and frame generation are off for this run and the game's own FSR upscales.              If the NVIDIA App has a DLSS override on for this game (Graphics > the program > DLSS Override), turn it off
log-gpu-streamline-dlss-the-title-s-upscaler-was-destroyed = DLSS: the title's upscaler was destroyed; DLSS let go of its resources
log-gpu-streamline-dlss-the-upscaling-was-not-recorded-why = DLSS: the upscaling was not recorded: { $why } (the output keeps what it had)
log-gpu-streamline-dlss-upscaling-recorded-in-place-of-the = DLSS: upscaling recorded in place of the title's FidelityFX
log-gpu-streamline-frame-generation-asked-from-the-settings-menu = frame generation: asked from the settings menu
log-gpu-streamline-fsr-3-frame-generation-stays-off-it = FSR 3 frame generation stays off: it needs DLSS for the upscaling, which is off, or this card or these files do not give; without it the title stops at the start
log-gpu-streamline-fsr-4-recorded-upscale-inputs = FSR 4: recorded upscale inputs
log-gpu-streamline-movie-plane-gate-notes-plane-uploads-noted = movie plane gate: { $notes } plane uploads noted ({ $bink } Bink signs), { $opened } Bink movies opened, { $closed } closed, { $value1 } still open; { $takes } presents held off, { $misses } presents not held off
log-gpu-streamline-series-s-no-dlaa-its-1920x1080-scene = Series S: no DLAA, its 1920x1080 scene stops the title during the boot screens (0x80000003 at +0x2219650); the scene stays at the title's own 1280x720
log-gpu-streamline-streamline-could-not-proxy-fidelityfx-s-dxgi = Streamline: could not proxy FidelityFX's DXGI factory
log-gpu-streamline-streamline-loaded-manual-hooking-no-downloads = Streamline loaded (manual hooking, no downloads)
log-gpu-streamline-streamline-name-has-no-version-code = Streamline: { $name } has no version: { $value1 } ({ $code })
log-gpu-streamline-streamline-name-is-not-supported-here-why = Streamline: { $name } is not supported here: { $why }
log-gpu-streamline-streamline-name-is-supported-on-this-gpu = Streamline: { $name } is supported on this GPU
log-gpu-streamline-streamline-name-loaded = Streamline: { $name } loaded
log-gpu-streamline-streamline-no-code = Streamline: no { $value1 } ({ $value2 }, { $code })
log-gpu-streamline-streamline-no-native-queue-behind-the-proxy = Streamline: no native queue behind the proxy: { $value1 } ({ $code })
log-gpu-streamline-streamline-no-queue-from-the-device-proxy = Streamline: no queue from the device proxy
log-gpu-streamline-streamline-our-swap-chain-is-streamline-s-2 = Streamline: our swap chain is Streamline's proxy of it (VICTORY_STREAMLINE_PRESENT=1): it sees every present
log-gpu-streamline-streamline-reflex-low-latency-needed-by-frame = Streamline: Reflex low latency (needed by frame generation, only while it is on)
log-gpu-streamline-streamline-slsetd3ddevice-failed-code-dlss-and-frame = Streamline: slSetD3DDevice failed: { $value1 } ({ $code }); DLSS and frame generation stay off
log-gpu-streamline-streamline-the-device-was-not-upgraded-code = Streamline: the device was not upgraded: { $value1 } ({ $code })
log-gpu-streamline-streamline-the-direct-queue-was-made-through = Streamline: the direct queue was made through the device proxy (frame generation)
log-gpu-streamline-streamline-the-dxgi-factory-was-not-upgraded = Streamline: the DXGI factory was not upgraded: { $value1 } ({ $code })
log-gpu-streamline-streamline-the-swap-chain-could-not-be = Streamline: the swap chain could not be made through the proxy; made as before, frame generation off
log-gpu-streamline-streamline-the-swap-chain-was-not-upgraded = Streamline: the swap chain was not upgraded: { $value1 } ({ $code }); presents stay unseen by Streamline
log-gpu-streamline-streamline-why-dlss-and-frame-generation-stay = Streamline: { $why }; DLSS and frame generation stay off, the title's own upscaling and our present run
log-gpu-streamline-version-frame-generation-on-presents-with-it = { $version } frame generation: { $on } presents with it on ({ $hudless } with the colour without the interface), { $off } off, { $failed } prepare dispatches failed
log-gpu-streamline-what-did-not-load = { $what }: did not load
log-gpu-streamline-what-loaded = { $what }: loaded
log-gpu-tdr-gpu-timeout-detection-tdrlevel-tdrdelay-tdrddidelay = GPU timeout detection (TdrLevel, TdrDelay, TdrDdiDelay)
log-gpu-texback-a-read-back-buffer-could-not-be = a read-back buffer could not be mapped
log-gpu-texback-a-texture-copied-back-could-not-be = a texture copied back could not be tiled
log-gpu-texback-skipping-texture-readbacks-whose-title-allocation-changed = skipping texture readbacks whose title allocation changed
log-gpu-texback-texture-readback-landed = texture readback landed
log-gpu-texback-texture-readback-landed-victory-texback-same-1 = texture readback landed (VICTORY_TEXBACK_SAME=1)
log-gpu-texback-textures-of-these-kinds-that-shaders-write = textures of these kinds that shaders write are copied back into title memory (VICTORY_TEXTURE_BACK)
log-gpu-texture-a-sampled-texture-s-memory-is-all = a sampled texture's memory is all zero (not streamed yet, or a failed BCPack read)
log-gpu-texture-a-view-over-a-texture-the-host = a view over a texture the host copied into takes its levels from it
log-gpu-texture-a-view-placed-in-the-memory-of = a view placed in the memory of a texture the host writes, in another format: read from that texture by a copy on the host
log-gpu-texture-hero-lead-a-placed-texture-view-lies = HERO LEAD: a placed texture view lies in the memory of a texture the host copied into: it is filled from title memory, which the copy never reached
log-gpu-texture-linear-planes-the-cpu-writes-uploads-left = linear planes the CPU writes: uploads left out as their memory had not changed (VICTORY_PLANE_SAME=0: all made)
log-gpu-texture-no-buffer-of-zeros = no buffer of zeros
log-gpu-texture-prelude-upload-left-out-the-host-wrote = prelude upload left out: the host wrote the texture after the list that samples it was recorded
log-gpu-texture-texture-contents-uploaded-from-title-memory = texture contents uploaded from title memory
log-gpu-texture-texture-not-detiled = texture not detiled
log-gpu-texture-upload-over-host-write-a-list-holds = UPLOAD OVER HOST WRITE: a list holds an upload of a texture from title memory and is submitted after another list wrote it on the host GPU
log-gpu-thin-a-thread-less-to-translate-lists = a thread less to translate lists
log-gpu-thin-list-calls-are-written-down-and-translated = list calls are written down and translated by threads of ours (VICTORY_THIN=1)
log-gpu-thin-list-calls-translated-by-threads-of-ours = list calls translated by threads of ours per frame (VICTORY_THIN): { $value1 } in { $value2 } ms (all threads), { $value3 } lists, { $value4 } pieces; left in the middle { $value5 }; bake draws translated at the call { $value6 } ({ $value7 } since the last line), the title waited { $value8 } ms a frame before them (VICTORY_THIN_BAKE={ $value9 }); repeated state calls left out { $value10 }
log-gpu-thin-translated-lists-word-for-word-as-one = translated lists word for word as one to three frames before, per frame (VICTORY_THIN_REPEAT): lists { $value1 } of { $value2 } ({ $value3 } ms of translation), same calls { $value4 }; calls { $value5 } of { $value6 }, indirect { $value7 } of { $value8 }, draws { $value9 } of { $value10 }; draws with the calls in front { $value11 } ({ $value12 } calls)
log-gpu-tiles-host-copies-of-title-textures-take-the = host copies of title textures take the card's memory level by level
log-gpu-tiles-no-heap-for-texture-levels-given-on = no heap for texture levels given on demand: those levels stay empty
log-gpu-tiles-textures-with-levels-on-demand-alive-made = textures with levels on demand: { $value1 } alive ({ $value2 } made so far), { $value3 } MB of the card given to { $value4 } levels in all, { $value5 } MB of the card not allocated for levels the title does not hold ({ $value6 } MB if every level had memory); the pool's heaps { $value7 } MB ({ $value8 } given back to the card so far); since the line before: { $calls } calls of UpdateTileMappings in { $micros } microseconds; in all { $value11 } calls, { $value12 } microseconds; { $value13 } uploads left a held level without memory (no room on the card, or no heap), { $value14 } uploads were recorded again for one
log-gpu-titlewrite-a-write-of-the-title-s-that = a write of the title's that mostly changes nothing, noted
log-gpu-traffic-bytes-of-host-copies-over-the-bus = bytes of host copies over the bus per frame: { $value1 } MB up ({ $value2 } of copies nothing was fetched from), { $value3 } MB fetched ({ $value4 } of copies nothing was sent up to), { $value5 } copies; the most:
log-gpu-traffic-landings-in-title-memory-looked-at-by = landings in title memory looked at by refreshes per frame (VICTORY_LAND_ECHO=0: sent up): { $value1 } MB held already and left, { $value2 } MB the title's too
log-gpu-traffic-start-x-len-x-2-mb-up = { "\u0020\u0020" }{ $start }+{ $len }: { $value1 } MB up in { $value2 } different pieces, { $value3 } MB fetched in { $value4 }, { $both } of them both ways
log-gpu-two-queues-submissions-are-planned-for-a-compute-queue = submissions are planned for a compute queue beside the direct queue (VICTORY_ASYNC_QUEUE=plan); everything runs as before
log-gpu-two-queues-victory-async-queue-1-the-title-s = VICTORY_ASYNC_QUEUE=1: the title's compute work on a host compute queue is not built (its lists are recorded as direct lists); planned only, as with VICTORY_ASYNC_QUEUE=plan, and everything runs on the direct queue
log-gpu-upcheck-up-copy-check-a-copy-out-of = up-copy check, a copy out of place: { $n } times { $len } bytes from { $src } to { $dst }: { $what } ({ $declared } bytes there)
log-gpu-upcheck-up-copy-check-at-rest-copies-mb = up-copy check at rest: { $value1 } copies, { $value2 } MB; { $words } words in { $value3 } pieces of them differ from the CPU's side
log-gpu-upcheck-up-copy-check-at-rest-start-x = up-copy check at rest: { $start }+{ $len }: { $words } words in { $pieces } pieces are not the CPU side's: { $value1 }
log-gpu-upcheck-up-copy-check-copies-out-of-place = up-copy check, copies out of place: { $n } ({ $bytes } bytes): { $what }
log-gpu-upcheck-up-copy-check-n-refreshes-of-r = up-copy check: { $n } refreshes of { $r }+{ $rn } read title memory that flights in the air may write through              { $w }+{ $wn } (the last at { $a }..{ $b })
log-gpu-upcheck-up-copy-check-older-values-sent-up = up-copy check: older values sent up to { $start }+{ $len }: { $value1 } words in { $value2 } pieces: { $value3 }
log-gpu-upcheck-up-copy-check-pieces-kb-sent-up = up-copy check: { $value1 } pieces ({ $value2 } KB) sent up again in { $value3 } buffers; { $value4 } of them put an older value over { $value5 } words the card had written
log-gpu-upcheck-up-copy-check-the-look-at-rest = up-copy check: the look at rest could not be made
log-gpu-upcheck-up-copy-check-the-look-at-rest-2 = up-copy check: the look at rest is done
log-gpu-upload-address-space-for-memory-shaders-read-by = address space for memory shaders read by address, reserved at the start
log-gpu-upload-an-upload-from-the-process-heap-instead = an upload from the process heap instead: ray tracing may miss some of it
log-gpu-upload-low-memory-reserved-early-victory-low-early = low memory reserved early (VICTORY_LOW_EARLY_MB)
log-gpu-upload-memory-for-lists-uploads-where-shaders-reach = memory for lists' uploads, where shaders reach it by address
log-gpu-upload-no-room-left-below-2-37-for = no room left below 2^37 for memory shaders read by address; none looked for again for a second
log-gpu-upq-upload-copy-queue-unavailable-using-original-uploads = upload copy queue unavailable; using original uploads
log-gpu-upq-upload-queue-gpu-wait-failed-waiting-on = upload queue GPU wait failed; waiting on CPU
log-gpu-upq-upload-queue-preparation-failed-using-original-uploads = upload queue preparation failed; using original uploads
log-gpu-upq-victory-upload-queue-1-independent-buffer-copy = VICTORY_UPLOAD_QUEUE=1: independent buffer copy queue ready
log-gpu-upq-victory-upload-queue-at-mib-sent-1 = VICTORY_UPLOAD_QUEUE at { $value1 } MiB: { $sent } uploads/frame, { $value2 } MB/frame, { $fallback } fallbacks/frame
log-gpu-upq-victory-upload-queue-sent-1-uploads-frame = VICTORY_UPLOAD_QUEUE: { $sent } uploads/frame, { $value1 } MB/frame, { $fallback } fallbacks/frame
log-gpu-upscale-fallback-fallback-upscaling-bilinear-where-dlss-took-none = fallback upscaling (bilinear) where DLSS took none and the title's own cannot run
log-gpu-upscale-fallback-fallback-upscaling-the-pass-was-not-made = fallback upscaling: the pass was not made
log-gpu-watch-a-placeholder-of-the-title-s-was = a placeholder of the title's was filled with nobody telling (VICTORY_KNOWN_HOLES=0 asks every time)
log-gpu-watch-accesses-of-title-threads-that-waited-for = accesses of title threads that waited for a change of mapping
log-gpu-watch-the-host-does-not-tell-placeholders-memoryregioninformationex = the host does not tell placeholders (MemoryRegionInformationEx): the runtime's own reservations are taken instead
log-gpu-watch-title-memory-not-written = title memory not written
