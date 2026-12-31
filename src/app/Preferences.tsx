import { useState } from "react";
import { Button, Select, TextField } from "@radix-ui/themes";
import {
  ArrowRightIcon, CameraIcon, GlobeIcon,
  LaptopIcon, PersonIcon,
} from "@radix-ui/react-icons";
import { AvatarChoices, Brand, ProfileAvatar } from "./ui";
import { strings, type Strings } from "./strings";
import type { Settings, Snapshot } from "./types";

async function resizePhoto(file: File) {
  if (!["image/jpeg", "image/png", "image/gif", "image/webp"].includes(file.type) || file.size > 10 * 1024 * 1024) {
    throw new Error("invalid photo");
  }
  const image = await createImageBitmap(file);
  try {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 96;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("canvas unavailable");
    const square = Math.min(image.width, image.height);
    context.fillStyle = "#eceef4";
    context.fillRect(0, 0, 96, 96);
    context.drawImage(image, (image.width - square) / 2, (image.height - square) / 2, square, square, 0, 0, 96, 96);
    return canvas.toDataURL("image/jpeg", 0.8);
  } finally { image.close(); }
}

export function ProfileFields({ value, patch, username, t }: {
  value: Settings; patch: (values: Partial<Settings>) => void; username: string; t: Strings;
}) {
  const [photoError, setPhotoError] = useState(false);
  const [uploading, setUploading] = useState(false);
  return <div className="profile-editor grid grid-cols-[auto_minmax(0,1fr)]
    items-center gap-4 [&_.inline-error]:col-span-full
    [&_.inline-error]:order-2">
    <div className="m-0 [&_.avatar-wrap]:[--diameter:clamp(56px,18vw,78px)] relative self-center w-fit flex">
      <ProfileAvatar person={{ ...value, name: value.name || username }} />
      <label className="[&_svg]:size-4 focus-within:[outline:2px_solid_var(--ring)] focus-within:outline-offset-2 size-8.25
        absolute -inset-e-0.75 -bottom-px rounded-[50%] overflow-hidden grid place-items-center text-ink bg-subtle
        [border:3px_solid_var(--surface)] shadow-(--shadow-control) cursor-pointer hover:text-accent-text
        hover:bg-soft" title={t.choosePhoto}>
        <CameraIcon />
        <input className="size-full absolute opacity-0 inset-0 cursor-pointer" type="file" aria-label={t.choosePhoto} disabled={uploading} accept="image/jpeg,image/png,image/gif,image/webp" onChange={async event => {
          const file = event.target.files?.[0];
          if (!file) return;
          event.target.value = "";
          setUploading(true);
          try { patch({ photo: await resizePhoto(file) }); setPhotoError(false); }
          catch { setPhotoError(true); }
          finally { setUploading(false); }
        }} />
      </label>
    </div>
    {photoError && <p className="inline-error" role="alert">{t.avatarError}</p>}
    <div className="min-w-0">
      <label className="block text-[13px] font-semibold">{t.displayName}
        <TextField.Root className="name-field" size="3" placeholder={t.nameHint} required maxLength={60}
          value={value.name} dir="auto" onChange={event => patch({ name: event.target.value })}>
          <TextField.Slot><PersonIcon /></TextField.Slot>
        </TextField.Root>
      </label>
      <div className="select-none flex items-center gap-1.5 text-muted mbs-2.5 text-[12px]"><LaptopIcon />{t.windowsUser}<bdi className="truncate text-ink font-medium" title={username}>{username}</bdi></div>
    </div>
    <AvatarChoices value={{ ...value, name: value.name || username }}
      onChange={(avatar, photo) => { patch({ avatar, photo }); setPhotoError(false); }} />
  </div>;
}

export function LanguageSelect({ language, onChange, label }: {
  language: Settings["language"]; onChange: (language: Settings["language"]) => void; label: string;
}) {
  return <Select.Root value={language} onValueChange={value => onChange(value as Settings["language"])}>
    <Select.Trigger className="language" aria-label={label} variant="ghost">
      <GlobeIcon />{language === "en" ? "English" : "فارسی"}
    </Select.Trigger>
    <Select.Content position="popper" sideOffset={5} align="end"><Select.Item value="en">English</Select.Item><Select.Item value="fa">فارسی</Select.Item></Select.Content>
  </Select.Root>;
}

export function Onboarding({ snapshot, language, onLanguage, onSave }: {
  snapshot: Snapshot; language: Settings["language"]; onLanguage: (language: Settings["language"]) => void;
  onSave: (settings: Settings) => Promise<boolean>;
}) {
  const [value, setValue] = useState(snapshot.settings);
  const [busy, setBusy] = useState(false);
  const t = strings[language];
  return <main className="[&_.appbar]:px-5.75 [&_.avatar-gallery]:px-2.5 [&_.avatars]:gap-2.25 flex-1 flex flex-col overflow-auto">
    <header className="appbar flex items-center gap-3 flex-none min-h-17 p-[14px_19px_12px] justify-between
      [@media(max-height:500px)]:min-h-13.25 [@media(max-height:500px)]:py-1.5">
      <Brand />
      <LanguageSelect language={language} onChange={onLanguage} label={t.language} />
    </header>
    <form className="flex flex-col min-h-0 max-w-110 w-full m-auto p-[14px_clamp(16px,5vw,24px)_24px] flex-none
      motion-safe:animate-[enter_160ms_var(--ease)]" onSubmit={async event => {
      event.preventDefault();
      setBusy(true);
      try { await onSave({ ...value, language }); } finally { setBusy(false); }
    }}>
      <h1 className="text-[24px] leading-tight m-0">{t.welcome}</h1>
      <p className="text-muted mt-2 mb-6 leading-relaxed">{t.welcomeBody}</p>
      <ProfileFields value={{ ...value, language }} username={snapshot.username} t={t}
        patch={fields => setValue(current => ({ ...current, ...fields }))} />
      <Button className="primary [&.rt-Button]:w-full [&.rt-Button]:h-11.5 [&.rt-Button]:mbs-7" size="3" type="submit" loading={busy} disabled={!value.name.trim() || busy}>
        {t.start}<ArrowRightIcon className="forward" />
      </Button>
    </form>
  </main>;
}
