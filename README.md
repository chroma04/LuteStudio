# LuteStudio

LuteStudio is a desktop app, written in Rust, that combines two things:

- a **physical-modelling instrument** that synthesises guitars and other lute-family instruments, modern and historical, in real time;
- a **tablature-based DAW** built around that instrument.

You write in tablature, not on a piano roll. Every note keeps the details a player controls: which course and fret it's on, how and where the string is plucked, what the left hand does, and how the note ends. The instrument hears all of that.

![Classical guitar étude playing, with the live fretboard following playback](docs/screenshot-guitar.png)

![Renaissance lute in French tablature, A=415, sixth-comma meantone frets](docs/screenshot-lute.png)

## Highlights

### The instrument (`lute-dsp`)

- **Modal strings with stiffness and losses.** Each string is a bank of resonators, one per partial, in two polarisations (perpendicular and parallel to the soundboard). Partial frequencies follow the stiff-string law `f_k = k f0 sqrt(1 + B k^2)`. `B` is derived from the gauge, tension, core diameter and Young's modulus of the string, and it grows as the string is stopped higher up the neck.
- **Strings are specified the way string makers specify them**: material, gauge and scale length. Tension, impedance and inharmonicity are calculated from those. Ten materials are modelled, from nylon and silver-wound to gut, catline, fluorocarbon, plain steel, phosphor bronze and flatwound.
- **Analytic plucks.** The pluck sets the excitation through its position along the string, the contact width of flesh, nail, pick or thumb, the sharpness of the release (louder plucks are brighter), and its angle. The angle splits energy between the two polarisations, so a rest stroke (apoyando) sounds different from a free stroke. Plucking a string that is still ringing first damps it under the finger.
- **Left-hand techniques modelled physically:**
  - Natural, artificial and pinch harmonics damp every partial that has no node at the touch point.
  - Hammer-ons strike the string; pull-offs pluck it sideways.
  - Slides step through the frets on fretted instruments and glide on fretless ones.
  - Bends and vibrato can be axial (classical, lute) or lateral (steel string).
  - Palm muting, dead notes, and damping as the finger releases.
- **Body.** The body is modelled as a coupled Helmholtz/top-plate pair, top and back plate mode families, cavity modes and a statistical high-frequency region, generated from the body type, size, top stiffness and mass, soundhole size and a "piece of wood" seed. The same modes produce two things:
  - **bridge admittance**, which feeds back into each partial's decay, so notes on strong body resonances die faster, as on a real instrument (wolf notes);
  - **decorrelated stereo radiation** to a pair of microphones.
- **Small effects that make it sound real:**
  - pitch rises with amplitude (tension modulation) and relaxes as the note decays;
  - the strings of a course beat against each other and are staggered slightly in time;
  - undamped strings resonate sympathetically through the bridge;
  - wound strings squeak during shifts (the squeak frequency is slide speed ÷ winding pitch);
  - flesh, nail and pick contact noise, optional fret buzz, and golpe (a knock on the body).
- **Electric guitar.** Magnetic pickups are modelled as velocity sensors at real positions along the string, followed by an oversampled tube-style preamp, tone stack and speaker cabinet.
- **Room and master bus.** A stereo room with an 8-line feedback delay network and five presets, and a look-ahead limiter on the master bus.
- **Speed.** It runs well within real time: the demos render 20–40× faster than real time on one core, and the DSP code is laid out so the compiler can vectorise it.

### Instruments

The 15 presets are below. Every parameter can be edited per course: pitch, number of strings, octave strings, material, gauge (or target tension), stopped or diapason, and string length.

| Guitars | Historical | Lutes | World |
|---|---|---|---|
| Classical, Romantic (c.1830), Steel-string dreadnought, 12-string, Archtop, Electric | Baroque guitar (5-course, re-entrant), Vihuela | Renaissance lute (6 and 8 course), Baroque lute (13-course d-minor), Archlute (14-course), Theorbo (14-course, re-entrant) | Oud (fretless, maqam microtones), Mandolin |

Instrument-level options:

- fanned frets (multi-scale) and a capo;
- historical temperaments: ¼- and ⅙-comma meantone, Pythagorean, Werckmeister III, Vallotti and just intonation, on any root, realised exactly per string (the fretboard draws the resulting crooked frets);
- reference pitch, set per project (A=440, 415, 392, 430 or 466).

### The studio (`lutestudio`)

- **Tablature timeline**:
  - modern numeric, **French** (letters, with diapasons below the staff as `a`, `/a`, `//a`…) or **Italian** tablature;
  - rhythm stems and beams under the staff;
  - duration tails and let-ring tails;
  - notation for slurs, slides, bends, vibrato, palm muting, strums, tremolo, accents and harmonics.
- **Expression lanes** under each staff, where you draw the model's parameters: dynamics, plucking point (bridge ↔ neck) and tone.
- **Inspector**: every expressive parameter of the selected notes, in the player's terms.
  - A plucking-point widget that shows the partial spectrum the pluck will produce.
  - A bend-curve editor, vibrato depth, rate and onset, harmonic type, strum spread, and tremolo.
  - Track-level humanisation that is deterministic: the same project always renders the same way.
- **Live fretboard**, drawn from the instrument definition:
  - strings drawn with their real gauges and colours;
  - the strings visibly vibrate with the model's energy, and the fretting fingers follow playback;
  - click to play (and optionally write the note at the cursor), drag along a string to slide, drag across it to bend.
- **Instrument designer**: courses and strings with live tension readouts, neck and temperament settings, body controls with a plot of radiation and admittance, pickups and amp, and the physical behaviours above.
- **Mixer and room**: volume, pan, room send, mute and solo for each track; room presets and parameters; a master bus with meters.
- Undo and redo, copy and paste, bar insertion and deletion, loop range, metronome, follow-playhead, and re-fingering a note onto a neighbouring course at the same pitch.
- **Files and export**: projects are saved as `.lute` (JSON); audio exports as a 24-bit WAV in the background; tablature exports as ASCII text.

## Building

You need a recent stable Rust toolchain. On Linux, install the audio and windowing headers:

```bash
sudo apt-get install libasound2-dev libxkbcommon-dev libgl1-mesa-dev libwayland-dev
```

Then build and run:

```bash
cargo run --release
```

If there is no audio device, LuteStudio still runs: the engine runs silently in real time, so playback and the visuals behave normally.

### Command line

```bash
lutestudio [project.lute | demo:N]                         # open the editor
lutestudio render <project.lute|demo:N> out.wav [--sr 48000] # offline render
lutestudio bench                                           # real-time factor of each demo
```

The built-in demos are original material:

1. Étude in A minor (classical guitar)
2. Pavane (Renaissance lute, French tablature, A=415)
3. Porch Blues (steel string: bends, slides, palm muting)
4. Taqsim sketch (fretless oud with quarter tones)

### Tests

```bash
cargo test --workspace --release
```

The DSP tests check the physics:

- open-string and fretted pitch accuracy;
- partials sharpened by inharmonicity;
- suppression of odd partials in a 12th-fret harmonic;
- decay and release damping;
- brightness rising with dynamics;
- sympathetic resonance of the unison open string;
- stability under random performances on every body type;
- rendering faster than real time.

## Editing keys

| Key | Action |
|---|---|
| Space | Play / stop |
| Arrows | Move the cursor (time / course) |
| 0–9 | Enter a fret (type two digits quickly for 10 and above) |
| + / − / . / / | Shorter / longer / dotted / triplet entry duration |
| H, S | Slur (hammer-on or pull-off), legato slide from the previous note |
| B, V | Bend (cycles through ½, full, bend & release), vibrato |
| N, Shift+N | Natural / artificial harmonic |
| M, X, L | Palm mute, dead note, let ring |
| A, K, R | Accent, staccato, rest stroke (apoyando) |
| F | Cycle the right-hand technique (flesh, nail, pick, thumb, rasgueado) |
| D, U, Y, T | Strum down / up, tremolo, tie |
| G | Golpe (knock on the body) |
| Shift+↑↓ / Ctrl+↑↓ / Alt+↑↓ | Louder or softer / transpose by a fret / move to a neighbouring course at the same pitch |
| Ctrl+I, Ctrl+Shift+I | Insert / delete a bar |
| Ctrl+C X V Z Y S O E | Copy, cut, paste, undo, redo, save, open, export |

## Architecture

```
crates/
  lute-dsp      physical model: strings, body, excitations, room, limiter, amp (no UI deps)
  lute-model    instruments, presets, temperaments, tablature score, demos, text export
  lute-engine   tablature → performance-event compiler, real-time engine, offline render, WAV
  lutestudio    the desktop app (egui/eframe + cpal)
```

The UI owns the project. When the project changes, it compiles the score into a timeline of physical events (plucks, hammer-ons, slides, releases and so on) and builds instruments on the UI thread. Both are passed to the audio thread through lock-free queues. The audio thread never allocates or frees memory: objects it replaces go back to the UI thread to be dropped there.

## License

MIT
