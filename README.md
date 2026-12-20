# PHASER

SpaceKidLabs' own phaser. It's a clean chain of allpass stages (4, 8 or 12, or two chains with Dual), and each stage drifts a little on its own. The sweep can move freely, follow the host's bars or follow the drums, and the two sides can sweep opposite ways. "PHASER" is a working name.

![PHASER](docs/phaser-editor.png)

- **Motion**:
  - **Free**: the sweep follows an LFO at **Rate**.
  - **Sync**: one sweep up and back per 2 bars, or per the length you pick. Lengths run from 1/4 to 4 bars, with triplet (T) and dotted (.) values. Rate is a ruler with a tick for every length; the plain ones (1/4, 1/2, 1, 2, 4 bars) are named, triplets and dotted ones are the short ticks. Drag along it or click a tick. While the host plays, the sweep is locked to its bars; while it's stopped, the sweep runs at the host tempo.
  - **Hits**: loud hits push the notches up, then they glide back down. **Sens** is the level that pushes the sweep all the way. **Glide** sets how slowly the notches come back down.
- **Stages**: **4** gives two notches, **8** gives four (the ear test's setting) and **12** gives six. **Dual** adds a second chain of the same size, 2.3 times higher, and mixes the two.
- **Depth** sets how far the sweep goes, up to six octaves. At the default 76 % around 725 Hz, it runs from 150 Hz to 3.5 kHz, as in the ear test.
- **Centre** is the middle of the sweep.
- **Feedback** sharpens the peaks between the notches.
- **Drift**: each stage wanders a little on its own, so the notches never move quite in step. At 50 % each stage moves up to ±12 %, the setting starred in the ear test; at 100 % it's ±24 %.
- **Analog** has three switches (0.0.2), shown as tick boxes with a few words on what each does:
  - **Iron**: an input transformer. The lows under 180 Hz saturate softly and thicken.
  - **Round**: a softer, darker feedback loop, so the peaks are rounder.
  - **Dark top**: the notches stop at 6 kHz and the air above stays dry.
- **Space** (0.0.2): a few close reflections on the phased sound only, so it sits behind the dry sound. 50 % is the ear test's amount; 0 % is off.
- **Orbit** (0.0.2): the phased sound leans slowly left, then right, a quarter cycle off the sweep (in Hits it turns on its own, once every 4 seconds). 50 % is the ear test's amount; 0 % is off. It does nothing on a mono track.
- **Cross**: at 0 % both sides sweep together; at 100 % the right side sweeps the opposite way. In Free and Sync it shifts the right side's phase by up to half a cycle. In Hits it mirrors the right side's sweep.
- **Mix**: at 50 % you hear the dry sound and the phased sound equally, the classic phaser. At 100 % you hear only the phased sound. **Out** sets the output level.

The output is trimmed by the mix's power, so it stays about as loud as the dry sound at any Feedback, Stages or Dual setting. On the ear-test clip, every preset is within 2 dB of dry.

The **left column** (0.0.3, layout A "Ruler" from NAPKIN round 3) has one control per job: Motion, then its rulers (Rate, or Sens and Glide side by side in Hits), Stages with the Dual switch on the same row, the Analog tick boxes (names only), and Space and Orbit as knobs like the band's.

**Waves** (0.0.3) shows the phaser's response as ridges in depth: the front ridge is now, and each one behind is a moment further back, up to 2.4 seconds. Across is frequency on a log scale, up is level, so the valleys are the notches. It's worked out from each moment's own stage frequencies, drift included. The left side is the solid line; the right side is dashed on every third ridge. The ridge a host bar starts on is drawn heavier, the ticks under the front ridge are the stages now, and in Hits mode the input's envelope runs along the top right. There are no captions on it, only the 100 / 1k / 10k scale. It only moves while sound comes in or rings out (0.4 s after the last sound above −100 dBFS); in silence it holds still.

**Bypass** (0.0.3) is in the top bar, laid out as ODD DIODE's (BYPASS, host tempo, preset, Save, Random), and is also the host's bypass. It fades to the dry sound over 20 ms; the phaser keeps running behind it, so it comes back mid-sweep.

Each stage is a first-order allpass in trapezoidal form. Feedback comes from the last stage and is solved within the same sample (zero-delay), so the peaks stay in tune all the way up. With Round and Iron off there's no filter and no saturation anywhere. Nothing adds noise, so silence in, silence out. Each stage sits at its own fixed ratio of the sweep (0.62 to 1.55, like real parts), times a slow, smooth random wander. There is no latency.

The sound was picked by ear in four rounds (NAPKIN "PHASER · signature"):
- Round 1 stars: SYNCED, ENVELOPE, CROSS.
- Round 2 stars: SYNC 2 BARS, ENV SMOOTH.
- Round 3, on the phaser's sound itself: DRIFT, DUAL, CLEAN.
- Round 4, "more lush, analog and 3D", before and after: SPACE, ORBIT, IRON, ROUND, DARK TOP, and the plain copy of 0.0.1.

0.0.2 builds round 4's five stars as controls. Through the plugin, each one alone is within 0.3 to 0.7 dB (per-side 1/3-octave spectrogram) of the clip that was starred. The default preset, "Two Bar Drift", has all five on. "Clean Drift" is 0.0.1's sound, with all five off; it matches the CLEAN render to within 0.4 dB, where two neighbouring ear-test takes differ by 1.7 dB.

The window was picked in NAPKIN "PHASER · mockups": layout 1 in Lime (round 1), then the Waves visualiser (round 2, 0.0.3). It uses the ODD DIODE family look, with the SpaceKidLabs logo beside the title.

## Build

```
cargo xtask bundle phaser --release && /usr/bin/python3 scripts/bundle-au.py
```

Tests: `cargo test --release`. To listen to every factory preset on a 24-bit WAV (mono or stereo), with the host "playing" at a given bpm:
`cargo run --release --example render -- in.wav out_dir [bpm]`.

Standalone window for screenshots: `cargo run --release --features demo --bin phaser-demo -- --backend dummy`.
