### Replay and shader info command help

cli-replay-arg-folder = The folder given as VICTORY_RECORD (its last capture) or a capture.
cli-replay-arg-loops = How often the frame is run.
cli-replay-arg-no-restore = Do not put back, between runs, what a run changed.
cli-replay-arg-timing = Time each list (lists) or each command (detailed, with overhead).
cli-replay-arg-top = Pipelines listed with detailed timing.
cli-replay-arg-image = Where the picture goes (default: replay.png in the capture).
cli-replay-arg-compare = Run the frame unchanged first, and print both.
cli-replay-arg-no-barriers = Leave out unordered-access barriers.
cli-replay-arg-merge-barriers = Join barrier calls with no work between them.
cli-replay-arg-skip-clamps = Leave out the argument clamps: what they bound is kept from a first run.
cli-replay-arg-batch-clamps = The argument clamps in batches, as VICTORY_INDIRECT_BATCH does (2: a wait before every indirect dispatch).
cli-replay-arg-skip-hash-passes = Leave out the hash and compare passes over card buffers.
cli-replay-arg-buffers = Place buffers as recorded (as-recorded), in video memory (vram) or in system memory (sysmem).
cli-replay-arg-only-buffers = With --buffers, only the buffers all of these match: name=<text>, min=<bytes>, max=<bytes>, seen=<No, Cached, Combined>, id=<a>..<b>, or ! and one of those (may be given several times).
cli-replay-arg-one-submit = One ExecuteCommandLists for the whole frame.
cli-replay-arg-no-merge = Let copies of what the CPU wrote also overwrite what the card wrote in the replay (as the recorded commands say).
cli-replay-arg-wait-all = A full wait after every draw, dispatch, copy and clear.
cli-replay-arg-wait-lists = Each list sent on its own, and waited for.
cli-replay-arg-pace = Milliseconds to wait after sending each submission: the card stands idle between them, as it does while the title prepares the next.
cli-replay-arg-awake = Keep the card's clocks up meanwhile (VICTORY_CARD_AWAKE=1).
cli-replay-arg-breadcrumbs = The system's breadcrumbs after every command (VICTORY_D3D12_DRED=light).
cli-replay-arg-only = Run only these lists, by their place in the frame (3..7, or 5); of the others only barriers.
cli-replay-arg-skip-shader = Leave out what runs a pipeline whose name or DXIL hash has this in it (may be given several times).
cli-replay-arg-diverge = Find the commands that make identical runs differ: each list is run this often from the same memory.
cli-replay-arg-diverge-picture = Find where the picture's variants are decided: from each list on, the rest of the frame is run this often from the same memory.
cli-replay-arg-draws = Run each draw of one list (--lists) whose pipeline's name has this in it alone, --diverge times: how many outcomes it has.
cli-replay-arg-watch = Say which lists (with --lists: commands) change words of buffers: <resource>:<offset>:<bytes> (decimal resource ID, hexadecimal offset and byte count; repeatable).
cli-replay-arg-commands = With --diverge-picture and one list in --lists: its command range (0..900).
cli-replay-arg-step = With --diverge-picture and one list: how many commands to step at a time.
cli-replay-arg-lists = With --diverge, --diverge-picture or --pixel: only these lists (3..7).
cli-replay-arg-roots = With --diverge: the most commands named of one list.
cli-replay-arg-check-written = Name resources the frame changes that the replay does not put back.
cli-replay-arg-upcopies = Run the frame twice and say which words the copies of the CPU's sides of card buffers bring that the card holds another value of, and what shaders wrote that was not declared as written.
cli-replay-arg-slots = Name what the heap slots hold that a command's constants name: <list>:<command>.
cli-replay-arg-dump = Only write the DXIL of pipelines with this in their name to the capture's shaders folder.
cli-replay-arg-listing = Only write the frame's buffers and the commands of these lists (3..7).
cli-replay-arg-flow = Only write what the dispatches of these lists have bound (3..7).
cli-replay-arg-flow-draws = With --flow: draws too.
cli-replay-arg-flow-slots = With --flow: heap slots shown from each place named.
cli-replay-arg-images = Run the frame once and save textures as pictures in this folder, with what values they hold (see --texture, --until).
cli-replay-arg-texture = With --images: <resource>[.<subresource>] (repeatable); none: all that the frame's shaders write.
cli-replay-arg-least = With --images and no --texture: from this many texels on.
cli-replay-arg-width = With --images: the widest picture.
cli-replay-arg-raw = With --images: the values too.
cli-replay-arg-until = The last command that runs, <list>:<command>; after it only barriers.
cli-replay-arg-pixel = Say which commands change the pixel: <x>,<y> of the presented picture, or <resource>[.<subresource>]:<x>,<y> of a texture (repeatable). With --lists, only those are looked into.
cli-replay-arg-of = With --pixel: the size of the picture the points are of (1280x720), if it is another than the presented one's.
cli-replay-arg-depth = With --pixel: depth targets too.
cli-replay-arg-targets-only = With --pixel: leave out textures that shaders may write (unordered access).
cli-replay-arg-split = With --pixel: indirect calls whose draws are run one by one: <list>:<command> (repeatable).
cli-replay-arg-shaders = Take shaders from this folder where it has them (<hash>.dxil, by the hash the runtime names the title's shader by).
cli-replay-arg-shaders-b = With --compare: the folder the second run's shaders are from.
cli-replay-arg-retranslate = Only translate the capture's shaders, into this folder (for --shaders), with the translator's settings of this run. Containers are looked up in containers beside the capture, and first collected there from the title's files.
cli-replay-arg-view-limit = With --retranslate: the view heap’s null slot in the capture (0: no limit).
cli-replay-arg-raw-views = With --retranslate: where raw twins of views start in the capture (0: none).
cli-replay-arg-debug-layer = Use the D3D12 debug layer (slow).
cli-shader-info-arg-paths = Files or folders to scan for shader containers.

### Replay CLI errors and progress

replay-invalid-range = { $argument } { $value }: expected a list or range (3..7)
replay-invalid-command = { $argument } { $value }: expected <list>:<command>
replay-invalid-texture = --texture { $value }: expected <resource>[.<subresource>]
replay-invalid-of = --of { $value }: expected <width>x<height> (e.g. 1280x720)
replay-invalid-pixel = --pixel { $value }: expected <x>,<y> or <resource>[.<subresource>]:<x>,<y>
replay-invalid-watch = --watch { $value }: expected <resource>:<offset>:<bytes>
replay-lookup-containers = { $missing } of { $total } containers are looked for in the title's files
replay-missing-containers = { $count } containers not found
replay-translation-summary = { $done } of { $total } shaders translated, { $seconds } s

### Shader info output

shader-info-skipping-large = skipping large file { $path }
shader-info-corrupt-record = corrupt record { $record }
shader-info-stage-io = { $stage } stage I/O: { $io }
shader-info-native = native { $stages }
shader-info-native-error = native: { $error }
shader-info-program = { $kind } { $model } bitcode { $bytes } B, xdat { $xdat }, xbop { $xbop }
shader-info-no-dxil = no parsable DXIL program
shader-info-summary = containers found       { $count } (in { $files } files)
shader-info-with-dxil = with DXIL part       { $count }
shader-info-with-bitcode = with LLVM bitcode    { $count }
shader-info-standard-layout = PC-standard layout   { $count }
shader-info-xdat-prefix = XDAT prefix          { $count }
shader-info-xbop-trailer = xbop trailer         { $count }
shader-info-with-native = with native code     { $count }
shader-info-native-unreadable = native unreadable    { $count }: { $error }
shader-info-decoded = decoded programs     { $count } ({ $instructions } instructions)
shader-info-decode-failed = decode failed        { $count }: { $error }
shader-info-unknown-opcode = opcode not in table  { $opcode } x{ $count }
shader-info-none-found = (none found: shaders may sit in compressed or encrypted archives)
