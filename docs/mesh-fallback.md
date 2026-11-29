# Mesh programs without mesh shaders

The title draws most of its world with mesh programs. Cards without mesh
shaders (GTX 10 series and older, RX 5000 and older) refused every mesh
pipeline, so buildings, terrain, characters and vehicles were missing
(#1201). On those cards the mesh programs now run another way.

## How

- The mesh program is translated as a **compute shader** with the same
  thread group and code (`victory_shader::emit::translate_mesh_as_compute`).
  What the mesh shader would export goes into a buffer instead, one record
  per group: each vertex's outputs, then each primitive's three indices and
  its own outputs, a dword per channel. Every primitive of the group starts
  culled, as in the mesh shader. The record layout travels in the
  container's `PRIV` part (`MeshOutLayout`).
- A **vertex shader of ours** (`victory_shader::emit::mesh_fallback_vs`)
  draws the records: vertex `v` is corner `v % 3` of primitive slot `v / 3`.
  Its outputs are the pixel shader's inputs, register for register, so the
  title's pixel shader is used unchanged. A culled slot is a triangle
  without area.
- A mesh pipeline becomes a compute pipeline plus a graphics pipeline
  (`HostPipeline::fallback`). A mesh dispatch runs the compute half, bound
  with the mesh stage's root arguments, then draws `groups × 3 × primitive
  slots` vertices. Dispatches of more groups than the list's buffer holds
  (32 MiB) go in parts, each told its first group (`USER_MESH_FIRST_GROUP`).
- Indirect mesh dispatches are clamped as before, then a small pass turns
  every record into a dispatch and a draw
  (`crate::indirect::mesh_fallback_args`). By default the records run one
  after the other: both halves are bound once, then each record is the
  compute pipeline, a barrier, its indirect dispatch, a barrier, the
  graphics pipeline and its indirect draw. With `VICTORY_MESH_BATCH=1` the
  pass also gives every record its place in the buffer (a scan of the
  records' group counts) and all records run as one indirect dispatch call
  (each record sets `USER_MESH_RECORD_BASE`, where its groups write), one
  barrier and one indirect draw call; records past what the buffer holds
  are dropped.

## Switch

| `VICTORY_MESH_FALLBACK` | |
|---|---|
| unset | on when the card has no mesh shaders |
| `1` | always on (to compare with the mesh path on a card that has them) |
| `0` | off: mesh pipelines are refused on such cards, as before |

| `VICTORY_MESH_BATCH` | |
|---|---|
| unset | indirect mesh records one after the other |
| `1` | all records of an indirect mesh draw in one dispatch call and one draw call |

## Limits

- Slower than mesh shaders: every mesh draw is a dispatch, a barrier and a
  draw, and unused vertex and primitive slots are drawn as empty triangles.
- On Windows 10 the inbox Direct3D 12 refuses the shaders' root signatures;
  an app-local Agility SDK (`D3D12\D3D12Core.dll` beside the executable)
  lifts that (#1201).
- Ray-traced effects are a separate matter on these cards.
