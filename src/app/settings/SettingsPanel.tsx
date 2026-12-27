import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AlertDialog, Button, Flex, Select, Switch, Tabs, TextArea, TextField } from "@radix-ui/themes";
import { CheckIcon, DesktopIcon, MoonIcon, SunIcon, ResetIcon } from "@radix-ui/react-icons";
import { LanguageSelect, ProfileFields } from "../Preferences";
import { strings } from "../strings";
import type { Settings, Snapshot } from "../types";
import { NetworkHealth, StorageUsage } from "./Diagnostics";
import { SoundSettings } from "./SoundSettings";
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
  const [removed, setRemoved] = useState<number | null>(null);
  const [folderError, setFolderError] = useState("");
  const patch = (fields: Partial<Settings>) => onChange({ ...value, ...fields });
  const { network } = value;
  const validNetwork = [network.udp, network.tcp].every(port => Number.isInteger(port) && port >= 1024 && port <= 65535)
    && Number.isInteger(network.timeoutMs) && network.timeoutMs >= 250 && network.timeoutMs <= 10000;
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
    "doubleClickTray" | "disableNotifications" | "trayToggle" | "privateNotifications" |
    "statusAlerts" | "notifyWhenBusy" | "soundWhenBusy" | "autoReceive" |
    "alwaysOnTop" | "compactList" | "hidePreviews" | "reduceMotion" |
    "hideTime" | "showDate" | "ctrlEnter" | "preserveSpaces", inverted = false, disabled = false) =>
    <label className="settings-line" data-disabled={disabled}>
      {label}<Switch size="2" disabled={disabled || busy} checked={value[key] !== inverted}
        onCheckedChange={checked => {
          if (key === "hideTray" && !checked) {
            patch({ hideTray: true, startHidden: false, minimizeToTray: false, trayToggle: false });
          } else patch({ [key]: checked !== inverted });
        }} />
    </label>;

  function shortcut(label: string, key: "searchWithF" | "ctrlEnter" | "emojiWithPeriod" | "attachWithO",
    primary: string, alternate: string) {
    return <div className="settings-line">{label}
      <Select.Root value={value[key] ? alternate : primary} onValueChange={choice => patch({ [key]: choice === alternate })}>
        <Select.Trigger dir="ltr" aria-label={label} />
        <Select.Content position="popper" sideOffset={5} align="end">
          {[primary, alternate].map(choice => <Select.Item key={choice} value={choice}><bdi dir="ltr">{choice}</bdi></Select.Item>)}
        </Select.Content>
      </Select.Root>
    </div>;
  }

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
          if (validNetwork && await onSave(value)) onClose();
        } finally { setBusy(false); }
      }}>
        <h2>{t[tab]}</h2>
        <div className="settings-body" key={tab}>
          {tab === "account" && <>
            <ProfileFields value={value} username={snapshot.username} t={t} patch={patch} />
            <div className="personal-fields">
              {(["firstName", "lastName"] as const).map(field => <label key={field} className="input-label">{t[field]}
                <TextField.Root dir="auto" maxLength={40} value={value.personal[field]}
                  onChange={event => patch({ personal: { ...value.personal, [field]: event.target.value } })} />
              </label>)}
              <label className="input-label">{t.about}
                <TextArea dir="auto" rows={2} maxLength={160} value={value.personal.about}
                  onChange={event => patch({ personal: { ...value.personal, about: event.target.value } })} />
              </label>
            </div>
            <small className="profile-hint">{t.sharedProfile}</small>
          </>}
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
          {tab === "appearance" && <>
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
            <div className="settings-line">{t.accent}
              <div className="accent-picker" role="group" aria-label={t.accent}>
                {(["indigo", "teal", "violet", "blue"] as const).map(color =>
                  <button type="button" key={color} data-color={color} aria-label={t.colors[color]} title={t.colors[color]}
                    aria-pressed={value.accent === color} onClick={() => patch({ accent: color })}>
                    {value.accent === color && <CheckIcon />}
                  </button>)}
              </div>
            </div>
            {toggle(value.language === "fa" ? "همیشه روی پنجره‌های دیگر" : "Always on top","alwaysOnTop")}
            {(["calendar","wallpaper"] as const).map(field => {
              const fa = value.language === "fa";
              const choices = field === "calendar" ? ["default","persian","gregory"] : ["default","dots","grid","tint"];
              const labels = field === "calendar" ? (fa ? ["بر اساس زبان","شمسی","میلادی"] : ["By language","Persian","Gregorian"]) :
                (fa ? ["ساده","نقطه‌ای","شبکه‌ای","رنگی"] : ["Plain","Dots","Grid","Tint"]);
              return <div key={field} className="settings-line">{field==="calendar" ? (fa?"تقویم":"Calendar") : (fa?"پس‌زمینه چت":"Chat background")}
                <Select.Root value={value[field] || "default"} onValueChange={v=>patch({[field]:v==="default"?"":v})}>
                  <Select.Trigger /><Select.Content>{choices.map((v,i)=><Select.Item key={v} value={v}>{labels[i]}</Select.Item>)}</Select.Content>
                </Select.Root>
              </div>;
            })}
            {toggle(t.compactList, "compactList")}
            {toggle(t.hidePreviews, "hidePreviews")}
            {toggle(t.reduceMotion, "reduceMotion")}
          </>}
          {tab === "messages" && <>
            <div className="option-list">
            <div className="settings-line"><span>{t.layout}</span>
              <Select.Root value={value.layout} onValueChange={layout => patch({ layout: layout as Settings["layout"] })}>
                <Select.Trigger aria-label={t.layout} /><Select.Content position="popper" sideOffset={5} align="end">
                  <Select.Item value="tabs">{t.tabs}</Select.Item><Select.Item value="separate">{t.separate}</Select.Item><Select.Item value="main">{t.main}</Select.Item>
                </Select.Content>
              </Select.Root>
            </div>
              {toggle(t.ctrlSend, "ctrlEnter")}
              {toggle(t.trimEdges, "preserveSpaces", true)}
            </div>
            <div className="option-list">
              {toggle(t.stamp, "hideTime", true)}
              {toggle(t.withDate, "showDate", false, value.hideTime)}
              <div className="settings-line">{t.messageSize}
                <Select.Root value={value.messageSize} onValueChange={size => patch({ messageSize: size as Settings["messageSize"] })}>
                  <Select.Trigger aria-label={t.messageSize} />
                  <Select.Content position="popper" sideOffset={5} align="end">{(["small", "normal", "large"] as const).map(size =>
                    <Select.Item key={size} value={size}>{t[size]}</Select.Item>)}</Select.Content>
                </Select.Root>
              </div>
            </div>
            <article className="bubble message-sample" data-size={value.messageSize}>
              <p>{t.sample}</p>
              {!value.hideTime && <footer>{new Intl.DateTimeFormat(value.language, {
                timeStyle: "short", dateStyle: value.showDate ? "short" : undefined,
              }).format(new Date().setHours(9, 45))}</footer>}
            </article>
          </>}
          {tab === "alerts" && <Tabs.Root dir={value.language === "fa" ? "rtl" : "ltr"} defaultValue="notifications" className="alert-tabs">
            <Tabs.List aria-label={t.alerts}>
              <Tabs.Trigger value="notifications">{t.windowsAlerts}</Tabs.Trigger>
              <Tabs.Trigger value="sounds">{t.soundTab}</Tabs.Trigger>
            </Tabs.List>
            <Tabs.Content value="notifications" className="option-list">
              {toggle(t.notify, "disableNotifications", true)}
              {toggle(t.privacy, "privateNotifications", false, value.disableNotifications)}
              {toggle(t.statusAlerts, "statusAlerts", false, value.disableNotifications)}
              {toggle(t.quietBusy, "notifyWhenBusy", true, value.disableNotifications)}
            </Tabs.Content>
            <Tabs.Content value="sounds">
              <div className="option-list sound-master">
                <label className="settings-line"><strong>{t.sounds}</strong>
                  <Switch checked={value.sounds.enabled}
                    onCheckedChange={enabled => patch({ sounds: { ...value.sounds, enabled } })} />
                </label>
                {toggle(t.muteBusy, "soundWhenBusy", true, !value.sounds.enabled)}
              </div>
              <SoundSettings sounds={value.sounds} change={sounds => patch({ sounds })} t={t} />
            </Tabs.Content>
          </Tabs.Root>}
          {tab === "network" && <>
            <NetworkHealth language={value.language} />
            <h3 className="network-title">{t.connection}</h3>
            <div className="option-list">
              {(["timeoutMs", "udp", "tcp"] as const).map(field => {
                const fixed = snapshot.localTest && field !== "timeoutMs";
                return <label className="settings-line" key={field}>{t[field]}
                  <TextField.Root type="number" dir="ltr" className="network-value" readOnly={fixed}
                    min={field === "timeoutMs" ? 250 : 1024} max={field === "timeoutMs" ? 10000 : 65535}
                    value={fixed ? snapshot.activeNetwork[field] : network[field] || ""}
                    onChange={event => patch({ network: { ...network, [field]: Number(event.target.value) } })} />
                </label>;
              })}
            </div>
            <p className="settings-hint">{snapshot.localTest ? t.testPorts : t.portHint}</p>
            {validNetwork && (network.timeoutMs !== snapshot.activeNetwork.timeoutMs || (!snapshot.localTest &&
              (network.udp !== snapshot.activeNetwork.udp || network.tcp !== snapshot.activeNetwork.tcp))) &&
              <p role="status" className="settings-hint">{t.restartNetwork}</p>}
          </>}
          {tab === "hotkeys" && <>
            <h3>{t.listKeys}</h3>
            <div className="option-list">
              {shortcut(t.searchKey, "searchWithF", "Ctrl + K", "Ctrl + F")}
            </div>
            <h3>{t.composerKeys}</h3>
            <div className="option-list">
              {shortcut(t.sendKey, "ctrlEnter", "Enter", "Ctrl + Enter")}
              <div className="settings-line">{t.newline}<kbd dir="ltr">{value.ctrlEnter ? "Enter" : "Shift + Enter"}</kbd></div>
              {shortcut(t.emoji, "emojiWithPeriod", "Ctrl + Shift + E", "Ctrl + .")}
              {shortcut(t.directFile, "attachWithO", "Ctrl + Shift + A", "Ctrl + O")}
            </div>
          </>}
          {tab === "files" && <>
            <div className="option-list">
              {toggle(t.autoReceive, "autoReceive")}
              <p className="settings-hint">{t.autoHint}</p>
            </div>
            <section className="download-setting" aria-label={t.downloadFolder}>
              <strong>{t.downloadFolder}</strong>
              <p>{t.downloadFolderNote}</p>
              <code className="download-path" dir="ltr">{displayDirectory}</code>
              <div className="download-actions">
                <Button type="button" variant="soft" disabled={busy} onClick={() => void chooseFolder()}>{t.chooseFolder}</Button>
                <Button type="button" variant="soft" color="gray" disabled={busy} onClick={async () => {
                  setFolderError("");
                  try { await invoke("view_downloads", { directory: value.downloadDirectory }); }
                  catch (reason) { setFolderError(String(reason)); }
                }}>{t.viewDownloads}</Button>
                {value.downloadDirectory && <Button type="button" variant="ghost" color="gray" disabled={busy}
                  onClick={() => { patch({ downloadDirectory: null }); setFolderError(""); }}>{t.restoreDefault}</Button>}
              </div>
              {folderError && <p className="inline-error" role="alert">{t.failed} · <bdi>{folderError}</bdi></p>}
            </section>
          </>}
          {tab === "history" && <>
            <StorageUsage language={value.language} key={removed} />
            <h3>{t.storage}</h3>
            <code className="download-path" dir="ltr">{snapshot.historyDirectory}</code>
            <div className="history-backup">
            <p>{t.backupNote}</p>
            <Button type="button" variant="soft" disabled={busy} onClick={async () => {
              setBusy(true);
              try { setBackedUp(await onBackup()); } finally { setBusy(false); }
            }}>{t.backup}</Button>
            {backedUp && <p role="status">{t.backupDone}</p>}
            </div>
            <div className="option-list">
              {[false, true].map(transfers => {
                const label = transfers ? t.cleanFiles : t.cleanText;
                return <div key={label} className="settings-line">{label}
                  <AlertDialog.Root>
                    <AlertDialog.Trigger><Button type="button" color="red" variant="soft" size="1" disabled={busy}>{t.erase}</Button></AlertDialog.Trigger>
                    <AlertDialog.Content maxWidth="410px">
                      <AlertDialog.Title>{label}</AlertDialog.Title>
                      <AlertDialog.Description>{transfers ? t.fileHint : t.cleanHint} {t.permanent}</AlertDialog.Description>
                      <Flex justify="end" gap="3" mt="4">
                        <AlertDialog.Cancel><Button type="button" color="gray" variant="soft">{t.cancelSettings}</Button></AlertDialog.Cancel>
                        <AlertDialog.Action><Button type="button" color="red" onClick={async () => {
                          setBusy(true);
                          setRemoved(null);
                          try {
                            setRemoved(await invoke<number>("clear_history", { transfers }));
                            setBackedUp(false);
                          } catch { setRemoved(-1); }
                          finally { setBusy(false); }
                        }}>{t.erase}</Button></AlertDialog.Action>
                      </Flex>
                    </AlertDialog.Content>
                  </AlertDialog.Root>
                </div>;
              })}
            </div>
            {removed !== null && <p role="status">{removed < 0 ? t.failed : t.removed + " · " + removed.toLocaleString(value.language)}</p>}
          </>}
        </div>
        {!validNetwork && <p className="inline-error" role="alert">{t.invalidPorts}</p>}
        {error && <p className="inline-error" role="alert">{t.failed} · <bdi>{error}</bdi></p>}
        <footer className="settings-actions">
          <Button type="button" variant="ghost" color="gray" title={t.reset} aria-label={t.reset}
            disabled={busy} onClick={() => patch({ theme: "system", language: "en", layout: "tabs",
              network: { udp: 47382, tcp: 47383, timeoutMs: 900 }, autoReceive: false,
              alwaysOnTop:false,calendar:"",wallpaper:"",compactList: false, hidePreviews: false, reduceMotion: false, accent: "indigo",
              searchWithF: false, emojiWithPeriod: false, attachWithO: false,
              sounds: { enabled: true, custom: {}, events: ["incomingMessage", "incomingFile", "transferComplete"] },
              statusAlerts: false, notifyWhenBusy: false, soundWhenBusy: false,
              ctrlEnter: false, hideTime: false, showDate: false, preserveSpaces: false, messageSize: "normal",
              autostart: false, startHidden: false, hideTray: false, minimizeToTray: false, doubleClickTray: false,
              disableNotifications: false, trayToggle: false, privateNotifications: false, downloadDirectory: null })}>
            <ResetIcon /><span>{t.reset}</span>
          </Button>
          <Button type="button" color="gray" variant="soft" disabled={busy} onClick={onClose}>{t.cancelSettings}</Button>
          <Button type="submit" className="primary" disabled={busy || !validNetwork || !value.name.trim()}>{t.save}</Button>
        </footer>
      </form>
  </main>;
}
