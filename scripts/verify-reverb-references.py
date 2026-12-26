"""Render original reverb probes at 48 kHz through each standalone processor."""
import argparse
import array
import math
import random
import subprocess
import wave
from pathlib import Path
from tempfile import TemporaryDirectory

RATE = 48_000
TAU = math.tau
SETTINGS = {
    "NonlinearSpace": [0.50, 0.26, 0.62, 0.52, 0.50, 1],
    "Verbity": [0.62, 0.25, 0.38, 1],
    "kPlate140": [1, 0.56, 1, 0, 1],
    "MatrixVerb": [0.86, 0.24, 0.17, 0.24, 0.42, 0.50, 1],
    "Galactic": [0.58, 0.67, 0.73, 0.76, 1],
}


def material():
    rng = random.Random(731)
    for i in range(13 * RATE):
        t = i / RATE
        x = 0.0
        if t < 1:
            for start in [0, .22, .54, .77]:
                u = t - start
                if u >= 0:
                    x += .23 * math.sin(TAU * (55 * u + 2.4 * (1 - math.exp(-45 * u)))) * math.exp(-40 * u)
                    x += rng.uniform(-.17, .17) * math.exp(-68 * u)
        elif 3 <= t < 4.1:
            u = t - 3
            f = 126 + 6 * math.sin(TAU * 0.8 * u)
            formants = [(540 + 400 * u, 220), (1450 - 480 * u, 260), (2350, 320)]
            for harmonic in range(1, 24):
                weight = .06 / harmonic + sum(math.exp(-((f * harmonic - center) / width)**2) for center, width in formants)
                x += weight * math.sin(TAU * harmonic * (126 * u + 6 * (1 - math.cos(TAU * .8 * u)) / (TAU * .8))) / (3 + harmonic)
            x *= .54 * math.sin(math.pi * u / 1.1)**.7 * (.65 + .35 * math.cos(TAU * 4 * u)**2)
        elif 6 <= t < 7.4:
            u = t - 6
            chord = [123.47, 146.83, 185, 220]
            x = .045 * sum(math.sin(TAU * f * u) + .17 * math.sin(TAU * f * 3 * u) for f in chord)
            x *= min(1, 8 * u, 12 * (1.4 - u))
        yield x


def run(executable, params, dry):
    result = subprocess.run(
        [str(executable), *map(str, params)],
        input=dry.tobytes(),
        check=True,
        stdout=subprocess.PIPE,
    )
    return array.array("f", result.stdout)


def rms(x):
    return math.sqrt(sum(v * v for v in x) / len(x))


def db(x):
    return 20 * math.log10(max(x, 1e-15))


def write_wave(name, data, gain):
    with wave.open(name, "wb") as file:
        file.setparams((2, 2, RATE, 0, "NONE", ""))
        file.writeframes(array.array("h", (int(max(-1., min(1., v * gain)) * 32767) for v in data)).tobytes())


def measure(wet):
    peak = max(map(abs, wet))
    first = next(i // 2 for i, v in enumerate(wet) if abs(v) > peak * .001)
    total = sum(v * v for v in wet)
    side = sum((l-r)**2 for l, r in zip(wet[0::2], wet[1::2]))
    early = sum(v * v for v in wet[:2*(first + RATE // 25)])
    later = rms(wet[2*RATE:4*RATE])
    return f"{1000 * first / RATE:.1f} ms, {100*early/total:.1f}% early, {100*side/(2*total):.1f}% side, {db(later)-db(peak):.1f} dB at 1–2s"


# This shim supplies the sample rate and the methods needed by the original
# processing sources. It does not load a VST binary or implement the VST ABI.
SHIM = r"""
#pragma once
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

using VstInt32 = int32_t;
using audioMasterCallback = void*;
enum VstPlugCategory { kPlugCategEffect };
enum { kVstMaxParamStrLen = 32, kVstMaxProgNameLen = 32, kVstMaxProductStrLen = 64, kVstMaxVendorStrLen = 64 };
inline void vst_strncpy(char* dst, const char* src, int size) { std::snprintf(dst, size, "%s", src); }
inline void float2string(float f, char* dst, int size) { std::snprintf(dst, size, "%.4f", f); }
struct AudioEffect {};
struct AudioEffectX : AudioEffect {
    AudioEffectX(audioMasterCallback, int, int) {}
    float getSampleRate() { return 48000; }
    void setNumInputs(int) {}
    void setNumOutputs(int) {}
    void setUniqueID(unsigned long) {}
    void canProcessReplacing() {}
    void canDoubleReplacing() {}
    void programsAreChunks(bool) {}
};
"""

HOST = r"""
#include EFFECT_HEADER
#include <array>
#include <memory>

int main(int argc, char** argv) {
    std::srand(42);
    auto effect = std::make_unique<EFFECT>(nullptr);
    for (int i = 1; i < argc; ++i) {
        effect->setParameter(i - 1, std::strtof(argv[i], nullptr));
    }

    constexpr size_t block = 512;
    using Mono = std::array<double, block>;
    Mono left, right, wetLeft, wetRight;
    std::array<double*, 2> inputs{left.data(), right.data()};
    std::array<double*, 2> outputs{wetLeft.data(), wetRight.data()};
    std::array<std::array<float, 2>, block> interleaved;

    while (auto count = std::fread(interleaved.data(), sizeof(interleaved[0]), block, stdin)) {
        for (size_t i = 0; i < count; ++i) {
            left[i] = interleaved[i][0];
            right[i] = interleaved[i][1];
        }
        effect->processDoubleReplacing(inputs.data(), outputs.data(), static_cast<VstInt32>(count));
        for (size_t i = 0; i < count; ++i) {
            interleaved[i] = {static_cast<float>(wetLeft[i]), static_cast<float>(wetRight[i])};
        }
        std::fwrite(interleaved.data(), sizeof(interleaved[0]), count, stdout);
    }
}
"""


def build(checkout, work, effect):
    fx = checkout / "plugins" / "LinuxVST" / "src" / effect
    executable = work / effect
    subprocess.run(
        [
            "clang++", "-O2", "-std=c++17", "-Wno-unused-value",
            "-I", str(work), "-I", str(fx),
            f'-DEFFECT_HEADER="{effect}.h"', f"-DEFFECT={effect}",
            str(work / "host.cpp"), str(fx / f"{effect}.cpp"),
            str(fx / f"{effect}Proc.cpp"), "-o", str(executable),
        ],
        check=True,
    )
    return executable


def compare(checkout, output, work):
    (work / "audioeffectx.h").write_text(SHIM)
    (work / "host.cpp").write_text(HOST)
    dry = array.array("f", (v for x in material() for v in [x, x]))
    impulse = array.array("f", [0.5, 0.5]) + array.array("f", [0]) * (8 * RATE - 2)
    for effect, params in SETTINGS.items():
        executable = build(checkout, work, effect)
        wet = run(executable, params, dry)
        response = run(executable, params, impulse)
        gain = .021 / rms(wet)
        peak = db(max(map(abs, wet)) * gain)
        print(f"{effect:14} {measure(response)}; gain {db(gain):.1f} dB; wet peak {peak:.1f} dBFS")
        write_wave(output / f"{effect}-return.wav", wet, gain)
        insert = (x + .48 * gain * wet_v for x, wet_v in zip(dry, wet))
        write_wave(output / f"{effect}-insert.wav", insert, 1)
    write_wave(output / "dry.wav", dry, 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkout", type=Path, help="Local Airwindows source checkout")
    parser.add_argument("output", type=Path, help="Destination for generated listening WAVs")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as work:
        compare(args.checkout.resolve(), args.output, Path(work))


if __name__ == "__main__":
    main()
