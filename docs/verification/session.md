# Compose a song from a blank project

The [product session](../product.md#a-session-to-design-for) runs in the
[Rune integration test](../../crates/desktop/src/tests/session.rs).
It creates a temporary four-bar arrangement inside a new 32-bar project.

After [preparing sfizz](../../README.md#build-from-source), run the check from the repository root.

```sh
cargo test --locked -p diva-desktop tests::session
```

| Action | Verified result |
| --- | --- |
| Create Lighthouse through Project → New Project | Only Master remains. The editor accepts a three-note chord and ⌘D repeats its placement. |
| Connect FM Piano and route it to Master | The local SFZ resolves. Play enters the playing state. The original MIDI and audio connections can be removed through their inspectors. |
| Reuse the chord on another Oscillator and choose Make independent | Adding a fourth note leaves the original intact. The fill moves to bar 3. Both rows connect through MIDI Combiner. |
| Insert Splitter and Blender | EQ output and remainder recombine at unity. Lowering a Blender input changes the sum. Restoring unity recovers the match. |
| Inspect Splitter input and both outputs at Fit | Each cable opens its own Send control. |
| Add Finger Bass, recolor its branch and enter a note | The empty roll opens at C2. The bass placement moves to bar 4. |
| Draw a four-bar FM Piano Volume rise | Undo removes the second point. Redo restores the complete project snapshot. |
| Save, move the folder and reopen it | Both patches resolve under the new root. All song data matches. The reopened project has clean history. |
| Select the first and last placements and export with normalization | The default selection includes the two intervening placements. Export leaves the project clean and unchanged. |

At 124 BPM in 4/4, the selected four bars produced 371,613 stereo frames at 48 kHz with 24-bit PCM.
Both channels exceeded −60 dBFS during the first second of every bar.

## Regression and limits

Before [the return cable fix](../../crates/desktop/src/tests/routing.rs), the automatically placed Blender sat below Splitter.
The output A hit target fell inside Splitter. Clicking it framed the node. The Blender input still opened the inspector.
After `9a0f481`, all three cable checks and the complete session passed.

Rune receives pointer and keyboard events at 1512 × 982 points and 2× scale.
The test supplies folder chooser responses and moves the folder on the same Mac.
File workers, sample collection, sfizz and offline rendering run normally.
Playback controls exercise the editor without opening an output device.
See the [device trials](engine.md#virtual-device-trials) for live playback.
