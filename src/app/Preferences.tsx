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

export function ProfileFields({ value, patch, username, t, welcome }: {
  value: Settings; patch: (values: Partial<Settings>) => void; username: string; t: Strings; welcome?: boolean;
}) {
  const [photoError, setPhotoError] = useState(false);
  const [uploading, setUploading] = useState(false);
  return <div className="profile-editor">
    <div className="portrait">
      <ProfileAvatar person={{ ...value, name: value.name || username }} />
      <label className="upload-button" title={t.choosePhoto}>
        <CameraIcon />
        <input type="file" aria-label={t.choosePhoto} disabled={uploading} accept="image/jpeg,image/png,image/gif,image/webp" onChange={async event => {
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
    {welcome && <div className="welcome-copy"><h1>{t.welcome}</h1><p>{t.welcomeBody}</p></div>}
    <div className="profile-controls">
      <label className="input-label">{t.displayName}
        <TextField.Root className="name-field" size="3" placeholder={t.nameHint} required maxLength={60}
          value={value.name} dir="auto" onChange={event => patch({ name: event.target.value })}>
          <TextField.Slot><PersonIcon /></TextField.Slot>
        </TextField.Root>
      </label>
      <div className="windows-user"><LaptopIcon />{t.windowsUser}<bdi title={username}>{username}</bdi></div>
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
  return <main className="onboarding">
    <header className="appbar">
      <Brand />
      <LanguageSelect language={language} onChange={onLanguage} label={t.language} />
    </header>
    <form className="onboarding-form" onSubmit={async event => {
      event.preventDefault();
      setBusy(true);
      try { await onSave({ ...value, language }); } finally { setBusy(false); }
    }}>
      <ProfileFields welcome value={{ ...value, language }} username={snapshot.username} t={t}
        patch={fields => setValue(current => ({ ...current, ...fields }))} />
      <Button className="primary" size="3" type="submit" loading={busy} disabled={!value.name.trim() || busy}>
        {t.start}<ArrowRightIcon className="forward" />
      </Button>
    </form>
  </main>;
}
