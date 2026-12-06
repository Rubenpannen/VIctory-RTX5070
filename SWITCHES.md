# This fork's switches

The `DARNER_*` environment variables this fork adds to Darner, with what each does, its default
(what applies when the variable is not set) and the values it takes. Darner's own switches are in
the README's table "Every DARNER_ setting". Where this file and the comment where a switch is
read disagree, the comment is right.

- **Diagnostics build only**: the switch exists only in a build with `--features diagnostics`
  (`target\diag`); a release build ignores it.

| Name | Description | Default | Possible values |
|---|---|---|---|
| `DARNER_MARK_KEY` | F10 writes a numbered mark in the log ("MARK n at frame f") and saves the next frame as `marks\mark-<n>-f<frame>.png` under the data folder. *Diagnostics build only.* | on | 0 = the key is off; unset/other = on |
| `DARNER_PIX` | Loads PIX's GPU capturer before the device is made; a mark (F10) then also takes a GPU capture of the next frame (`mark-<n>-f<frame>.wpix`), and every pipeline bound is named with a marker in its list. *Diagnostics build only.* | off | 1 = on; unset/other = off |
| `DARNER_STALL_STACKS` | Prints every thread's stack, busiest first, whenever no frame has been shown for this long, and again each further such time the stall lasts (at most 3 times a stall). Needs the stall clock (`DARNER_STALL_REPORT` not 0). *Diagnostics build only.* | 1000 | &lt;ms>[,&lt;dumps>] (at least 100 ms; 12 dumps a run if not given); 0 = off |
| `DARNER_MEMDIFF` | F5 copies the title's writable sections as group A and F11 as group B; the bytes that are the same within each group and differ between the two are listed in `memdiff\<seconds>\diff.txt` under the data folder. *Diagnostics build only.* | off | 1 = on; unset/other = off |
| `DARNER_DRAW_STATS` | Brackets each indirect draw (mesh or not; dispatches are left out) of the pipelines whose name holds one of the texts, such as a shader's hash, with a pipeline-statistics query and writes a line a draw to `logs\draws-<date>-<time>Z.csv` under the data folder. A draw held back to be joined with the next ones is not counted. *Diagnostics build only.* | off | &lt;text>[,&lt;text>..]; unset or empty = off |
| `DARNER_TEXTURE_MISS` | Writes a line for each texture slot shown late or not at all to `logs	extures-<date>-<time>Z.csv` under the data folder: the slot, how long it waited, what held it up (its memory away, no room on the card, its turn in the pass, ...) and where the texture is and what it is. Every 5 seconds also the slots that still wait for their memory (512 at most). The columns are in `crates/darner-gpu/src/texmiss.rs`. *Diagnostics build only.* | off | &lt;ms> = lines for waits of that long or longer (0 = every one); unset = no file |
| `DARNER_AMBIENT_REFLECT` | Holds each traced reflection, right after its resolve (`CS_TemporalResolve2_Opaque`, `CS_TemporalResolve1_Alpha`), to no more than this multiple of the light around it, hue kept: without rays the reflections carry the open sky indoors (eyes, glass, the phone's screen). Acts only while `DARNER_AMBIENT` is set and the title's rays find nothing. | off | &lt;multiple, number above 0> (the old tree ran with 1); unset, 0 or off = off |
| `DARNER_TEXTURE_STORE` | Keeps the larger levels of streamed textures, in memory (4 GB at most) and on disk: once a texture has been read whole, its levels are kept under its shape and the bytes of its smaller levels; a host copy later made from a smaller level with those same bytes, in this run or a later one, is made whole at once and its slots show all its levels once its first upload has run. Not while the card has no room, nor for copies made small, cut for `DARNER_TEXTURE_QUALITY`, made level by level or parked. The folder holds the title's data and must lie outside the repository; files are never trimmed. The log's texture lines say what it kept and found. | off | 1 = the `textures` folder of the cache folder; &lt;folder> = that folder; unset, empty or 0 = off |
