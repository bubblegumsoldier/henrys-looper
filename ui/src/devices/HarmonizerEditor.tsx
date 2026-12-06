//! What unfolds under the built-in harmonizer's row in a track's device column, instead of a
//! plugin's parameter list:
//!
//! ```text
//!  Keys from [All MIDI devices ▾] [Ch 1 ▾] •
//!  (Mix) (Voices) (Glide) (Expression)
//!  (Humanize) (Low body) (Voice gain)
//!  [Lead on]  [Follow singer | Keys (A440) | Correct lead]  (Strength)
//!  Harmonize [Input (recorded) | Playback (live keys)]
//!  hints …                                         More ▸ (Velocity)
//! ```
//!
//! Every knob is a plugin parameter of the slot (`…insert.<n>.param.<id>`), so it can be learned
//! like any plugin knob. The keyboard is not a parameter: it goes through `plugin_midi_input`.

import { useEffect, useState } from "react";
import { midiApi } from "../api";
import { Knob, linear } from "../mixer/controls";
import { NoteLed } from "../mixer/InstrumentSlot";
import { pluginApi } from "../plugins/api";
import { onParamChange, setRack } from "../plugins/store";
import type { MidiInput, ParamView, SlotView } from "../plugins/types";
import {
  HP,
  KNOBS,
  PLACES,
  TUNINGS,
  channelOptions,
  deviceOptions,
  hints,
  midiInputFrom,
  placeOf,
  tuningOf,
  valuesOf,
  type KnobSpec,
} from "./harmonizer";
import { attempt } from "./PluginPicker";

const NORM = linear(0, 1);

export interface PanelProps {
  /** Normalised values by parameter id (`valuesOf`). */
  values: Record<number, number>;
  /** MIDI addresses by parameter id; absent while the parameters are not read yet. */
  addresses: Record<number, string>;
  midi: MidiInput;
  /** Names of the connected MIDI input ports. */
  ports: string[];
  /** Index of the track (for its note light); `null` on a bus, where no keyboard plays. */
  track: number | null;
  onParam: (id: number, value: number) => void;
  onMidi: (input: MidiInput) => void;
}

/** The panel itself, from values - no host calls, so it can be drawn in a test. */
export function HarmonizerPanel({ values, addresses, midi, ports, track, onParam, onMidi }: PanelProps) {
  const [more, setMore] = useState(false);
  const tuning = tuningOf(values[HP.tuning] ?? 0);
  const lead = (values[HP.lead] ?? 1) >= 0.5;
  const place = placeOf(values[HP.harmonize] ?? 0);
  const knob = (k: KnobSpec) => (
    <Knob
      key={k.id}
      small
      value={values[k.id] ?? k.def}
      def={k.def}
      curve={NORM}
      format={k.format}
      onChange={(v) => onParam(k.id, v)}
      address={addresses[k.id]}
      label={k.label}
      caption={k.label}
      title={k.title}
    />
  );
  return (
    <div className="harm">
      <div className="dev-sub harm-keys">
        <span className="dim2">Keys from</span>
        <select
          className="field sel"
          style={{ width: 150 }}
          value={midi.device ?? ""}
          title="Which MIDI keyboard plays the voices"
          onChange={(e) => onMidi(midiInputFrom(e.target.value, midi.channel ?? 0))}
        >
          {deviceOptions(ports, midi.device).map((o) => (
            <option key={o.value} value={o.value}>
              {o.label}
            </option>
          ))}
        </select>
        <select
          className="field sel"
          style={{ width: 100 }}
          value={midi.channel ?? 0}
          title="Which MIDI channel plays the voices. Notes on other channels stay with the MIDI bindings."
          onChange={(e) => onMidi(midiInputFrom(midi.device ?? "", Number(e.target.value)))}
        >
          {channelOptions().map((o) => (
            <option key={o.value} value={o.value}>
              {o.label}
            </option>
          ))}
        </select>
        {track !== null && <NoteLed index={track} />}
      </div>
      <div className="kn-row">
        {knob(KNOBS.mix)}
        {knob(KNOBS.voices)}
        {knob(KNOBS.glide)}
        {knob(KNOBS.expression)}
        {knob(KNOBS.humanize)}
        {knob(KNOBS.lowBody)}
        {knob(KNOBS.voiceGain)}
        {tuning === "correct" && knob(KNOBS.correct)}
      </div>
      <div className="dev-sub">
        <button
          className={`btn s${lead ? " on" : ""}`}
          aria-pressed={lead}
          data-midi={addresses[HP.lead]}
          onClick={() => onParam(HP.lead, lead ? 0 : 1)}
          title={lead ? "Your own voice is in the output - click for harmonies only" : "Harmonies only - click to hear your own voice too"}
        >
          {lead ? "Lead on" : "Lead off"}
        </button>
        <span className="seg" role="radiogroup" aria-label="Tuning" data-midi={addresses[HP.tuning]}>
          {TUNINGS.map((t) => (
            <button
              key={t.value}
              role="radio"
              aria-checked={tuning === t.value}
              className={tuning === t.value ? "on" : ""}
              onClick={() => onParam(HP.tuning, t.norm)}
              title={t.title}
            >
              {t.label}
            </button>
          ))}
        </span>
      </div>
      <div className="dev-sub">
        <span className="dim2">Harmonize</span>
        <span className="seg" role="radiogroup" aria-label="Harmonize" data-midi={addresses[HP.harmonize]}>
          {PLACES.map((p) => (
            <button
              key={p.value}
              role="radio"
              aria-checked={place === p.value}
              className={place === p.value ? "on" : ""}
              onClick={() => onParam(HP.harmonize, p.norm)}
              title={p.title}
            >
              {p.label}
            </button>
          ))}
        </span>
      </div>
      {hints(tuning, place).map((h) => (
        <div key={h} className="dev-hint">
          {h}
        </div>
      ))}
      <div className="dev-acts">
        <button className="btn s ghost" aria-expanded={more} onClick={() => setMore(!more)}>
          {more ? "Less ▾" : "More ▸"}
        </button>
      </div>
      {more && <div className="kn-row">{knob(KNOBS.velocity)}</div>}
    </div>
  );
}

/** The panel of one slot, wired to the host. */
export function HarmonizerEditor({ s, track }: { s: SlotView; track: number | null }) {
  const [params, setParams] = useState<ParamView[] | null>(null);
  const [ports, setPorts] = useState<string[]>([]);

  useEffect(() => {
    let alive = true;
    pluginApi.params(s.target, s.slot).then(
      (p) => alive && setParams(p),
      () => alive && setParams([]),
    );
    midiApi.ports().then(
      (list) => alive && setPorts(list.map((p) => p.name)),
      () => alive && setPorts([]),
    );
    const off = onParamChange((t, slot, values) => {
      if (t !== s.target || slot !== s.slot) return;
      setParams((list) =>
        list?.map((p) => {
          const v = values.find((x) => x.id === p.id);
          return v ? { ...p, value: v.value, text: v.text } : p;
        }) ?? list,
      );
    });
    return () => {
      alive = false;
      off();
    };
  }, [s.target, s.slot]);

  const values = valuesOf(params);
  const addresses: Record<number, string> = {};
  for (const p of params ?? []) addresses[p.id] = p.address;

  const onParam = (id: number, value: number) => {
    setParams((list) => list?.map((p) => (p.id === id ? { ...p, value } : p)) ?? list);
    void attempt(async () => {
      const got = await pluginApi.setParam(s.target, s.slot, id, value);
      setParams((list) => list?.map((p) => (p.id === got.id ? { ...p, value: got.value, text: got.text } : p)) ?? list);
    });
  };
  const onMidi = (input: MidiInput) => {
    void attempt(async () => setRack(await pluginApi.midiInput(s.target, s.slot, input.device, input.channel)));
  };

  return (
    <HarmonizerPanel
      values={values}
      addresses={addresses}
      midi={s.midi_input ?? { device: null, channel: null }}
      ports={ports}
      track={track}
      onParam={onParam}
      onMidi={onMidi}
    />
  );
}
