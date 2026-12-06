// The built-in harmonizer's panel: its defaults, the display of every knob (the same numbers the
// Rust side prints), the keyboard choice, and what it tells the singer.

import { describe, expect, it, vi } from "vitest";

vi.hoisted(() => {
  (globalThis as unknown as { window: unknown }).window ??= globalThis;
});
import { renderToStaticMarkup } from "react-dom/server";
import { HarmonizerPanel } from "./HarmonizerEditor";
import {
  HP,
  KNOBS,
  channelOptions,
  deviceOptions,
  hints,
  isHarmonizer,
  midiInputFrom,
  placeOf,
  trackOfTarget,
  tuningOf,
  valuesOf,
  voicesNorm,
  voicesOf,
} from "./harmonizer";
import { FORMAT, pickable } from "./PluginPicker";
import type { ScannedPlugin } from "../plugins/types";

function draw(values = valuesOf(null), midi = { device: null as string | null, channel: null as number | null }) {
  return renderToStaticMarkup(
    <HarmonizerPanel
      values={values}
      addresses={{ [HP.mix]: "track.voice.insert.1.param.0" }}
      midi={midi}
      ports={["Keystation 49"]}
      track={null}
      onParam={() => {}}
      onMidi={() => {}}
    />,
  );
}

describe("the harmonizer panel", () => {
  it("starts on round 2's D3 full settings", () => {
    const v = valuesOf(null);
    expect(KNOBS.mix.format(v[HP.mix])).toBe("50 %");
    expect(KNOBS.voices.format(v[HP.voices])).toBe("3");
    expect(KNOBS.glide.format(v[HP.glide])).toBe("45 ms");
    expect(KNOBS.expression.format(v[HP.expression])).toBe("100 %");
    expect(KNOBS.humanize.format(v[HP.humanize])).toBe("100 %");
    expect(KNOBS.lowBody.format(v[HP.lowBody])).toBe("100 %");
    expect(KNOBS.voiceGain.format(v[HP.voiceGain])).toBe("−4.4 dB");
    expect(KNOBS.correct.format(v[HP.correct])).toBe("60 %");
    expect(KNOBS.velocity.format(v[HP.velocity])).toBe("0.50");
    expect(tuningOf(v[HP.tuning])).toBe("follow");
    expect(v[HP.lead]).toBe(1);
  });

  it("takes the values the host sends over the defaults", () => {
    const v = valuesOf([{ id: HP.voices, value: voicesNorm(5) }, { id: HP.tuning, value: 1 }]);
    expect(voicesOf(v[HP.voices])).toBe(5);
    expect(tuningOf(v[HP.tuning])).toBe("correct");
    expect(voicesOf(0)).toBe(1);
    expect(voicesOf(1)).toBe(8);
    expect(tuningOf(0.5)).toBe("a440");
  });

  it("draws the keyboard, the knobs with their MIDI address, lead and tuning", () => {
    const html = draw();
    expect(html).toContain("Keys from");
    expect(html).toContain("All MIDI devices");
    expect(html).toContain("Keystation 49");
    expect(html).toContain("Ch 16");
    for (const label of ["Mix", "Voices", "Glide", "Expression", "Humanize", "Low body", "Voice gain"]) {
      expect(html).toContain(`<label>${label}</label>`);
    }
    expect(html).toContain('data-midi="track.voice.insert.1.param.0"');
    expect(html).toContain("Lead on");
    expect(html).toContain("Follow singer");
    expect(html).toContain("Keys (A440)");
    expect(html).toContain("Correct lead");
    // Strength only with Correct lead; the velocity curve only under "More".
    expect(html).not.toContain("<label>Strength</label>");
    expect(html).not.toContain("<label>Velocity</label>");
    expect(html).toContain("More ▸");
    const correcting = draw(valuesOf([{ id: HP.tuning, value: 1 }, { id: HP.lead, value: 0 }]));
    expect(correcting).toContain("<label>Strength</label>");
    expect(correcting).toContain("Lead off");
  });

  it("says what happens to the voice, the keys and the loop", () => {
    const [plain, keys, loop] = hints("follow");
    expect(plain).toMatch(/without delay/);
    expect(plain).toMatch(/20 ms later/);
    expect(keys).toMatch(/no longer reach the MIDI bindings/);
    expect(keys).toMatch(/instrument track/);
    expect(keys).toMatch(/MIDI monitor/);
    expect(loop).toMatch(/records your voice with the harmonies/);
    expect(hints("follow", "playback")[2]).toMatch(/dry voice/);
    expect(hints("correct")[0]).toMatch(/recording is taken that much earlier/);
    expect(hints("correct", "playback")[0]).toMatch(/loop is played that much earlier/);
    expect(draw()).toContain("without delay");
  });

  it("records the harmonies unless told to harmonize the playback", () => {
    const v = valuesOf(null);
    expect(placeOf(v[HP.harmonize])).toBe("input");
    expect(placeOf(1)).toBe("playback");
    const html = draw();
    expect(html).toContain("Harmonize");
    expect(html).toContain("Input (recorded)");
    expect(html).toContain("Playback (live keys)");
    expect(html).toMatch(/aria-checked="true"[^>]*>Input \(recorded\)/);
    const playback = draw(valuesOf([{ id: HP.harmonize, value: 1 }]));
    expect(playback).toMatch(/aria-checked="true"[^>]*>Playback \(live keys\)/);
    expect(playback).toContain("dry voice");
  });

  it("chooses the keyboard like an instrument track's input", () => {
    expect(deviceOptions(["A", "B"], null).map((o) => o.label)).toEqual(["All MIDI devices", "A", "B"]);
    expect(deviceOptions(["A"], "Nord").map((o) => o.label)).toEqual(["All MIDI devices", "A", "Nord (not connected)"]);
    expect(channelOptions()).toHaveLength(17);
    expect(midiInputFrom("", 0)).toEqual({ device: null, channel: null });
    expect(midiInputFrom("Keystation", 2)).toEqual({ device: "Keystation", channel: 2 });
    const html = draw(valuesOf(null), { device: "Nord", channel: 3 });
    expect(html).toContain("Nord (not connected)");
  });

  it("is offered first in a track's picker and not at all on a bus", () => {
    const p = (id: string, format: ScannedPlugin["format"], name: string): ScannedPlugin => ({
      id,
      format,
      name,
      vendor: "",
      version: "",
      category: "",
      kind: "effect",
      path: null,
      status: "ok",
      message: null,
      latency: 0,
      params: 0,
    });
    const list = [p("au:a", "au", "AUDelay"), p("builtin:harmonizer", "builtin", "Harmonizer")];
    expect(pickable(list, "track.1").map((x) => x.name)).toEqual(["Harmonizer", "AUDelay"]);
    expect(pickable(list, "bus.main").map((x) => x.name)).toEqual(["AUDelay"]);
    expect(FORMAT.builtin).toBe("Built-in");
    expect(isHarmonizer({ plugin_id: "builtin:harmonizer" })).toBe(true);
    expect(trackOfTarget("track.3")).toBe(2);
    expect(trackOfTarget("bus.main")).toBeNull();
  });
});
