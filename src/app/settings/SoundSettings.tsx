import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { IconButton, Switch } from "@radix-ui/themes";
import { FileIcon, PlayIcon, ResetIcon, SpeakerLoudIcon } from "@radix-ui/react-icons";
import { soundEvents, type Settings, type SoundEvent } from "../types";
import type { Strings } from "../strings";

export function SoundSettings({ sounds, change, t }: {
  sounds: Settings["sounds"]; change: (sounds: Settings["sounds"]) => void; t: Strings;
}) {
  const [error, setError] = useState("");
  const [choosing, setChoosing] = useState<SoundEvent>();
  const [previewing, setPreviewing] = useState<SoundEvent>();

  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  async function preview(sound: SoundEvent) {
    setError("");
    window.clearTimeout(timer.current);
    try {
      const ms = await invoke<number>("preview_sound", { sound, path: sounds.custom[sound] ?? null });
      setPreviewing(sound);
      timer.current = window.setTimeout(() => setPreviewing(undefined), ms);
    } catch {
      setPreviewing(undefined);
      setError(t.soundError);
    }
  }

  function assign(sound: SoundEvent, path?: string) {
    const custom = { ...sounds.custom };
    if (path) custom[sound] = path;
    else delete custom[sound];
    change({ ...sounds, custom });
    setError("");
  }

  async function choose(sound: SoundEvent) {
    setChoosing(sound);
    try {
      const path = await invoke<string | null>("choose_sound");
      if (path) assign(sound, path);
    } catch {
      setError(t.wavError);
    } finally {
      setChoosing(undefined);
    }
  }

  return <section className="px-4" aria-label={t.soundEvents}>
    <h3 className="m-0 mb-1 text-[13px] font-semibold text-muted">{t.soundEvents}</h3>
    {soundEvents.map(sound => {
      const label = t.soundLabels[sound];
      const path = sounds.custom[sound];
      const active = previewing === sound;
      return <div key={sound} className="[&+&]:[border-top:1px_solid_var(--line)] [&:has(:disabled[role=switch])_label]:cursor-default
        [&:has(:disabled[role=switch])_label]:text-muted [&>button]:shrink-0 flex items-center gap-3 min-h-11.5">
        <IconButton type="button" className="size-7.5! rounded-[50%]! flex-none text-accent-text! [&.rt-variant-solid]:text-white! [&_svg]:size-[15px] [&_svg]:pointer-events-none" radius="full" variant={active ? "solid" : "soft"}
          title={t.previewSound} aria-label={t.previewSound + " · " + label}
          onClick={() => void preview(sound)}>
          {active ? <SpeakerLoudIcon /> : <PlayIcon />}
        </IconButton>
        <div className="flex-1 min-w-0 text-[14px]">
          <label className="flex items-center gap-3 cursor-pointer" htmlFor={sound}>{label}</label>
          {path && <small className="truncate block text-muted" dir="auto" title={path}>{path.split(/[\\/]/).pop()}</small>}
        </div>
        {path && <IconButton type="button" variant="ghost" title={t.restoreDefault} aria-label={t.restoreDefault + " · " + label}
          onClick={() => assign(sound)}><ResetIcon /></IconButton>}
        <IconButton type="button" variant="ghost" title={t.customWav} aria-label={t.customWav + " · " + label}
          loading={choosing === sound} onClick={() => void choose(sound)}><FileIcon /></IconButton>
        <Switch id={sound} size="1" disabled={!sounds.enabled} checked={sounds.events.includes(sound)}
            onCheckedChange={enabled => change({ ...sounds, events: enabled
              ? [...sounds.events, sound] : sounds.events.filter(item => item !== sound) })} />
      </div>;
    })}
    {error && <p className="inline-error" role="alert">{error}</p>}
  </section>;
}
