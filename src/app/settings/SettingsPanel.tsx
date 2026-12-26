import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button, Select, Switch } from "@radix-ui/themes";
import { DesktopIcon, MoonIcon, SunIcon, ResetIcon } from "@radix-ui/react-icons";
import { LanguageSelect, ProfileFields } from "../Preferences";
import { strings } from "../strings";
import type { Settings, Snapshot } from "../types";
import "./settings.css";

export function SettingsPanel({ snapshot, value, onChange, onClose, onSave, onBackup, error }: {
  snapshot: Snapshot; error: string; value: Settings; onChange: (value: Settings) => void; onClose: () => void;
  onSave: (settings: Settings) => Promise<boolean>; onBackup: () => Promise<boolean>;
}) {
  const t = strings[value.language];
  const [busy, setBusy] = useState(false);
  const sections = ["general", "account", "messages", "history", "alerts", "network", "files", "appearance", "hotkeys"] as const;
  const [tab, setTab] = useState<typeof sections[number]>("general");
  const [update, setUpdate] = useState<[string, boolean] | "error" | null>(null);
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
  const toggle = (label: string, key: "autostart" | "startHidden" | "hideTray" | "minimizeToTray" |
    "doubleClickTray" | "disableNotifications" | "trayToggle" | "privateNotifications", inverted = false, disabled = false) =>
    <label className="settings-line" data-disabled={disabled}>
      {label}<Switch size="2" disabled={disabled || busy} checked={value[key] !== inverted}
        onCheckedChange={checked => {
          if (key === "hideTray" && !checked) {
            patch({ hideTray: true, startHidden: false, minimizeToTray: false, trayToggle: false });
          } else patch({ [key]: checked !== inverted });
        }} />
    </label>;

  async function checkUpdate() {
    setBusy(true);
    try { setUpdate(await invoke<[string, boolean] | null>("check_update")); }
    catch { setUpdate("error"); }
    finally { setBusy(false); }
  }

  return <main className="preferences">
    <nav aria-label={t.settings}>
      <h1>{t.settings}</h1>
      {sections.map(section => <button type="button" key={section} aria-current={tab === section ? "page" : undefined}
        title={t[section]} aria-label={t[section]} onClick={() => setTab(section)}>
        <img src={"/art/settings/" + section + ".svg"} alt="" /><span>{t[section]}</span>
      </button>)}
    </nav>
      <form onSubmit={async event => {
        event.preventDefault();
        setBusy(true);
        try {
          if (await onSave(value)) onClose();
        } finally { setBusy(false); }
      }}>
        <h2>{t[tab]}</h2>
        <div className="settings-body" key={tab}>
          {tab === "account" && <ProfileFields value={value} username={snapshot.username} t={t} patch={patch} />}
          {tab === "general" && <>
            <h3>{t.launch}</h3>
            <div className="option-list">
              {toggle(t.startup, "autostart", false, snapshot.localTest)}
              {toggle(t.showWindow, "startHidden", true, value.hideTray)}
            </div>
            <h3>{t.tray}</h3>
            <div className="option-list">
              {toggle(t.trayIcon, "hideTray", true)}
              {toggle(t.trayMin, "minimizeToTray", false, value.hideTray)}
              {toggle(t.trayClick, "doubleClickTray", true, value.hideTray)}
              {toggle(t.notify, "disableNotifications", true)}
              {toggle(t.trayToggle, "trayToggle", false, value.hideTray)}
            </div>
            <div className="settings-line"><span>{t.language}</span>
              <LanguageSelect language={value.language} onChange={language => patch({ language })} label={t.language} />
            </div>
            <button type="button" className="update-link" title={t.updateHint} disabled={busy}
              onClick={() => void checkUpdate()}>{t.updates}</button>
            {update && <p role="status">{update === "error" ? t.invalidSetup : (update[1] ? t.newer : t.older) + " " + update[0]}</p>}
          </>}
          {tab === "appearance" &&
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
          }
          {tab === "messages" &&
            <div className="settings-line"><span>{t.layout}</span>
              <Select.Root value={value.layout} onValueChange={layout => patch({ layout: layout as Settings["layout"] })}>
                <Select.Trigger aria-label={t.layout} /><Select.Content>
                  <Select.Item value="tabs">{t.tabs}</Select.Item><Select.Item value="separate">{t.separate}</Select.Item><Select.Item value="main">{t.main}</Select.Item>
                </Select.Content>
              </Select.Root>
            </div>
          }
          {tab === "alerts" && <>
            {toggle(t.notify, "disableNotifications", true)}
            {toggle(t.privacy, "privateNotifications", false, value.disableNotifications)}
          </>}
          {tab === "network" && <>
            {snapshot.networkError && <p className="inline-error">{t.networkError}</p>}
            <div className="settings-line">{t.peers}<b>{snapshot.conversations.filter(item => item.available).length.toLocaleString(value.language)}</b></div>
            {!snapshot.localTest && <><div className="settings-line">UDP<code>47382</code></div>
              <div className="settings-line">TCP<code>47383</code></div></>}
          </>}
          {tab === "hotkeys" && <>
            <div className="settings-line">{t.searchKey}<kbd dir="ltr">Ctrl + K</kbd></div>
            <div className="settings-line">{t.sendKey}<kbd>Enter</kbd></div>
            <div className="settings-line">{t.newline}<kbd dir="ltr">Shift + Enter</kbd></div>
          </>}
          {tab === "files" &&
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
          }
          {tab === "history" && <>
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
          <Button type="button" variant="ghost" color="gray" title={t.reset} aria-label={t.reset}
            disabled={busy} onClick={() => patch({ theme: "system", language: "en", layout: "tabs",
              autostart: false, startHidden: false, hideTray: false, minimizeToTray: false, doubleClickTray: false,
              disableNotifications: false, trayToggle: false, privateNotifications: false, downloadDirectory: null })}>
            <ResetIcon /><span>{t.reset}</span>
          </Button>
          <Button type="button" color="gray" variant="soft" disabled={busy} onClick={onClose}>{t.cancelSettings}</Button>
          <Button type="submit" className="primary" disabled={busy || !value.name.trim()}>{t.save}</Button>
        </footer>
      </form>
  </main>;
}
