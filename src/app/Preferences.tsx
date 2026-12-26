import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button, Dialog, Select, Switch, TextField } from "@radix-ui/themes";
import {
  ArrowRightIcon, CameraIcon, CheckIcon, Cross2Icon, DesktopIcon, GlobeIcon,
  LaptopIcon, MoonIcon, PersonIcon, SunIcon,
} from "@radix-ui/react-icons";
import { AvatarChoices, Brand, ProfileAvatar, ToolButton } from "./ui";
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

function ProfileFields({ value, patch, username, t, welcome }: {
  value: Settings; patch: (values: Partial<Settings>) => void; username: string; t: Strings; welcome?: boolean;
}) {
  const [photoError, setPhotoError] = useState(false);
  const [uploading, setUploading] = useState(false);
  return <>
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
      <div className="avatar-label">{t.avatar}</div>
      <AvatarChoices value={{ ...value, name: value.name || username }} onChange={avatar => { patch({ avatar, photo: null }); setPhotoError(false); }} />
      <label className="input-label">{t.displayName}
        <TextField.Root className="name-field" size="3" placeholder={t.nameHint} required maxLength={60}
          value={value.name} dir="auto" onChange={event => patch({ name: event.target.value })}>
          <TextField.Slot><PersonIcon /></TextField.Slot>
        </TextField.Root>
      </label>
      <div className="windows-user"><LaptopIcon />{t.windowsUser}<bdi title={username}>{username}</bdi></div>
    </div>
  </>;
}

function LanguageSelect({ language, onChange, label }: {
  language: Settings["language"]; onChange: (language: Settings["language"]) => void; label: string;
}) {
  return <Select.Root value={language} onValueChange={value => onChange(value as Settings["language"])}>
    <Select.Trigger className="language" aria-label={label} variant="ghost">
      <GlobeIcon />{language === "en" ? "English" : "فارسی"}
    </Select.Trigger>
    <Select.Content><Select.Item value="en">English</Select.Item><Select.Item value="fa">فارسی</Select.Item></Select.Content>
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

export function Preferences({ snapshot, value, onChange, onClose, onSave, onBackup, error }: {
  snapshot: Snapshot; error: string; value: Settings; onChange: (value: Settings) => void; onClose: () => void;
  onSave: (settings: Settings) => Promise<boolean>; onBackup: () => Promise<boolean>;
}) {
  const t = strings[value.language];
  const [busy, setBusy] = useState(false);
  const [tab, setTab] = useState<"profile" | "general" | "storage">("general");
  const [backedUp, setBackedUp] = useState(false);
  const [folderError, setFolderError] = useState("");
  const patch = (fields: Partial<Settings>) => onChange({ ...value, ...fields });
  const directory = value.downloadDirectory ?? snapshot.defaultDownloadDirectory;
  const displayDirectory = directory?.replace(/^\\\\\?\\/, "");

  async function chooseFolder() {
    setBusy(true);
    setFolderError("");
    try {
      const path = await invoke<string | null>("choose_download_directory");
      if (path) patch({ downloadDirectory: path });
    } catch (reason) {
      setFolderError(String(reason));
    } finally {
      setBusy(false);
    }
  }
  return <Dialog.Root open onOpenChange={open => { if (!open && !busy) onClose(); }}>
    <Dialog.Content className="preferences" maxWidth="430px" aria-describedby={undefined}>
      <div className="settings-title">
        <img src="/art/gear.png" alt="" />
        <Dialog.Title>{t.settings}</Dialog.Title>
        <ToolButton label={t.close} disabled={busy} onClick={onClose}><Cross2Icon /></ToolButton>
      </div>
      <div className="segmented settings-tabs" role="group" aria-label={t.settings}>
        {(["general", "profile", "storage"] as const).map(section =>
          <button key={section} type="button" aria-pressed={section === tab} onClick={() => setTab(section)}>{t[section]}</button>)}
      </div>
      <form onSubmit={async event => {
        event.preventDefault();
        setBusy(true);
        try {
          if (await onSave(value)) onClose();
        } finally { setBusy(false); }
      }}>
        <div className="settings-body" key={tab}>
          {tab === "profile" && <ProfileFields value={value} username={snapshot.username} t={t} patch={patch} />}
          {tab === "general" && <>
            <div className="settings-line"><span>{t.language}</span>
              <LanguageSelect language={value.language} onChange={language => patch({ language })} label={t.language} />
            </div>
            <div className="setting-block">
              <strong>{t.theme}</strong>
              <div className="theme-picker" role="group" aria-label={t.theme}>
                {(["light", "dark", "system"] as const).map(theme => {
                  const Icon = theme === "light" ? SunIcon : theme === "dark" ? MoonIcon : DesktopIcon;
                  return <button key={theme} type="button" className={theme} aria-pressed={value.theme === theme}
                    onClick={() => patch({ theme })}>
                    <span className="theme-sample" aria-hidden="true"><i /><i /></span>
                    <span><Icon />{t[theme]}</span>
                  </button>;
                })}
              </div>
            </div>
            <div className="settings-line"><span>{t.layout}</span>
              <Select.Root value={value.layout} onValueChange={layout => patch({ layout: layout as Settings["layout"] })}>
                <Select.Trigger aria-label={t.layout} /><Select.Content>
                  <Select.Item value="tabs">{t.tabs}</Select.Item><Select.Item value="separate">{t.separate}</Select.Item><Select.Item value="main">{t.main}</Select.Item>
                </Select.Content>
              </Select.Root>
            </div>
            {!snapshot.localTest && <label className="settings-line">{t.startup}<Switch checked={value.autostart} onCheckedChange={autostart => patch({ autostart })} /></label>}
            <label className="settings-line">{t.privacy}<Switch checked={value.privateNotifications} onCheckedChange={privateNotifications => patch({ privateNotifications })} /></label>
          </>}
          {tab === "storage" && <>
            <section className="download-setting" aria-label={t.downloadFolder}>
              <strong>{t.downloadFolder}</strong>
              <p>{t.downloadFolderNote}</p>
              <code className="download-path" dir="ltr">{displayDirectory}</code>
              <div className="download-actions">
                <Button type="button" variant="soft" disabled={busy} onClick={() => void chooseFolder()}>{t.chooseFolder}</Button>
                {value.downloadDirectory && <Button type="button" variant="ghost" color="gray" disabled={busy}
                  onClick={() => { patch({ downloadDirectory: null }); setFolderError(""); }}>{t.restoreDefault}</Button>}
              </div>
              {folderError && <p className="inline-error" role="alert">{t.failed} · <bdi>{folderError}</bdi></p>}
            </section>
            <div className="storage-view">
            <img src="/art/folder.png" alt="" />
            <p>{t.backupNote}</p>
            <Button type="button" variant="soft" disabled={busy} onClick={async () => {
              setBusy(true);
              try { setBackedUp(await onBackup()); } finally { setBusy(false); }
            }}>{t.backup}</Button>
            {backedUp && <p role="status">{t.backupDone}</p>}
            </div>
          </>}
        </div>
        {error && <p className="inline-error" role="alert">{t.failed} · <bdi>{error}</bdi></p>}
        <footer className="settings-actions">
          <Button type="button" color="gray" variant="soft" disabled={busy} onClick={onClose}>{t.close}</Button>
          <Button type="submit" className="primary" disabled={busy || !value.name.trim()}><CheckIcon />{t.save}</Button>
        </footer>
      </form>
    </Dialog.Content>
  </Dialog.Root>;
}
