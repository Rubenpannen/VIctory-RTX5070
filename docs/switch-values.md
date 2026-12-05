# Switch values: this repo's last tree against Darner

For each of the 441 switches both trees read, the value a run gets. This repo's tree is the one
at the `before-darner` tag, where the names began `VICTORY_`; Darner is at `75441c1b5`. A run's
value is the launcher's where the launcher sets one, else the default. An empty launcher cell
means the launcher leaves the switch alone.

Made by a script from four tables, not from the code: this repo's `SWITCHES.md` (default) and
`scripts\play.ps1` (what it sets in every run; what `-RayTracing`, `-Dlss`, `-FrameGen` and `-Display` add is left out), Darner's README table
"Every DARNER_ setting" (default) and `SETTINGS` in `apps/darner/src/play.rs`. A `?` means the
tree's table has no row for the switch, so its default is in the code only. Darner's README is
known to be wrong on some defaults (`SHADER_OPT`, `MESH_LINK`), and the same name can have
another meaning in the other tree: a row here says where to look, not what is true.

## Runs differ (82)

| Switch | Here: default | Here: `play.ps1` | Darner: default | Darner: `darner play` |
|---|---|---|---|---|
| `DARNER_ALLOCATOR_TRIM` | off |  | 1 (on) in darner.exe, off otherwise | 1 |
| `DARNER_AMBIENT_AIR` | the title's own | 1.5 | 1 in darner.exe, no cap otherwise | 1 |
| `DARNER_AMBIENT_SHADE` | strength 1.0, radius 0.6 m |  | 1,0.6 |  |
| `DARNER_ASK_HOLD_ALL` | on |  | off (not set: each asking holds only its own pages) |  |
| `DARNER_ASYNC_SUBMIT` | on |  | off (not set) |  |
| `DARNER_BAKE_TEXTURES_MS` | 1500 ms |  | 0 (with DARNER_BAKE_SOURCES on); 1500 with it off |  |
| `DARNER_BUDGET_PACK` | off |  | 1 (on) in darner.exe, off otherwise | 1 |
| `DARNER_BUFFER_POOL` | off |  | on with 24 GB of RAM or more, off below |  |
| `DARNER_BURY_LAG` | 16 on a PC with limited RAM, else 64 |  | 64 (16 on PCs with 32 GB of RAM or less) |  |
| `DARNER_CACHE_CORES` | on |  | off (not set) |  |
| `DARNER_CACHE_DIR` | the config file's value, else the default cache folder |  | %LOCALAPPDATA%\darner\cache (or the cache folder under DARNER_HOME) |  |
| `DARNER_CARD_ALL` | off |  | 1 (on) in darner.exe, off otherwise | 1 |
| `DARNER_CARD_AWAKE` | the job runs, except while Reflex is on |  | off (not set) |  |
| `DARNER_CARD_BATCH` | off |  | on (not set) |  |
| `DARNER_CARD_BUFFERS_MB` | chosen from the adapter's VRAM budget |  | by the card's memory: 18% of it (512-2048 MB) up to 12 GB, 2048 MB on 16 GB cards, a quarter (at most 8192 MB) on 20 GB and more |  |
| `DARNER_CARD_BUFFERS_MIN_MB` | chosen from the adapter's VRAM budget |  | 0.5 MB on cards up to 12 GB, 1 MB above (DARNER_CARD_BUFFERS_MIN_KB, 64 KB in darner.exe, overrides it) |  |
| `DARNER_CARD_WINDOWS_MB` | 0 (none) |  | by the card's memory: 5120 MB at 20 GB and more, 2560 MB above 12 GB, 9% (at most 1024 MB) from 8 GB, none below |  |
| `DARNER_COMPOSER_ASIDE` | on with `VICTORY_FRAMEGEN=1`, else off |  | off (not set) |  |
| `DARNER_CONFIG` | ./victory.toml |  | darner.toml |  |
| `DARNER_COPY_OVER_TITLE` | default handling (zeros where the copy wrote nothing) |  | zeros (not set) |  |
| `DARNER_D3D12_BACKGROUND` | left on |  | on (not set: Windows decides) |  |
| `DARNER_DATA_DIR` | the config file's value, else the default data folder |  | %LOCALAPPDATA%\darner\data (or DARNER_HOME\data) |  |
| `DARNER_DLSS` | off |  | 1 (on) in darner.exe when NVIDIA's DLSS files are present and the DLSS row is not OFF; off otherwise |  |
| `DARNER_DSTORAGE_IO` | the built-in default |  | handles |  |
| `DARNER_DSTORAGE_PRIORITY` | 0 (normal) |  | -1 (below normal) |  |
| `DARNER_DSTORAGE_STAGING_MB` | 0 (what the title asks for) |  | 256 MB |  |
| `DARNER_DSTORAGE_WORKERS` | one per logical processor |  | the processors the frame's threads do not use |  |
| `DARNER_DYNAMIC_SLOTS` | 393216 on a capped heap (262144: as before); four times 262144 elsewhere |  | 393,216 on NVIDIA (at most 524,288) |  |
| `DARNER_FAST_CORES` | 2 |  | 1 |  |
| `DARNER_FRAMEGEN_X` | 2 |  | not set (frame generation off); 2 when frame generation is on without it |  |
| `DARNER_FULLSCREEN_RES` | the main screen's size |  | the screen's size |  |
| `DARNER_GAME_DIR` | from victory.toml |  | not set |  |
| `DARNER_GUARD_REST` | 3000 |  | 3000 microseconds |  |
| `DARNER_HDR_CLAMP` | off |  | on (not set) |  |
| `DARNER_INDIRECT_REST` | on |  | off (not set) |  |
| `DARNER_KEEP_SHOWN` | 1 |  | checked | 2 |
| `DARNER_LAND_BEFORE_REMAP` | off |  | 1 (on) |  |
| `DARNER_LAND_THREADS` | cores / 4, between 1 and 4 |  | a quarter of the CPU's threads, 1 to 4 |  |
| `DARNER_LDS_BOUNDS` | off |  | on (not set) |  |
| `DARNER_LDS_BOUNDS_EXEMPT` | the 25 face programs |  | the face shaders |  |
| `DARNER_LDS_FIRST_INIT` | off |  | on (not set) |  |
| `DARNER_LDS_LOOP_ATOMICS` | off |  | on (not set) |  |
| `DARNER_LIBRARY_SAVE_BUSY_S` | 20 (the first save at once, as before) |  | 180 seconds |  |
| `DARNER_LIST_POOL_IDLE_S` | not set (never; with `VICTORY_ALLOCATOR_TRIM=1` its time) |  | 30 s in darner.exe (from DARNER_ALLOCATOR_TRIM); never otherwise |  |
| `DARNER_LOW_EARLY_MB` | 3200 with `VICTORY_BVH_BUILDER=1`, else 0 |  | 3200 MB with the ray-tracing builder (DARNER_BVH_BUILDER=1), 0 otherwise |  |
| `DARNER_MOUSE_WARP` | on |  | off (not set) |  |
| `DARNER_NAN_SCRUB` | off |  | 1 in darner.exe, off otherwise | 1 |
| `DARNER_PAGE_WRITES` | 1 (guarded blocks reopened) |  | guards (not set) |  |
| `DARNER_PAINTED_EVERY` | 4 |  | 0 (off) |  |
| `DARNER_PASSES_HOT` | 0 (off) |  | 1 in darner.exe, 0 (off) otherwise | 1 |
| `DARNER_PATCH_SSE4A` | on |  | off (not set) |  |
| `DARNER_PIPELINE_COMPUTE_WAIT_MS` | 5000 |  | 3000 ms |  |
| `DARNER_PIPELINE_SLOW` | on (a quarter of the workers, at least 1) |  | not set (limit on a fresh cache, lifted once a saved library serves the run) |  |
| `DARNER_PIPELINE_WORKERS` | two thirds of logical processors, 2 to 16 |  | three quarters of the CPU's threads, 2 to 24 (at most 8 on PCs with little RAM) |  |
| `DARNER_POOL_SMALL` | off |  | auto: on with a discrete NVIDIA card, off with other cards | auto |
| `DARNER_PROCESS_PRIORITY` | above normal priority |  | above normal (not set) |  |
| `DARNER_RIPE_BLOCKS` | 12 |  | 0 in darner.exe, 12 otherwise | 0 |
| `DARNER_ROOT_UAV_MB` | unlimited |  | no limit (not set) |  |
| `DARNER_ROOT_VIEW_MB` | unlimited |  | no limit (not set) |  |
| `DARNER_SHADER_OPT` | 63 (every pass but the last) |  | 447 (every clean-up but one) |  |
| `DARNER_SLOT_EVICT_LOW_PERCENT` | the high percent less 10 |  | the start line less 10 (75%) |  |
| `DARNER_STALE_TEXTURES` | from the start of the block of smallest levels |  | start rule (not set) |  |
| `DARNER_STREAMLINE_DIR` | &lt;data_dir>\nvidia-sdk\Streamline\bin\x64 (`scripts\get-nvidia-sdks.ps1` puts them there) |  | found automatically: %LOCALAPPDATA%\darner\nvidia-sdk\Streamline\bin\x64 (where darner get-dlss puts them), or beside darner.exe |  |
| `DARNER_SWEEP_EVERY_MS` | 1500 |  | 15000 ms |  |
| `DARNER_TEARING` | off |  | on (not set, where Windows allows it) |  |
| `DARNER_TEXSPK_PASS_MS` | not set (each run within its own 16 ms alone) |  | 8 ms in darner.exe, off otherwise | 8 |
| `DARNER_TEXTURE_BACK` | the four water kinds (256x256f41, 256x256f16, 64x64f16, 128x128f36) and the phone photo (960x536f28) |  | the four water texture kinds (not set) |  |
| `DARNER_TEXTURE_BUDGET_MB` | none (share of the card's budget; 4 GB without a budget) |  | no limit (not set) |  |
| `DARNER_TEXTURE_SOFT_MB` | unset (none) |  | 3000 MB in darner.exe, none otherwise | 3000 |
| `DARNER_TEXTURE_STAGE_MB` | not set (computed from the card's room) |  | by the card's memory: 96 MB (6 GB or less), 192 MB, 256 MB (over 12 GB), 384 MB (20 GB or more) |  |
| `DARNER_THIN_THREADS` | 8 |  | half the logical processors, 2 to 8 |  |
| `DARNER_TITLE_FPS` | derived from VICTORY_FRAME_INTERVAL_MS |  | not set: the rate that matches the frame rate cap |  |
| `DARNER_UNORDERED_NOW_KB` | 0 (none) |  | 1024 KB |  |
| `DARNER_VIEW_THREADS` | 4 (6 for records) |  | 4 for views, 6 for records |  |
| `DARNER_VRAM_BUDGET_MB` | not set (the system's budget) |  | the budget Windows gives (not set) |  |
| `DARNER_WAIT_RESIDENT` | on | textures | on (not set) |  |
| `DARNER_WAVE_WIDE` | unset: the narrow case, and programs that need it before any approximate form |  | only listed shaders and as a fallback (not set) |  |
| `DARNER_WIDE_REFRESH` | automatic from the core count |  | on with 4 or more logical processors |  |
| `DARNER_WIDE_THREADS` | a quarter of the logical processors, 2 to 6 |  | three eighths of the logical processors, 2 to 8 |  |
| `DARNER_WINDOWS_BAR_MB` | 0 (none) |  | 4096 MB if shared memory is small or the card has 14 GB or more; 3072 MB with under 24 GB of RAM; else 0 |  |
| `DARNER_WINDOW_MAX` | none |  | the screen's work area |  |
| `DARNER_WRITE_SITES` | off |  | ? | auto |

## Not in one tree's table (131)

| Switch | Here: default | Here: `play.ps1` | Darner: default | Darner: `darner play` |
|---|---|---|---|---|
| `DARNER_A` | ? |  | ? |  |
| `DARNER_AB` | off |  | ? |  |
| `DARNER_AMBIENT_ALPHA` | 1 |  | ? |  |
| `DARNER_AUDIO_CAPTURE` | off |  | ? |  |
| `DARNER_AUDIO_CAPTURE_OF` | not set (set by us for the recorder) |  | ? |  |
| `DARNER_B` | not set (test only) |  | ? |  |
| `DARNER_BARRIER_TEST` | off |  | ? |  |
| `DARNER_BCPACK_CASES` | not set (test only) |  | ? |  |
| `DARNER_BCPACK_TABLES` | not set (test only) |  | ? |  |
| `DARNER_BENCH_CS` | not set (test only) |  | ? |  |
| `DARNER_BENCH_FILE` | not set (test only) |  | ? |  |
| `DARNER_BENCH_HOLES` | on (test only) |  | ? |  |
| `DARNER_BENCH_N` | 3 (test only) |  | ? |  |
| `DARNER_BENCH_S` | 5, or 30 in the block test (test only) |  | ? |  |
| `DARNER_BENCH_THREADS` | 4 (test only) |  | ? |  |
| `DARNER_BENCH_WARP` | off (test only) |  | ? |  |
| `DARNER_BLOCK_WAY` | not set (test only) |  | ? |  |
| `DARNER_BOOK` | on, but only active when device-removed data or checks are on |  | ? |  |
| `DARNER_BVH_QUARANTINE` | off |  | ? |  |
| `DARNER_BVH_TRACE` | off |  | ? |  |
| `DARNER_C` | ? |  | ? |  |
| `DARNER_CAPTURE` | off |  | ? |  |
| `DARNER_CAPTURE_FRAMES` | none |  | ? |  |
| `DARNER_CAPTURE_WORLD` | off |  | ? |  |
| `DARNER_CAPTURE_WORLD_ALSO` | none |  | ? |  |
| `DARNER_CARD_ACCOUNTING` | off |  | ? |  |
| `DARNER_CARD_METER` | off |  | ? |  |
| `DARNER_CARD_METER_PIPELINES` | off |  | ? |  |
| `DARNER_CARD_SPANS` | off |  | ? |  |
| `DARNER_CHECK_TEARDOWN` | on |  | ? |  |
| `DARNER_CONSOLE_DXC` | not set (test only) |  | ? |  |
| `DARNER_COPY_MODE` | guarded copies |  | ? |  |
| `DARNER_CPU_LOG` | off |  | ? |  |
| `DARNER_CRASH_SAVE` | none |  | ? |  |
| `DARNER_D3D12_DEBUG` | off |  | ? |  |
| `DARNER_D3D12_DRED` | faults (the faulting address only) in diagnostics builds; off in release builds | light | ? |  |
| `DARNER_D3D12_GBV` | off |  | ? |  |
| `DARNER_D3D12_WARP` | off |  | ? |  |
| `DARNER_DESC_WHY` | off |  | ? |  |
| `DARNER_DIFF_ONLY` | not set (test only) |  | ? |  |
| `DARNER_DSTORAGE_LOG` | off |  | ? |  |
| `DARNER_DSTORAGE_TRACE` | 0 (off) |  | ? |  |
| `DARNER_DUMP_MATCH` | off |  | ? |  |
| `DARNER_DUMP_TARGETS` | off |  | ? |  |
| `DARNER_DXIL` | newest Windows SDK's dxil.dll |  | ? |  |
| `DARNER_EMIT_DUMP` | off |  | ? |  |
| `DARNER_EXIT_CHILD` | not set (test only) |  | ? |  |
| `DARNER_FAIL_DUMP` | off |  | ? |  |
| `DARNER_FAULT_BOOK` | off |  | ? |  |
| `DARNER_FAULT_BOOK_AT` | 150,210,270 |  | ? |  |
| `DARNER_FETCH_CHECK` | off |  | ? |  |
| `DARNER_FRAMEGEN_CYCLE` | 0 (off) |  | ? |  |
| `DARNER_FRAME_SAMPLES` | off |  | ? |  |
| `DARNER_FSR_PATH` | off |  | ? |  |
| `DARNER_GPU_LOAD_MS` | 0 (timestamps as they are) |  | ? |  |
| `DARNER_GPU_TIMES` | off |  | ? |  |
| `DARNER_GPU_TIMING` | off |  | ? |  |
| `DARNER_HOST_LOCK_CHILD` | not set (test only) |  | ? |  |
| `DARNER_HOST_WAVE` | from this PC's card |  | ? |  |
| `DARNER_HOT_AB` | off |  | ? |  |
| `DARNER_HOT_TEST_NONE` | ? |  | ? |  |
| `DARNER_HOT_TEST_X` | ? |  | ? |  |
| `DARNER_IMAGE_HOLD` | off |  | ? |  |
| `DARNER_IMAGE_WATCH` | off |  | ? |  |
| `DARNER_INPLACE_PROBE` | 0 (off) |  | ? |  |
| `DARNER_INPLACE_PROBE_MB` | 64 |  | ? |  |
| `DARNER_KEYS` | off (no scripted keys) |  | ? |  |
| `DARNER_KEYS_FILE` | off |  | ? |  |
| `DARNER_KEYS_FROM` | off |  | ? |  |
| `DARNER_LIST_SLOTS` | none |  | ? |  |
| `DARNER_LOG` | info (debug builds of tools may differ) |  | ? |  |
| `DARNER_LOG_FILE` | not set (no file) |  | ? |  |
| `DARNER_MEMORY_DUMP` | off |  | ? |  |
| `DARNER_MEMORY_MAP` | 60 |  | ? |  |
| `DARNER_MENU_OPEN` | off |  | ? |  |
| `DARNER_MESH_TEST` | off |  | ? |  |
| `DARNER_NONE_SUCH` | not set (test only) |  | ? |  |
| `DARNER_PAD_SECONDS` | 20 (test only) |  | ? |  |
| `DARNER_PAIRS` | none |  | ? |  |
| `DARNER_PC_DXC` | dxc.exe beside the validator's dxil.dll |  | ? |  |
| `DARNER_POKE` | none |  | ? |  |
| `DARNER_POOL_STATS` | off |  | ? |  |
| `DARNER_POP_ALL` | off |  | ? |  |
| `DARNER_POP_FOLDER` | none (nothing saved) |  | ? |  |
| `DARNER_POP_WATCH` | none (off) |  | ? |  |
| `DARNER_PROBE` | not set (test only) |  | ? |  |
| `DARNER_PROFILE` | off |  | ? |  |
| `DARNER_RECORD` | off (nothing hooked) |  | ? |  |
| `DARNER_RECORD_ALWAYS` | off |  | ? |  |
| `DARNER_RECORD_AT` | trigger (capture on the recorder's own trigger) |  | ? |  |
| `DARNER_RECORD_FRAMES` | 1 |  | ? |  |
| `DARNER_REFRESH_CHECK` | off |  | ? |  |
| `DARNER_REF_PS` | not set (test only) |  | ? |  |
| `DARNER_REF_VS` | not set (test only) |  | ? |  |
| `DARNER_RELAUNCHED_FROM` | not set (set by victory itself) |  | ? |  |
| `DARNER_REPLAY_GBV` | off |  | ? |  |
| `DARNER_REPLAY_PEEK` | off |  | ? |  |
| `DARNER_SAVE_CHILD` | not set (test only) |  | ? |  |
| `DARNER_SAVE_OP` | not set (test only) |  | ? |  |
| `DARNER_SAVE_STOP` | not set (test only) |  | ? |  |
| `DARNER_SCISSOR_TEST` | off |  | ? |  |
| `DARNER_SHADER_CENSUS` | off |  | ? |  |
| `DARNER_SHADER_LOOP_LIMIT` | 128 pixel, 256 vertex and mesh, 4,096 compute |  | ? |  |
| `DARNER_SHADER_SAVE` | off |  | ? |  |
| `DARNER_SHADER_SOURCE_HASH` | set at build time |  | ? |  |
| `DARNER_SHADER_SWITCHES` | set at build time |  | ? |  |
| `DARNER_SLOT_CHECK` | off |  | ? |  |
| `DARNER_STACKS` | off |  | ? |  |
| `DARNER_STREAMLINE_LOG` | not set (no log) |  | ? |  |
| `DARNER_TEST_D3D_DEBUG` | ? |  | ? |  |
| `DARNER_TEST_ROUNDS` | 120 (tests only) |  | ? |  |
| `DARNER_TEST_TITLES` | none (tests needing game files skip) |  | ? |  |
| `DARNER_TILES_TEST_CARD` | off |  | ? |  |
| `DARNER_TIMELINE` | off |  | ? |  |
| `DARNER_TIMELINE_AT` | 60 |  | ? |  |
| `DARNER_TIMELINE_FRAMES` | 3 |  | ? |  |
| `DARNER_TIMER_LOG` | off |  | ? |  |
| `DARNER_TRAIL` | on |  | ? |  |
| `DARNER_TRANSLATE_ONLY` | all containers |  | ? |  |
| `DARNER_TRANSLATOR` | set at build time by build.rs |  | ? |  |
| `DARNER_TRAP_LOG` | not set (test only) |  | ? |  |
| `DARNER_UPCOPY_CHECK` | off |  | ? |  |
| `DARNER_VIEW_LIMIT` | not set |  | ? |  |
| `DARNER_WALLS_TRACE` | off |  | ? |  |
| `DARNER_WARM_SECONDS` | no limit |  | ? |  |
| `DARNER_WARP` | off |  | ? |  |
| `DARNER_WATCH` | off |  | ? |  |
| `DARNER_WAVE_WHY` | off | 1 | ? |  |
| `DARNER_XMA_DUMP` | off |  | ? |  |
| `DARNER_XMA_REFERENCE` | not set (test only) |  | ? |  |
| `DARNER_XMA_STREAMS` | not set (test only) |  | ? |  |

## Runs agree (228)

| Switch | Here: default | Here: `play.ps1` | Darner: default | Darner: `darner play` |
|---|---|---|---|---|
| `DARNER_ALIAS_COPY` | on |  | on (not set: all kinds) |  |
| `DARNER_ALLOCATOR_TRIM_S` | 30 |  | 30 seconds |  |
| `DARNER_AMBIENT` | off | 0.8 | 0.8 in darner.exe, off otherwise | 0.8 |
| `DARNER_AMBIENT_ASIDE` | off |  | off (not set) |  |
| `DARNER_ASK_EARLY` | off |  | off (not set) |  |
| `DARNER_ASK_FIRST` | off |  | off (not set) |  |
| `DARNER_ASK_ONCE` | on |  | on (not set) |  |
| `DARNER_BAKE_EXACT` | on |  | on (not set) |  |
| `DARNER_BIND_CACHE` | on |  | on (not set) |  |
| `DARNER_BUFFERS_AHEAD` | 4096 |  | 4096 (512 on PCs with under 24 GB of RAM) |  |
| `DARNER_BVH_BOUNDS` | on |  | on (not set) |  |
| `DARNER_BVH_BUILDER` | off |  | off (not set) |  |
| `DARNER_BVH_FENCES` | on |  | on (not set) |  |
| `DARNER_BVH_NO_HIT` | off |  | off (not set) |  |
| `DARNER_BVH_SIZES_WAIT` | off |  | off (not set) |  |
| `DARNER_CARD_BUFFERS` | on |  | on (not set) |  |
| `DARNER_CARD_BUFFERS_MIN_KB` | not set (MIN_MB or the VRAM budget decides) | 64 | 64 KB in darner.exe | 64 |
| `DARNER_CARD_HASH_LEN` | on |  | on (not set) |  |
| `DARNER_CARD_ROOM_FOR_BUFFERS` | on |  | on (not set) |  |
| `DARNER_CARD_ROOM_FOR_TARGETS_MB` | 3072 MiB |  | 3072 MB (2560 MB on cards with 8 GB or less) |  |
| `DARNER_CARD_ROOM_FOR_TARGETS_SETTLE_MS` | 20000 |  | 20000 ms |  |
| `DARNER_CLZERO_ASK` | off (answers are remembered per thread) |  | off (not set) |  |
| `DARNER_COMMITTED_QUERY` | off |  | off (not set) |  |
| `DARNER_COMPOSE_NAN` | on |  | on (not set) |  |
| `DARNER_COPIES_IN_PLACE` | on |  | on (not set) |  |
| `DARNER_COPY_ASK` | off |  | off (not set) |  |
| `DARNER_COPY_BESIDE` | off |  | off (not set) |  |
| `DARNER_CUT_WAITS` | on |  | on (not set) |  |
| `DARNER_CUT_WRITES` | off |  | off (not set) |  |
| `DARNER_DECLARE_ONCE` | on |  | on (not set) |  |
| `DARNER_DEPTH_TWINS` | on |  | on (not set) |  |
| `DARNER_DIRECT_WRITES` | on |  | on (not set) |  |
| `DARNER_DISPLAY_MODE` | 3840x2160 |  | 3840x2160 |  |
| `DARNER_DLSS_JITTER` | 1,1 |  | 1,1 |  |
| `DARNER_DLSS_MODE` | quality |  | quality |  |
| `DARNER_DLSS_MV` | 1,1 |  | 1,1 |  |
| `DARNER_DLSS_PRESET` | default (NVIDIA's choice) |  | default (not set) |  |
| `DARNER_DLSS_RANGE` | on |  | on (not set) |  |
| `DARNER_DLSS_REACTIVE` | on |  | on (not set) |  |
| `DARNER_DSP_CONVOLVE` | on |  | on (not set) |  |
| `DARNER_DSP_GAIN` | 2 |  | 2 |  |
| `DARNER_DSTORAGE_HALF` | off |  | off (not set) |  |
| `DARNER_DSTORAGE_RETRIES` | 12 |  | 12 (about 1.5 s) |  |
| `DARNER_DUALSENSE` | auto (only while XInput lists no pad) |  | auto (not set) |  |
| `DARNER_EARLY_ALL` | off |  | off (not set) |  |
| `DARNER_EARLY_DEPTH` | on |  | 1 (on) in darner.exe, off otherwise | 1 |
| `DARNER_EARLY_TEXTURES_MS` | 12 ms |  | 12 ms |  |
| `DARNER_EFFICIENCY_MODE` | off (Windows is told not to throttle) |  | off (not set) |  |
| `DARNER_EXACT_BACK` | on |  | on (not set) |  |
| `DARNER_F16_NEAREST` | off |  | off (not set) |  |
| `DARNER_FILE_BUFFERED` | on |  | on (not set) |  |
| `DARNER_FILL_TITLE` | 0 (off) |  | off (not set) |  |
| `DARNER_FIRSTLANE_OWN` | off |  | off (not set) |  |
| `DARNER_FIRST_HALF` | on |  | on (not set) |  |
| `DARNER_FRAMEGEN` | off |  | off (not set) |  |
| `DARNER_FRAMEGEN_HUDLESS` | on |  | on (not set) |  |
| `DARNER_FRAME_INTERVAL_MS` | not set (title's own) |  | not set (darner.exe paces by FRAME RATE CAP) |  |
| `DARNER_FRESH_OPEN` | on |  | on (not set) |  |
| `DARNER_FULLSCREEN` | off |  | off (not set) |  |
| `DARNER_FULL_CARD_PASS` | on |  | on (not set) |  |
| `DARNER_GROUP_SYNC` | 2 |  | 2 (every barrier waits) |  |
| `DARNER_GUARD_ASK` | off |  | off (not set) |  |
| `DARNER_GUARD_HOLES` | on |  | on (not set) |  |
| `DARNER_HEAP_PASS_ASIDE` | on |  | on (not set) |  |
| `DARNER_HEAP_RECHECK` | on |  | on (not set) |  |
| `DARNER_HEAP_SPREAD` | on |  | on (not set) |  |
| `DARNER_HEAP_SYNC` | on |  | on (not set) |  |
| `DARNER_HEAP_SYNC_ASIDE` | on |  | on (not set) |  |
| `DARNER_HEAP_SYNC_EARLY` | 4 |  | 4 ms |  |
| `DARNER_HEAP_TEXTURES` | on |  | on (not set) |  |
| `DARNER_HELD_LEVELS` | on |  | on (not set) |  |
| `DARNER_HELPER_OWN` | on |  | on (not set) |  |
| `DARNER_HELPER_PRIORITY` | on |  | 1 (above normal) in darner.exe; not set otherwise (helpers still run above normal) | 1 |
| `DARNER_IME_ENGLISH` | off |  | off (not set) |  |
| `DARNER_INDIRECT_CARD_BUDGET` | on |  | 1 (on) |  |
| `DARNER_INPLACE` | 0 (off) |  | 0 (off) |  |
| `DARNER_INPLACE_MB` | 4096 |  | 4096 MB (only with DARNER_INPLACE) |  |
| `DARNER_JOIN_LISTS` | 48 |  | 48 |  |
| `DARNER_KEEP_AWAKE` | on |  | on (not set) |  |
| `DARNER_KEEP_FREED` | on |  | 1 (on) |  |
| `DARNER_KEEP_SNAPSHOTS` | off |  | off (not set) |  |
| `DARNER_KEEP_SNAPSHOTS_MB` | 256 |  | 256 MB (only with DARNER_KEEP_SNAPSHOTS) |  |
| `DARNER_KEEP_VIEWS` | on |  | 1 (on) |  |
| `DARNER_KNOWN_HOLES` | on |  | 1 (on) |  |
| `DARNER_LAND` | on |  | 1 (on) |  |
| `DARNER_LAND_ANYTIME` | on |  | 1 (on) |  |
| `DARNER_LAND_BESIDE` | on |  | 1 (on) |  |
| `DARNER_LAND_SKIP` | off |  | off (not set) |  |
| `DARNER_LAND_TAKEN` | on |  | 1 (on) |  |
| `DARNER_LATE_WAIT` | 3 (0 with `VICTORY_KEEP_SNAPSHOTS=1`) |  | 3 (with the relay, which is on) |  |
| `DARNER_LATE_WAITS` | off |  | off (not set) |  |
| `DARNER_LATE_WAIT_LISTS` | 256 |  | 256 |  |
| `DARNER_LATE_WAIT_WRITES` | on |  | 1 (on) |  |
| `DARNER_LAZY_PRELUDE` | on |  | 1 (on) |  |
| `DARNER_LAZY_TEXTURES` | on |  | 1 (on) |  |
| `DARNER_LDS_INIT_HOIST` | on |  | on (not set) |  |
| `DARNER_LENT_HEAP` | on |  | 1 (on) |  |
| `DARNER_LEVELS_MIN_KB` | 1024 |  | 1024 KB (1 MB) |  |
| `DARNER_LEVELS_ON_DEMAND` | off |  | 0 (off) in darner.exe; auto otherwise (on for cards with up to 8 GB) | 0 |
| `DARNER_LIBRARY_HANDLE` | on |  | 1 (on) |  |
| `DARNER_LIBRARY_LOCK` | off |  | off (not set) |  |
| `DARNER_LIBRARY_MAP` | on |  | 1 (on) |  |
| `DARNER_LIBRARY_STATIC_SAMPLERS` | off |  | not set (only shaders whose texture filters are in fixed places use the library) |  |
| `DARNER_LIBRARY_STORE_LATER` | on |  | 1 (on) |  |
| `DARNER_LIBRARY_TRIM` | on |  | 1 (on) |  |
| `DARNER_LIGHT_REFRESH` | on |  | 1 (on) |  |
| `DARNER_LIST_POOL` | on |  | 1 (on) |  |
| `DARNER_LIST_VIEWS` | on |  | 1 (on) |  |
| `DARNER_LOOPS_WAVE` | off | 1 | 1: console 64-wide compute shaders |  |
| `DARNER_LOW_SPARE_MB` | 512 |  | 512 MB |  |
| `DARNER_MAPPED_BY_PAGE` | off |  | off (not set) |  |
| `DARNER_MAPPED_BY_VIEWS` | on |  | 1 (on) |  |
| `DARNER_MAP_LEAN` | on |  | on (not set) |  |
| `DARNER_MAP_ONCE` | off |  | off (not set) |  |
| `DARNER_MEMORY_CARD_MB` | 4096 |  | 4096 MB |  |
| `DARNER_MEMORY_NEAR` | on |  | on (not set) |  |
| `DARNER_MESH_OUTPUT_STRICT` | off |  | off (not set) |  |
| `DARNER_MOUSE_CAPTURE` | off |  | off (not set) |  |
| `DARNER_ONE_PAD` | on |  | on (not set) |  |
| `DARNER_OPEN_ONE_VIEW` | on |  | 1 (on) |  |
| `DARNER_OWNERLESS_VIEWS` | 1048576 |  | 1048576 |  |
| `DARNER_PAGE_PARTS` | on |  | 1 (on) |  |
| `DARNER_PANEL` | off |  | 0 (off) |  |
| `DARNER_PATCH_CLZERO` | on |  | on (not set) |  |
| `DARNER_PATCH_WAITS` | on |  | on (not set) |  |
| `DARNER_PICKED_MB` | 32 |  | 32 MB |  |
| `DARNER_PICKED_WRITES` | 0 (off) |  | 0 (off) |  |
| `DARNER_PIPELINE_COMPUTE_WAIT` | on |  | 1 (on) |  |
| `DARNER_PIPELINE_LOWEST` | on |  | 1 (on) |  |
| `DARNER_PIPELINE_NOW_FIRST` | off |  | off (not set) |  |
| `DARNER_PIPELINE_WAIT_MS` | 500 |  | 500 ms |  |
| `DARNER_PIPELINE_WAIT_SHARED` | on |  | 1 (on) |  |
| `DARNER_PLACED_CONSTANTS` | on |  | 1 (on) |  |
| `DARNER_PLACED_FILLER` | off (filler ignored in the key) |  | off (not set) |  |
| `DARNER_PRELUDE_RECHECK` | on |  | 1 (on) |  |
| `DARNER_PRESENT_ASIDE` | off |  | off (not set) |  |
| `DARNER_QUERIES` | off (every occlusion query answers visible) |  | off (not set) |  |
| `DARNER_QUEUE_BATCH` | on |  | 1 (on) |  |
| `DARNER_QUEUE_MARKS` | on |  | 1 (on) |  |
| `DARNER_QUEUE_WAIT` | on |  | 1 (on) |  |
| `DARNER_QUICK_FIND` | on |  | 1 (on) |  |
| `DARNER_QUICK_MIRROR` | on |  | 1 (on) |  |
| `DARNER_RAW_VIEWS` | on |  | 1 (on) |  |
| `DARNER_RAW_VIEW_CLAMP` | on |  | 1 (on) |  |
| `DARNER_READBACK_POOL` | on |  | 1 (on) |  |
| `DARNER_READY_ONCE` | on |  | 1 (on) |  |
| `DARNER_READ_BACK` | on |  | 1 (on) |  |
| `DARNER_RECHECK_SOON` | on |  | 1 (on) |  |
| `DARNER_REFRESH_AHEAD` | on (needs wide refresh and light watch) |  | 1 (on) |  |
| `DARNER_REFRESH_LOCKLESS` | off |  | off (not set) |  |
| `DARNER_RESIDENCY_PRIORITY` | off |  | off (not set) |  |
| `DARNER_REUPLOAD_WHEN_FULL` | on |  | on (not set) |  |
| `DARNER_ROOT_SRV_DIRECT` | off (bounded one-view tables) |  | off (not set) |  |
| `DARNER_SAFE_COPY` | on |  | on (not set) |  |
| `DARNER_SAME_RECORDS` | on |  | on (not set) |  |
| `DARNER_SAMPLER_ORDER` | off | 1 | on (not set) |  |
| `DARNER_SCRATCH_POOL` | on |  | on (not set) |  |
| `DARNER_SCREEN_WAIT_MS` | 10000 |  | 10000 ms |  |
| `DARNER_SECTION_WINDOW` | on |  | on (not set) |  |
| `DARNER_SEND_BAR` | off |  | off (not set) |  |
| `DARNER_SEND_CHANGED` | off |  | off (not set) |  |
| `DARNER_SEND_OWN` | on |  | on (not set) |  |
| `DARNER_SHAPE_CACHE` | off |  | off (not set) |  |
| `DARNER_SHOW_NEW_LATER` | on |  | 1 (on) in darner.exe, off otherwise | 1 |
| `DARNER_SKIP_BINK` | off |  | off (not set) |  |
| `DARNER_SKIP_CPU_CHECK` | off (AVX2 required) |  | off (checked) |  |
| `DARNER_SLOT_EVICT` | off | 1 | 1 (on) in darner.exe, off otherwise | 1 |
| `DARNER_SLOT_EVICT_MB` | 256 |  | 256 MB |  |
| `DARNER_SLOT_EVICT_PERCENT` | 85 |  | 85% |  |
| `DARNER_SLOT_HOLDS` | on |  | on (not set) |  |
| `DARNER_SNAPSHOT_POOL` | 1024 |  | 1024 |  |
| `DARNER_SPANS_QUICK` | on |  | 1 (on) in darner.exe, on otherwise | 1 |
| `DARNER_SPLIT_WAITS` | on |  | on (not set) |  |
| `DARNER_STAGED_ASK_ALL` | off |  | off (not set) |  |
| `DARNER_STORE_BESIDE` | off |  | off (not set) |  |
| `DARNER_STREAMLINE_PRESENT` | off |  | off (not set) |  |
| `DARNER_STREAM_NOTICE` | on |  | on (not set) |  |
| `DARNER_STREAM_PRIORITY` | on |  | on (not set) |  |
| `DARNER_STRICT_JOINS` | off |  | off (not set) |  |
| `DARNER_SUBMIT_DEPTH` | 64 |  | 64 |  |
| `DARNER_SUBMIT_SPLIT` | off |  | off (not set) |  |
| `DARNER_SWEEP` | on |  | on (not set) |  |
| `DARNER_SWEEP_PRESS_BY_ROOM` | on |  | on (not set) |  |
| `DARNER_SYNC_IN_PLACE` | on |  | 1 (on) in darner.exe, off otherwise | 1 |
| `DARNER_TABLED_TEXTURES` | off (tabled slots leave the queue) |  | off (not set) |  |
| `DARNER_TAKE_PARTS` | on |  | on (not set) |  |
| `DARNER_TEXBACK_SAME` | off |  | off (not set) |  |
| `DARNER_TEXTURE_AWAY_MS` | 3000 |  | 3000 ms |  |
| `DARNER_TEXTURE_COPY` | off |  | off (not set) |  |
| `DARNER_TEXTURE_FILL` | on |  | on (not set) |  |
| `DARNER_TEXTURE_GUARD` | on |  | on (not set) |  |
| `DARNER_TEXTURE_HOT` | on |  | on (not set) |  |
| `DARNER_TEXTURE_KEEP` | on |  | on (not set: keep up to 10 minutes) |  |
| `DARNER_TEXTURE_ONCE` | on |  | on (not set) |  |
| `DARNER_TEXTURE_POOL` | on |  | 1 (on) in darner.exe, on otherwise | 1 |
| `DARNER_TEXTURE_ROOM_PERCENT` | not set (about 93 % on a 12 GB card) |  | not set: the video memory budget less 768 MB or 5% (at least 90% of it); 80 with frame generation on, 86 with it ready |  |
| `DARNER_TEXTURE_SAME` | on |  | on (not set) |  |
| `DARNER_TEXTURE_SWEEP` | on |  | on (not set) |  |
| `DARNER_TEXTURE_TURN_SPREAD` | off |  | off (not set) |  |
| `DARNER_THREAD_DIMENSIONS` | on |  | on (not set) |  |
| `DARNER_THREAD_TICKET` | on |  | on (not set) |  |
| `DARNER_TITLE_SPARE_MB` | 8192 |  | 8192 MB |  |
| `DARNER_UNDER_THREADS` | 6 |  | 6 |  |
| `DARNER_UNDER_WORDS` | on |  | on (not set) |  |
| `DARNER_UNWATCHED_FRAMES` | 1 (every frame) |  | 1 (every frame) |  |
| `DARNER_UPLOAD_LOW` | on |  | on (not set) |  |
| `DARNER_VIEW_BYTES` | on |  | on (not set) |  |
| `DARNER_VIEW_COPY` | on |  | on (not set) |  |
| `DARNER_VIEW_EXTENT` | on |  | on (not set) |  |
| `DARNER_VIEW_GUARD` | on |  | on (not set) |  |
| `DARNER_VIEW_INLINE` | on |  | on (not set) |  |
| `DARNER_WAIT_ASK` | off |  | off (not set) |  |
| `DARNER_WAIT_FORCE` | on |  | on (not set) |  |
| `DARNER_WAIT_SPIN` | 0 (not at all) |  | 0 (off) |  |
| `DARNER_WAVE_DEEP_SKIPS` | on |  | on (not set) |  |
| `DARNER_WAVE_LOCAL` | on |  | on (not set) |  |
| `DARNER_WAVE_OWN_BITS` | on |  | on (not set) |  |
| `DARNER_WC_BAR` | off |  | off (not set) |  |
| `DARNER_WC_NO_BACK_MIN_KB` | 1024 |  | 1024 KB in darner.exe, 0 otherwise | 1024 |
| `DARNER_WIDE_CHUNK` | 1 (as before) |  | 1 |  |
| `DARNER_WIDE_FILLS` | on (needs WIDE_REFRESH on) |  | on (with 4 or more logical processors) |  |
| `DARNER_WIDE_MERGE` | off |  | off (not set) |  |
| `DARNER_WIDE_SPIN` | 0 (sleep, no spinning) |  | 0 (off) |  |
| `DARNER_WIDE_TEXTURES` | on (needs WIDE_REFRESH on) |  | on (with 4 or more logical processors) |  |
| `DARNER_WINDOWS_OWN` | off |  | off (not set) |  |
| `DARNER_WINDOW_KB` | 4096 (4 MiB) |  | 4096 KB |  |
| `DARNER_WINDOW_TAILS` | off |  | off (not set) |  |
| `DARNER_WRITE_SKIP` | on |  | on (not set) |  |
