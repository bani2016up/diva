"""Render the stereo synth comparisons from an original fixed MIDI exercise."""
import array
import ctypes as c
import json
import math
from pathlib import Path
import platform
import resource
import subprocess
import sys
import time

SR = 48000
BLOCK = 128
REFERENCE = ['lately-bass', 'synth-lead', 'sweep']
CANDIDATES = ['circuit-bass', 'pulse-lead', 'drift-pad']
ENVELOPES = [(11, 155), (23, 205), (430, 770)]
CONTROLS = [(0.51, 0.22), (0.63, 0.52), (0.52, 0.55)]
OUT = Path('target/synth-comparison')
WAV = OUT / 'audio'
WAV.mkdir(parents=True, exist_ok=True)

# Quarter-, eighth- and sixteenth-grid MIDI events written for this test.
# The bass includes staccato attacks, the lead includes two held tones and
# the pad holds a set of harmonies long enough to hear the filter open.
NOTES = [
    [(0.,32,.36,108), (.50,32,.13,78), (.75,39,.2,94), (1.25,44,.12,105),
     (1.5,35,.44,90), (2.,32,.23,102), (2.375,34,.10,80), (2.625,39,.29,112),
     (3.125,32,.65,95), (4.,32,1.3,103), (5.5,27,.25,92), (6.,32,1.1,102)],
    [(.375,68,.22,86), (.75,71,.48,99), (1.375,75,.22,89), (1.75,73,.65,113),
     (2.625,66,.21,84), (3.125,68,.36,98), (4.,71,1.6,109), (6.,73,.28,106),
     (6.5,68,.55,94)],
    [(0.,56,3.8,71), (0.,59,3.8,79), (0.,63,3.8,74), (0.,66,3.8,64),
     (4.,54,3.,77), (4.,61,3.,74), (4.,64,3.,71), (4.,69,3.,67)],
]

def render(index, native, swept):
    library = Path('target/sfizz') / platform.machine() / 'lib/libsfizz.1.dylib'
    lib = c.CDLL(str(library.resolve(strict=True)))
    def fn(name, result, *args):
        f = getattr(lib, 'sfizz_' + name)
        f.restype, f.argtypes = result, args
        return f

    ptr, integer, float_ = c.c_void_p, c.c_int, c.c_float
    create = fn('create_synth', ptr)
    free = fn('free', None, ptr)
    load = fn('load_string', c.c_bool, ptr, c.c_char_p, c.c_char_p)
    unknown = fn('get_unknown_opcodes', c.c_char_p, ptr)
    regions = fn('get_num_regions', integer, ptr)
    velocities = fn('get_num_active_voices', integer, ptr)
    cc = fn('automate_hdcc', None, ptr, integer, integer, float_)
    set_rate = fn('set_sample_rate', None, ptr, float_)
    set_block = fn('set_samples_per_block', None, ptr, integer)
    on = fn('send_note_on', None, ptr, integer, integer, integer)
    off = fn('send_note_off', None, ptr, integer, integer, integer)
    reset = fn('all_sound_off', None, ptr)
    process = fn('render_block', None, ptr, c.POINTER(c.POINTER(float_)), integer, integer)

    path = (
        Path('crates/engine/src/render/synth') / (CANDIDATES[index] + '.sfz')
        if native
        else Path('assets/sounds') / REFERENCE[index] / 'patch.sfz'
    )
    attack, release = ENVELOPES[index]
    text = path.read_text()
    if not native:
        # Match the runtime envelope and source preloading for a fair A/B.
        text = '\n'.join(line for line in text.splitlines()
            if not line.strip().startswith(('ampeg_attack=', 'ampeg_release=')))
        text = '<control> hint_ram_based=1\n' + text.replace(
            '<region>', '<region> ampeg_attack_oncc73=9.6 ampeg_release_oncc72=9.6')
    before = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    start = time.perf_counter()
    inst = create()
    set_rate(inst, SR)
    set_block(inst, BLOCK)
    assert load(inst, str(path.absolute()).encode(), text.encode()), path
    assert not unknown(inst), (path, unknown(inst))
    count = regions(inst)
    load_ms = 1000 * (time.perf_counter() - start)
    resident_mib = (resource.getrusage(resource.RUSAGE_SELF).ru_maxrss - before) / 2**20

    out = array.array('f', [0.]) * (SR * 9 * 2)
    left, right = (float_ * BLOCK)(), (float_ * BLOCK)()
    pointers = (c.POINTER(float_) * 2)(left, right)
    events = sorted((round(t * SR), pitch, velocity)
        for start, pitch, length, velocity in NOTES[index]
        for t, velocity in [(start, velocity), (start + length, 0)])
    read, pos, peak_voices = 0, 0, 0
    base_cutoff, motion = CONTROLS[index]
    elapsed = 0
    while pos < len(out) // 2:
        if native:
            cutoff = base_cutoff
            if swept and index == 2:
                # Sweep a filter while the first chord holds. Return to rest during the next.
                cutoff += 0.42 * max(0., 1 - abs(pos / SR - 2.45) / 1.65)
            if swept and index == 1:
                motion = 0.87 if 4.65 * SR < pos < 5.60 * SR else CONTROLS[index][1]
            cc(inst, 0, 74, cutoff)
            cc(inst, 0, 76, motion)
        while read < len(events) and events[read][0] == pos:
            _, note, velocity = events[read]
            if velocity:
                cc(inst, 0, 73, attack / 9600)
                cc(inst, 0, 72, release / 9600)
                on(inst, 0, note, velocity)
            else:
                off(inst, 0, note, 0)
            read += 1
        length = min(BLOCK, len(out) // 2 - pos,
                     events[read][0] - pos if read < len(events) else BLOCK)
        render_start = time.perf_counter()
        process(inst, pointers, 2, length)
        elapsed += time.perf_counter() - render_start
        peak_voices = max(peak_voices, velocities(inst))
        out[2*pos:2*(pos+length):2] = array.array('f', left[:length])
        out[2*pos+1:2*(pos+length):2] = array.array('f', right[:length])
        pos += length

    # Exercise Stop while a note is active, then render the next empty frames.
    on(inst, 0, 60, 106)
    process(inst, pointers, 2, BLOCK)
    reset(inst)
    process(inst, pointers, 2, BLOCK)
    residual = max(map(abs, [*left, *right]))
    free(inst)
    size = path.stat().st_size if native else sum(
        file.stat().st_size for file in path.parent.rglob('*')
        if file.is_file() and file.name != 'Source.txt')
    print(path, json.dumps(dict(regions=count, voices=peak_voices, setup_ms=load_ms,
          block_render_ms=elapsed*1000, rss_delta_mib=resident_mib, project_asset_bytes=0 if native else size,
          sfz_bytes=path.stat().st_size, stop_peak=residual)), flush=True)
    suffix = 'swept' if swept else 'base'
    with (OUT / f'{index}-{int(native)}-{suffix}.f32').open('wb') as file:
        out.tofile(file)

def lufs(raw):
    result = subprocess.run(['ffmpeg', '-nostdin', '-hide_banner','-f','f32le',
        '-ar', str(SR),'-ac','2','-i','pipe:','-af','ebur128','-f','null','-'],
        input=raw.tobytes(), capture_output=True, check=True)
    return float(result.stderr.decode().split('Integrated loudness:')[-1].split('I:')[1].split()[0])

def write(name, raw):
    peak = max(map(abs, raw))
    assert peak < 1., (name, peak)
    subprocess.run(['ffmpeg', '-v', 'error','-y','-f','f32le','-ar',str(SR),'-ac','2',
        '-i','pipe:','-acodec','pcm_s16le',str(WAV / (name+'.wav'))], input=raw.tobytes(), check=True)
    print(name, round(lufs(raw), 1), 'LUFS', round(20*math.log10(peak), 2), 'dBFS')

def master():
    matched = [[], []]
    for i, target in enumerate([-25, -25, -29]):
        for native, name in [(0, REFERENCE[i]), (1, CANDIDATES[i])]:
            samples = array.array('f')
            with (OUT / f'{i}-{native}-base.f32').open('rb') as f:
                samples.frombytes(f.read())
            gain = 10 ** ((target - lufs(samples)) / 20)
            scaled = array.array('f', (gain*x for x in samples))
            matched[native].append(scaled)
            write(name, scaled)
            if native and i:
                samples = array.array('f')
                with (OUT / f'{i}-{native}-swept.f32').open('rb') as f:
                    samples.frombytes(f.read())
                write(name+'-swept', array.array('f', (gain*x for x in samples)))

    for label, stems in zip(['sfz', 'synth'], matched):
        raw = array.array('f', map(sum, zip(*stems)))
        gain = 10 ** ((-22 - lufs(raw)) / 20)
        write(label+'-mix', array.array('f', (gain*x for x in raw)))

def main():
    if len(sys.argv) == 4:
        render(*(int(value) for value in sys.argv[1:]))
        return
    if len(sys.argv) != 1:
        sys.exit('Run python3 scripts/compare-synths.py from the Diva checkout.')
    for index in range(3):
        for native in range(2):
            for swept in range(2 if (index and native) else 1):
                subprocess.run([sys.executable, __file__, str(index), str(native), str(swept)], check=True)
    master()


if __name__ == '__main__':
    main()
