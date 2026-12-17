# ZedTrix

[Build and open **ZedTrix.app**](BUILD.md) on an Apple silicon Mac. The native **Signal** preset starts with a slow field of 22 px glyphs and 14 px Menlo code. The rain moves at 0.12×, flips glyphs at 0.65× and animates names at 0.80×. The code stays in focus as you type, then the surrounding columns brighten when you pause.

**⌘⌥⇧R** opens Rain Studio in a project window. To hide project identifiers from the rain, click **Names on** so the button reads **Names off**. Your open editor text is still visible. This switch only affects the background.

## See the effect

Open a trusted local Python project and type this into a scratch file. You can see the effect without installing packages or running the code.

```python
def photon_attention(q, k):
    return torch.bmm(q, k)
```

The new definition and call get priority. Their letters resolve from changing digits, drift down the grid and break apart. Complete names need enough horizontal room. Widen the pane or choose smaller glyphs for long identifiers.

Now delete both lines without saving. Once the background scan catches up, the names should disappear from the visible rain and the list of recent names. Undo to bring them back. A name still used in another call or definition remains eligible. To limit this to one file, turn off **Rain → Include Project Files**.

## Use it on a project

Open a folder so ZedTrix can see the project. Review the normal Zed trust prompt before trusting your own projects. Only trust a folder whose code, settings and tools you trust. Restricted projects still get decorative rain. When a trusted local project is open, function names come from eligible source files, the live buffer and recent edits. File contents are never sent anywhere by the rain engine. The regular editor's language services, account and online features have their usual behavior.

## Rain Studio

Choose **Rain → Rain Studio…** from a project window. You can also search the command palette for **Rain Studio**. The panel previews every adjustment in the editor. Changes persist in your ZedTrix profile. Click **Done** or press Escape to return to the editor. Rain appears on **Matrix Signal**.

Try **Midnight** for a dimmer jade look or **Aurora Drift** for shifting bands of teal and violet. For an almost still background, try **Still Water**. Drag **Fall speed** from **0.001× to 3×**. Each tenfold increase takes the same distance on the logarithmic slider. The first 29% covers 0.001× to 0.01×. Choose **Rain → Speed** for quick settings, including 0.001×, 0.002× and 0.005×.

The **−0.001** and **+0.001** buttons adjust fall speed by one thousandth. The two outer buttons step by 0.01×. In Rain Studio, press **← →** for 0.001× steps, hold **Shift** for 0.01× steps or hold **Option** for 0.10× steps. **1×** resets just the fall speed. **Pause** freezes motion. Uncheck **Show Rain** in the Rain menu to hide the effect.

**Save mix** stores one favorite locally. Click **Recall** to bring it back after experimenting. Saving again replaces that favorite. Recall keeps your current choices for showing rain, pausing, showing names and reading other project files. Ordinary settings persist separately. **Rain → Restore Defaults** leaves the saved mix available.

| Preset | Fall speed | Glyph changes | Name animation | Opacity | Density | Size | Dim under code |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **Signal** | **0.12×** | 0.65× | 0.80× | 68% | 95% | 22 px | 100% |
| Midnight | 0.05× | 0.18× | 0.58× | 39% | 82% | 19 px | 100% |
| Aurora Drift | 0.20× | 0.58× | 0.74× | 71% | 96% | 20 px | 100% |
| Still Water | 0.03× | 0.09× | 0.55× | 30% | 52% | 16 px | 100% |
| Drift | 0.12× | 0.28× | 0.65× | 50% | 75% | 19 px | 100% |
| Focus | 0.25× | 0.25× | 0.65× | 35% | 55% | 16 px | 100% |
| Immersive | 0.75× | 0.75× | 0.75× | 65% | 88% | 19 px | 92% |
| Downpour | 1.00× | 1.00× | 1.00× | 100% | 100% | 22 px | 100% |
| Storm | 1.35× | 1.65× | 1.05× | 93% | 100% | 16 px | 100% |

New profiles start with **Signal**. Upgrades retain your current rain profile. The first three presets set the palette, alphabet, glow and slowdown as well as the main sliders. The other six leave those choices in place. Presets resume the rain, keep the frame rate and leave individual switches alone. Choose **Rain → Restore Defaults** to recover the full initial configuration. That also enables project names again.

### Motion

**Window focus** controls the rain in each window independently. Switch to another app or ZedTrix window and the rain fades out over 240 ms. The code stays visible. Return to the window and the rain fades back in over 360 ms. Switching back mid-fade reverses it smoothly. Split panes follow their window together. If you paused the rain, it returns as a still image. If you hid it, it stays hidden.

**Adaptive motion** slows the rain and lowers its intensity while you type, scroll, select text or fill the pane with code. It eases back as you pause. The speed shown is the target before that adjustment. Turn adaptive motion off for a steady pace. **Idle breathing** adds a subtle change in brightness.

**Glyph changes** controls how quickly background characters flip. Set it to zero for steady characters that still fall. **Name animation** controls the speed of resolving, moving and dissolving identifiers independently. **Name frequency** changes how many appear. **Trail length** controls persistence behind each head. **Depth** spreads out the speeds and intensities of neighboring columns. **Dissolve names** lets individual letters fall away at the end.

**FPS** controls how often the rain requests a new frame. Choose **Rain → Frame Rate → Display Max** or click **Display Max** in Rain Studio to follow the current monitor. The Hz label shows the refresh limit reported by the display. It updates when you move the window. The actual frame rate depends on the editor workload, power settings and display timing. A higher rate makes motion smoother without increasing fall speed.

The fixed targets are 12, 24, 30, 45 and 60 fps. The default is 30 fps. Display Max skips the slow preset's 20 fps limit and can use more power. The editor can redraw for keystrokes or other changes at any time. **Rain → Prioritize Editor Input** is on by default. In Rain Studio the switch is called **Prioritize input**. It keeps your existing priority preference.

With **Display Max**, Metal uses the display clock while you read. When you type, navigate, select, scroll, use search or completions, switch tabs or resize panes, the rain follows editor frames. For roughly 150 ms after input, the window limits additional rain requests to 12 fps. Held keys and drags extend that period. Typing and drawing the editor keep their normal scheduling. Display Max returns automatically when input settles. The rain keeps its position, highlights and text dimming throughout. For less activity try Still Water at 12 fps.

**Metal rain** is enabled by default on Apple silicon. The GPU animates a cached grid behind the code. The editor updates its code mask, live names and motion parameters independently. If the Metal effect is unavailable, the original glyph renderer takes over. Toggle **Rain → Metal Rain** to compare the two at the same settings.

**Limit on battery** is on by default. On battery power it caps rain requests at 30 fps. Turn it off in Rain Studio or under **Rain → Limit Rain on Battery** to keep your selected target when unplugged. macOS Low Power Mode or serious thermal pressure can reduce animation requests to 20 fps. A lower manual target still applies. These limits apply to animation requests. Your typing and scrolling can always trigger a fresh frame.

### Appearance

Adjust opacity, protection beneath code, density and character size independently. Choose Matrix, Katakana, Binary or Hex for the moving characters. Method names stay readable in each mode. The eight palette swatches are Matrix Green, Glacier Blue, Amber, Ultraviolet, Jade and Cyan, Solar Flare, Ghost White and Northern Lights. Northern Lights moves bands of color across the grid. The palette leaves editor syntax colors alone.

### Effects

| Control | What it changes |
| --- | --- |
| **Glow** | Adjusts halos around the stream heads and names. At zero the glyphs stay visible without those halos. |
| **Slowdown** | Sets how strongly Adaptive motion responds to typing, scrolling, selection and code density. |
| **Gather letters** | Small streams of numbers and symbols approach a word from above as the letters settle into position. Names can resolve left to right, from the middle out, or in a scattered order. |
| **Call sequences** | When you rest on a function or call, up to four additional recognized names from that outline region get priority in source order. This uses a bounded text scan and skips names removed from the file. It requires Follow method calls and Materialize names. It reflects source order and cannot predict which branches will run. |
| **Bright heads** | Adds brighter leading characters and a wider halo to strong streams. |
| **Fast trails** | Secondary short streams cross the slower columns. These inherit the fall speed and recede as you type. |
| **Curtain reveal** | The rain enters a newly opened pane in staggered columns. |
| **Idle glow** | The field gently brightens after a few seconds of inactivity. Moving the caret or resuming work reduces the effect. |
| **Cursor spotlight** | A soft band follows the active line. |
| **Quiet indents** | Keeps rain out of the spaces to the left of indented code. It works with Dim under code. |

### Code

| Control | What to look for |
| --- | --- |
| **Function spotlight** | The rain dims within the active outline symbol and accents the boundaries. This depends on outline support for the language. |
| **Follow method calls** | Rest the caret on a call or inside a function. The closest recognized name gets priority and the rain sends a short pulse along that row. New edits also have priority. |
| **Trace code edges** | A moving line of brighter glyphs follows the right edge of occupied rows. |
| **Syntax accents** | Small traveling accents identify common leading keywords for declarations, branches, returns and imports. This uses a keyword heuristic. |
| **Protect selections** | Extra shading around the caret and the newest selection helps keep the text legible. |
| **Cursor wake** | A large caret jump sends a brief vertical trail through the destination, suppressed during scrolling. |
| **Save sweep** | A soft wave travels down the pane when the buffer is saved. |
| **Diagnostic beacons** | Visible errors and warnings get red and amber accents. If none are visible, occasional warm heads can reflect project diagnostics. |
| **Language glyphs** | Mix in punctuation associated with the file extension for supported Python, C-like, web and shell families. This uses the local name index. |
| **Edit ripples** | Each burst of editing sends a ring through the rain from the cursor. |
| **Match echoes** | When Zed highlights search results or symbol references, those rows pulse together and the text stays shaded. |
| **Task bursts** | A task launched with the Zed task runner briefly brightens the rain. The renderer does not inspect terminal commands or output. |
| **Materialize names** | Switch off identifier extraction and display, for example before sharing your screen. |
| **Include project files** | Read eligible local source files beyond the current file. Turn it off for names from the current file alone. |
| **React to activity** | Master switch for edit brightness pulses, task bursts and diagnostic colors. Other switches, including edit ripples, work independently. |
| **Show rain** | Hide or resume the entire background effect. |

### Echoes

**Rain → Word Echoes → Enable Word Echoes** switches the whole effect on or off. Press **⌘⌥⇧R** and choose **Echoes** for the individual controls. Echoes are enabled by default when names are visible. Try selecting `torch.bmm` in the example above. Look for `[torch.bmm]` forming in the open space near your selection.

| Control | What you’ll see |
| --- | --- |
| **Typed words** | Finish an identifier with a space, Return, a period or punctuation such as `(`. The letters resolve from left to right and fall away. |
| **Completions** | Accept a single-line completion from Zed’s completion menu. The identifier at the insertion point lights up from the center outward. |
| **Selections** | Hold a single identifier or dotted name for a moment. Brackets close around its echo. The word stays suspended while selected, then dissolves. |
| **Highlights** | A stable, visible match can resolve from right to left as `<name>`. One match near the cursor takes priority. Use the separate **Code → Match echoes** switch for row lighting. |
| **Column pulses** | A brief wave travels up and down the columns occupied by the new word. The wave yields to typing. |
| **Echo brightness** | Adjust the brightness of new words separately from the rest of the rain. The main opacity setting still applies. |
| **Echo duration** | Set the lifetime from 1.6 to 6 seconds, independent of fall speed. The default is 3.2 seconds. Holding a selection can extend it. |

The editor keeps up to three echoes per pane. It checks the original location on edits and drops a word when that text changes. Scrolling clears them. A word that still exists as a function or call can also appear in the ordinary rain. Echoes use the current eligible local buffer. They do not populate the project index or a saved word history. **Names off** hides both echoes and regular names.

Echoes accept whole ASCII identifiers and dotted selections up to 40 characters. They skip multiple lines, many keywords, common credential patterns and recognizable strings and comments. These filters are heuristic. Switch **Names off** before sharing a sensitive screen.

## Scope and tradeoffs

The visual effect is limited to ordinary full-size single-buffer editors. The measured dimmer follows each visible line’s first and last occupied glyphs, accounting for scrolling, wrapping, font size and inline elements. The sidebar, terminal, pickers and gutter stay clear.

The index reads recognized programming-language source files in local visible project roots. It skips ignored, hidden, private, external, generated and dependency paths using Zed metadata and common path patterns. The maximum file size for full indexing is 4 MiB. It keeps up to 4,096 distinct ASCII identifiers per file, with up to 64 characters per name. This is a pattern-based index. It can miss some syntax or include a non-function. It does not interpret or run your project. Names appear on screen and may be visible during screen sharing.

Unsaved text takes precedence over the saved copy for buffers the rain has seen. Files smaller than 128 KiB keep a 55 ms grouping window. In larger files, the rain waits for a 135 ms break in typing before refreshing the file’s function list, with a 320 ms limit on the delay during a continuous burst. Typed Word Echoes and the removal of edited echoes still use the current editor frame. Scans of the rest of the project depend on filesystem notifications and can take longer. The index is local and held in memory.

Dense motion increases GPU and CPU use, particularly on large displays. An inactive window stops requesting rain frames as soon as it fades out. A fully covered or minimized window skips the fade and stops immediately. Pause rain or toggle it off when battery life matters.

## Privacy

Metrics and crash uploads default to off. You can opt into either separately under **Settings → Privacy**. ZedTrix always disables training data collection for Zed edit predictions, including in open-source projects and with a previous opt-in.

The rain works offline. Online predictions, agents and collaboration can send relevant content to their providers when used. Feedback you submit is separate.
