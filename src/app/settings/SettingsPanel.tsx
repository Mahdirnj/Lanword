import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AlertDialog, Button, Flex, Select, Switch, Tabs, TextArea, TextField } from "@radix-ui/themes";
import { CheckIcon, DesktopIcon, MoonIcon, ResetIcon, SunIcon } from "@radix-ui/react-icons";
import { chatFontSize, messageBubble, messageText, messageFooter } from "../ui";
import { LanguageSelect, ProfileFields } from "../Preferences";
import { strings } from "../strings";
import type { Settings, Snapshot } from "../types";
import { NetworkHealth, StorageUsage } from "./Diagnostics";
import { SoundSettings } from "./SoundSettings";

const sections = ["general", "account", "messages", "history", "alerts", "network", "files", "appearance", "hotkeys"] as const;
type Update = { current: string; latest: string; newer: boolean; arch: string; exe: boolean; msi: boolean };
type UpdateStatus = "checking" | "noRelease" | "limited" | "invalidRelease" | "offline";
const optionList = "mb-5";
const settingsLine = "flex items-center justify-between gap-3 min-h-11 [border-bottom:1px_solid_var(--line)] last:[border-bottom:none] text-[14px] leading-[1.45] px-0 py-[7px] [@media(max-width:355px)]:gap-1.5 [&_.rt-SwitchRoot]:flex-none [&_.rt-SelectTrigger]:text-[13px] [@media(max-width:355px)]:[&_.rt-SelectTrigger]:text-[12px]!";
const sectionTitle = "m-0 mb-1 text-[14px] font-bold text-accent-text";

export function SettingsPanel({ snapshot, value, onChange, onClose, onSave, onBackup, error }: {
  snapshot: Snapshot; error: string; value: Settings; onChange: (value: Settings) => void; onClose: () => void;
  onSave: (settings: Settings) => Promise<boolean>; onBackup: () => Promise<boolean>;
}) {
  const t = strings[value.language];
  const fa = value.language === "fa";
  const [busy, setBusy] = useState(false);
  const [tab, setTab] = useState<typeof sections[number]>("general");
  const [update, setUpdate] = useState<Update | UpdateStatus>();
  const [openFailed, setOpenFailed] = useState(false);
  const [backedUp, setBackedUp] = useState(false);
  const [removed, setRemoved] = useState<number | null>(null);
  const [folderError, setFolderError] = useState("");
  const patch = (fields: Partial<Settings>) => onChange({ ...value, ...fields });
  const { network } = value;
  const fontSize = chatFontSize(value.messageSize);
  const calendarLabel = fa ? "ØªÙ‚ÙˆÛŒÙ…" : "Calendar";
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
    "doubleClickTray" | "disableMessageBanners" | "disableNotifications" | "trayToggle" | "privateNotifications" |
    "statusAlerts" | "notifyWhenBusy" | "soundWhenBusy" | "autoReceive" |
    "alwaysOnTop" | "compactList" | "hidePreviews" | "reduceMotion" |
    "hideTime" | "showDate" | "ctrlEnter" | "preserveSpaces", inverted = false, disabled = false) =>
    <label className={`${settingsLine} cursor-pointer data-[disabled=true]:text-muted data-[disabled=true]:cursor-default`} data-disabled={disabled}>
      {label}<Switch size="2" disabled={disabled || busy} checked={value[key] !== inverted}
        onCheckedChange={checked => {
          if (key === "hideTray" && !checked) {
            patch({ hideTray: true, startHidden: false, minimizeToTray: false, trayToggle: false });
          } else patch({ [key]: checked !== inverted });
        }} />
    </label>;

  function shortcut(label: string, key: "searchWithF" | "ctrlEnter" | "emojiWithPeriod" | "attachWithO",
    primary: string, alternate: string) {
    return <div className={settingsLine}>{label}
      <Select.Root value={value[key] ? alternate : primary} onValueChange={choice => patch({ [key]: choice === alternate })}>
        <Select.Trigger dir="ltr" aria-label={label} />
        <Select.Content position="popper" sideOffset={5} align="end">
          {[primary, alternate].map(choice => <Select.Item key={choice} value={choice}><bdi dir="ltr">{choice}</bdi></Select.Item>)}
        </Select.Content>
      </Select.Root>
    </div>;
  }

  async function checkUpdate() {
    setOpenFailed(false);
    setUpdate("checking");
    try {
      setUpdate(await invoke<Update>("check_update"));
    } catch (reason) {
      setUpdate(reason === "noRelease" || reason === "limited" || reason === "invalidRelease" ? reason : "offline");
    }
  }

  async function openRelease(tag: string | null, installer: "exe" | "msi" | null = null) {
    setOpenFailed(false);
    try { await invoke("open_release", { tag, installer }); }
    catch { setOpenFailed(true); }
  }

  return <main className="preferences [@media(max-width:650px)]:grid-cols-[56px_minmax(0,1fr)] grid grid-cols-[196px_minmax(0,1fr)] h-full">
    <nav className="[@media(max-width:650px)]:px-1.5 [@media(max-width:650px)]:py-2.5 overflow-auto px-3 py-0 bg-canvas
      [border-inline-end:1px_solid_var(--line)]" aria-label={t.settings}>
      <h1 className="[@media(max-width:650px)]:hidden flex items-center m-0 h-16.5 flex-none text-[18px] font-[650] px-3.25">{t.settings}</h1>
      {sections.map(section => (
        <button className="flex items-center w-full gap-3 px-3 min-h-10 mb-1 rounded-lg text-[14px] font-medium text-muted
          [@media(max-width:650px)]:justify-center hover:bg-surface hover:text-ink aria-[current=page]:text-accent-text
          aria-[current=page]:bg-soft aria-[current=page]:font-bold" type="button" key={section} aria-current={tab === section ? "page" : undefined}
          title={t[section]} aria-label={t[section]} onClick={() => setTab(section)}>
          <img className="size-6.5 flex-none" src={`/art/settings/${section}.svg`} alt="" /><span className="[@media(max-width:650px)]:hidden">{t[section]}</span>
        </button>
      ))}
    </nav>
      <form className="[@media(max-width:650px)]:px-3 min-w-0 px-6.5 flex flex-col min-h-0 flex-1" onSubmit={async event => {
        event.preventDefault();
        setBusy(true);
        try {
          if (validNetwork && await onSave(value)) onClose();
        } finally { setBusy(false); }
      }}>
        <h2 className="flex items-center m-0 h-16.5 flex-none text-[21px] font-[650]">{t[tab]}</h2>
        <div className="settings-body has-[.profile-editor]:pb-1 flex-1 min-h-0 overflow-auto -mx-1.25 p-[0_5px_12px]
          motion-safe:animate-[enter_160ms_var(--ease)]" key={tab}>
          {tab === "account" && <>
            <ProfileFields value={value} username={snapshot.username} t={t} patch={patch} />
            <div className="[&_label]:grid [&_label]:gap-1.5 [&_label:last-child]:col-span-full [&_.rt-TextAreaRoot]:min-h-12
              [&_.rt-TextAreaRoot]:h-12 grid grid-cols-2 gap-2.25 my-[11px_4px]">
              {(["firstName", "lastName"] as const).map(field => <label key={field} className="text-[13px] font-semibold">{t[field]}
                <TextField.Root dir="auto" maxLength={40} value={value.personal[field]}
                  onChange={event => patch({ personal: { ...value.personal, [field]: event.target.value } })} />
              </label>)}
              <label className="text-[13px] font-semibold">{t.about}
                <TextArea dir="auto" rows={2} maxLength={160} value={value.personal.about}
                  onChange={event => patch({ personal: { ...value.personal, about: event.target.value } })} />
              </label>
            </div>
            <small className="text-muted text-[13px]">{t.sharedProfile}</small>
          </>}
          {tab === "general" && <>
            <section className="pb-4 text-[13px]">
              <Button type="button" variant="soft" loading={update === "checking"} disabled={busy || update === "checking"}
                onClick={checkUpdate}>{t.updates}</Button>
              <div role="status" className="mt-2 text-muted">
                {!update ? t.updateHint : typeof update === "string" ? t.updateStatus[update] : <>
                  {t.installedVersion} <bdi dir="ltr">{update.current}</bdi>
                  {update.newer ? <div className="mt-2 flex items-center gap-2 flex-wrap">
                    <strong className="text-ink">{t.newer} <bdi dir="ltr">{update.latest}</bdi></strong>
                    {update.exe || update.msi ? <>
                      <span>{t.downloadUpdate} <bdi>{update.arch}</bdi></span>
                      {(["exe", "msi"] as const).map(format => update[format] &&
                        <button key={format} type="button" className="text-accent-text font-medium underline underline-offset-4"
                          onClick={() => openRelease(update.latest, format)}>{format.toUpperCase()}</button>)}
                    </> : <button type="button" className="text-accent-text underline" onClick={() => openRelease(null)}>
                      {t.viewRelease}
                    </button>}
                  </div> : <span className="ms-2">{t.upToDate}</span>}
                </>}
              </div>
              {openFailed && <p className="text-danger" role="alert">{t.browserFailed}</p>}
            </section>
            <h3 className={sectionTitle}>{t.launch}</h3>
            <div className={optionList}>
              {toggle(t.startup, "autostart", false, snapshot.localTest)}
              {toggle(t.showWindow, "startHidden", true, value.hideTray)}
            </div>
            <h3 className={sectionTitle}>{t.tray}</h3>
            <div className={optionList}>
              {toggle(t.trayIcon, "hideTray", true)}
              {toggle(t.trayMin, "minimizeToTray", false, value.hideTray)}
              {toggle(t.trayClick, "doubleClickTray", true, value.hideTray)}
              {toggle(t.notify, "disableNotifications", true)}
              {toggle(t.trayToggle, "trayToggle", false, value.hideTray)}
            </div>
            <div className={settingsLine}><span>{t.language}</span>
              <LanguageSelect language={value.language} onChange={language => patch({ language })} label={t.language} />
            </div>
          </>}
          {tab === "appearance" && <>
            <div className="py-3.5 [border-bottom:1px_solid_var(--line)]">
              <strong className="block text-[13px] font-semibold">{t.theme}</strong>
              <div className="grid grid-cols-[repeat(3,1fr)] gap-2 mt-2.25" role="group" aria-label={t.theme}>
                {(["light", "dark", "system"] as const).map(theme => {
                  const Icon = theme === "light" ? SunIcon : theme === "dark" ? MoonIcon : DesktopIcon;
                  return <button key={theme} type="button" className="p-1.25 rounded-lg [border:1px_solid_var(--control)] hover:border-ring aria-pressed:border-accent-text
                    aria-pressed:[box-shadow:0_0_0_1px_var(--accent-text)]" aria-pressed={value.theme === theme}
                    onClick={() => patch({ theme })}>
                    <span className="grid gap-1.25 px-1.75 py-2.25 bg-(--preview-light) data-[theme=dark]:bg-(--preview-dark)
                      data-[theme=dark]:[&_i:first-child]:bg-(--preview-bubble)
                      data-[theme=system]:[background:linear-gradient(90deg,var(--preview-light)_50%,var(--preview-dark)_50%)] rounded-[7px]" data-theme={theme} aria-hidden="true"><i className="w-[60%] h-2.25 rounded-[7px] bg-white shadow-(--shadow-message)" /><i className="w-[60%] h-2.25 rounded-[7px] [justify-self:end] bg-mine shadow-(--shadow-message)" /></span>
                    <span className="flex items-center justify-center gap-1.25 text-[12px] mt-1.5"><Icon />{t[theme]}</span>
                  </button>;
                })}
              </div>
            </div>
            <div className={settingsLine}>{t.accent}
              <div className="flex gap-2.5 p-1.25" role="group" aria-label={t.accent}>
                {(["indigo", "teal", "violet", "blue"] as const).map(color =>
                  <button className="size-6.5 rounded-[50%] grid place-items-center text-white data-[color=indigo]:[background:var(--indigo-9)]
                    data-[color=teal]:[background:var(--teal-10)] data-[color=violet]:[background:var(--violet-9)]
                    data-[color=blue]:[background:var(--blue-10)] aria-pressed:[outline:2px_solid_var(--accent-text)]
                    aria-pressed:outline-offset-2" type="button" key={color} data-color={color} aria-label={t.colors[color]} title={t.colors[color]}
                    aria-pressed={value.accent === color} onClick={() => patch({ accent: color })}>
                    {value.accent === color && <CheckIcon />}
                  </button>)}
              </div>
            </div>
            {toggle(value.language === "fa" ? "Ù‡Ù…ÛŒØ´Ù‡ Ø±ÙˆÛŒ Ù¾Ù†Ø¬Ø±Ù‡â€ŒÙ‡Ø§ÛŒ Ø¯ÛŒÚ¯Ø±" : "Always on top","alwaysOnTop")}
            <div className={settingsLine}>{calendarLabel}
              <Select.Root value={value.calendar || "default"} onValueChange={v => patch({ calendar: v === "default" ? "" : v })}>
                <Select.Trigger aria-label={calendarLabel} />
                <Select.Content>
                  <Select.Item value="default">{fa ? "Ø¨Ø± Ø§Ø³Ø§Ø³ Ø²Ø¨Ø§Ù†" : "By language"}</Select.Item>
                  <Select.Item value="persian">{fa ? "Ø´Ù…Ø³ÛŒ" : "Persian"}</Select.Item>
                  <Select.Item value="gregory">{fa ? "Ù…ÛŒÙ„Ø§Ø¯ÛŒ" : "Gregorian"}</Select.Item>
                </Select.Content>
              </Select.Root>
            </div>
            <fieldset className="m-0 p-0 py-3 min-w-0 [border:0] [border-bottom:1px_solid_var(--line)]">
              <legend className="pt-3 px-0 font-semibold text-[13px]">{fa ? "Ù¾Ø³â€ŒØ²Ù…ÛŒÙ†Ù‡Ù” Ú¯ÙØªâ€ŒÙˆÚ¯Ùˆ" : "Chat background"}</legend>
              <div className="grid grid-cols-4 gap-2">
                {["", "dots", "grid", "tint"].map((wallpaper, index) =>
                  <button type="button" key={wallpaper} aria-pressed={(value.wallpaper || "") === wallpaper}
                    onClick={() => patch({ wallpaper })}
                    className="text-[12px] text-muted aria-pressed:text-accent-text aria-pressed:font-bold">
                    <span data-wallpaper={wallpaper} className="block h-12 mb-1 bg-canvas rounded-md [border:1px_solid_var(--control)] hover:border-ring
                      [[aria-pressed=true]>&]:border-ring [[aria-pressed=true]>&]:[box-shadow:0_0_0_1px_var(--ring)]" />
                    {(fa ? ["Ø³Ø§Ø¯Ù‡", "Ù†Ù‚Ø·Ù‡â€ŒØ§ÛŒ", "Ø´Ø¨Ú©Ù‡â€ŒØ§ÛŒ", "Ø±Ù†Ú¯ÛŒ"] : ["Plain", "Dots", "Grid", "Tint"])[index]}
                  </button>
                )}
              </div>
            </fieldset>
            {toggle(t.compactList, "compactList")}
            {toggle(t.hidePreviews, "hidePreviews")}
            {toggle(t.reduceMotion, "reduceMotion")}
          </>}
          {tab === "messages" && <>
            <div className={optionList}>
              <div className={settingsLine}><span>{t.layout}</span>
                <Select.Root value={value.layout} onValueChange={layout => patch({ layout: layout as Settings["layout"] })}>
                  <Select.Trigger aria-label={t.layout} /><Select.Content position="popper" sideOffset={5} align="end">
                    <Select.Item value="tabs">{t.tabs}</Select.Item><Select.Item value="separate">{t.separate}</Select.Item><Select.Item value="main">{t.main}</Select.Item>
                  </Select.Content>
                </Select.Root>
              </div>
              {toggle(t.ctrlSend, "ctrlEnter")}
              {toggle(t.trimEdges, "preserveSpaces", true)}
            </div>
            <div className={optionList}>
              {toggle(t.stamp, "hideTime", true)}
              {toggle(t.withDate, "showDate", false, value.hideTime)}
            </div>
            <label className={settingsLine}>
              {t.autoMessageSize}
              <Switch checked={value.messageSize === "auto"} disabled={busy}
                onCheckedChange={auto => patch({ messageSize: auto ? "auto" : 15 })} />
            </label>
            {typeof fontSize === "number" && <label className="grid gap-2 my-3">
              <span className="flex items-center justify-between">{t.messageSize}
                <bdi dir="ltr" className="tabular-nums text-accent-text font-semibold">{fontSize} px</bdi>
              </span>
              <input type="range" min={12} max={24} step={1} value={fontSize} aria-label={t.messageSize}
                className="m-0 w-full h-6 accent-accent cursor-pointer rounded-md focus-visible:outline-2 focus-visible:outline-ring" disabled={busy}
                onChange={event => patch({ messageSize: event.currentTarget.valueAsNumber })} />
            </label>}
            <div className="my-3 p-3 rounded-lg bg-canvas" data-wallpaper={value.wallpaper}>
              <article style={{ fontSize }} className={`${messageBubble} w-fit max-w-full bg-bubble [--caption:var(--muted)] rounded-es-[5px]`}>
                <p className={messageText}>{t.sample}</p>
                {!value.hideTime && <footer className={messageFooter}>{new Intl.DateTimeFormat(value.language, {
                  timeStyle: "short", dateStyle: value.showDate ? "short" : undefined,
                }).format(new Date().setHours(9, 45))}</footer>}
              </article>
            </div>
          </>}
          {tab === "alerts" && <Tabs.Root dir={value.language === "fa" ? "rtl" : "ltr"} defaultValue="notifications" className="[&_.rt-TabsList]:mb-4 [&_.rt-TabsTrigger]:text-[14px]">
            <Tabs.List aria-label={t.alerts}>
              <Tabs.Trigger value="notifications">{t.notifications}</Tabs.Trigger>
              <Tabs.Trigger value="sounds">{t.soundTab}</Tabs.Trigger>
            </Tabs.List>
            <Tabs.Content value="notifications" className={optionList}>
              {toggle(t.notify, "disableNotifications", true)}
              {toggle(t.messageBanners, "disableMessageBanners", true)}
              {toggle(t.privacy, "privateNotifications", false, value.disableNotifications && value.disableMessageBanners)}
              {toggle(t.statusAlerts, "statusAlerts", false, value.disableNotifications)}
              {toggle(t.quietBusy, "notifyWhenBusy", true, value.disableNotifications && value.disableMessageBanners)}
            </Tabs.Content>
            <Tabs.Content value="sounds">
              <div className="[border:1px_solid_transparent] rounded-lg px-3.75 bg-canvas mb-4.5">
                <label className={`${settingsLine} cursor-pointer data-[disabled=true]:text-muted data-[disabled=true]:cursor-default`}><strong>{t.sounds}</strong>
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
            <h3 className="mt-5.5 mb-2 text-[14px] font-semibold text-muted">{t.connection}</h3>
            <div className={optionList}>
              {(["timeoutMs", "udp", "tcp"] as const).map(field => {
                const fixed = snapshot.localTest && field !== "timeoutMs";
                return <label className={`${settingsLine} cursor-pointer data-[disabled=true]:text-muted data-[disabled=true]:cursor-default`} key={field}>{t[field]}
                  <TextField.Root type="number" dir="ltr" className="has-[input:read-only]:bg-subtle has-[input:read-only]:[box-shadow:none] has-[input:read-only]:text-muted w-27 flex-none" readOnly={fixed}
                    min={field === "timeoutMs" ? 250 : 1024} max={field === "timeoutMs" ? 10000 : 65535}
                    value={fixed ? snapshot.activeNetwork[field] : network[field] || ""}
                    onChange={event => patch({ network: { ...network, [field]: Number(event.target.value) } })} />
                </label>;
              })}
            </div>
            <p className="text-muted text-[13px] leading-[1.65] my-[10px_14px]">{snapshot.localTest ? t.testPorts : t.portHint}</p>
            {validNetwork && (network.timeoutMs !== snapshot.activeNetwork.timeoutMs || (!snapshot.localTest &&
              (network.udp !== snapshot.activeNetwork.udp || network.tcp !== snapshot.activeNetwork.tcp))) &&
              <p role="status" className="text-muted text-[13px] leading-[1.65] my-[10px_14px]">{t.restartNetwork}</p>}
          </>}
          {tab === "hotkeys" && <>
            <h3 className={sectionTitle}>{t.listKeys}</h3>
            <div className={optionList}>
              {shortcut(t.searchKey, "searchWithF", "Ctrl + K", "Ctrl + F")}
            </div>
            <h3 className={sectionTitle}>{t.composerKeys}</h3>
            <div className={optionList}>
              {shortcut(t.sendKey, "ctrlEnter", "Enter", "Ctrl + Enter")}
              <div className={settingsLine}>{t.newline}<kbd className="px-1.75 py-0.75 bg-subtle [border:1px_solid_var(--line)] rounded-md" dir="ltr">{value.ctrlEnter ? "Enter" : "Shift + Enter"}</kbd></div>
              {shortcut(t.emoji, "emojiWithPeriod", "Ctrl + Shift + E", "Ctrl + .")}
              {shortcut(t.directFile, "attachWithO", "Ctrl + Shift + A", "Ctrl + O")}
            </div>
          </>}
          {tab === "files" && <>
            <div className={optionList}>
              {toggle(t.autoReceive, "autoReceive")}
              <p className="text-muted text-[13px] leading-[1.65] my-[10px_14px]">{t.autoHint}</p>
            </div>
            <section className="py-3 [border-bottom:1px_solid_var(--line)]" aria-label={t.downloadFolder}>
              <strong>{t.downloadFolder}</strong>
              <p className="m-[4px_0_8px] text-muted text-[13px]">{t.downloadFolderNote}</p>
              <code className="block p-2 text-[12px] text-left bg-subtle rounded-lg wrap-anywhere select-all" dir="ltr">{displayDirectory}</code>
              <div className="flex flex-wrap items-center gap-2.5 mbs-2.5">
                <Button type="button" variant="soft" disabled={busy} onClick={() => void chooseFolder()}>{t.chooseFolder}</Button>
                <Button type="button" variant="soft" color="gray" disabled={busy} onClick={async () => {
                  setFolderError("");
                  try { await invoke("view_downloads", { directory: value.downloadDirectory }); }
                  catch (reason) { setFolderError(String(reason)); }
                }}>{t.viewDownloads}</Button>
                {value.downloadDirectory && <Button type="button" variant="ghost" color="gray" disabled={busy}
                  onClick={() => { patch({ downloadDirectory: null }); setFolderError(""); }}>{t.restoreDefault}</Button>}
              </div>
              {folderError && <p className="inline-error" role="alert">{t.failed} Â· <bdi>{folderError}</bdi></p>}
            </section>
          </>}
          {tab === "history" && <>
            <StorageUsage language={value.language} key={removed} />
            <h3 className={sectionTitle}>{t.storage}</h3>
            <code className="block p-2 text-[12px] text-left bg-subtle rounded-lg wrap-anywhere select-all" dir="ltr">{snapshot.historyDirectory}</code>
            <div className="my-[14px_24px]">
            <p className="text-muted text-[13px] leading-[1.6] my-2.5">{t.backupNote}</p>
            <Button type="button" variant="soft" disabled={busy} onClick={async () => {
              setBusy(true);
              try { setBackedUp(await onBackup()); } finally { setBusy(false); }
            }}>{t.backup}</Button>
            {backedUp && <p role="status">{t.backupDone}</p>}
            </div>
            <div className={optionList}>
              {[false, true].map(transfers => {
                const label = transfers ? t.cleanFiles : t.cleanText;
                return <div key={label} className={settingsLine}>{label}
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
            {removed !== null && <p role="status">{removed < 0 ? t.failed : t.removed + " Â· " + removed.toLocaleString(value.language)}</p>}
          </>}
        </div>
        {!validNetwork && <p className="inline-error" role="alert">{t.invalidPorts}</p>}
        {error && <p className="inline-error" role="alert">{t.failed} Â· <bdi>{error}</bdi></p>}
        <footer className="items-center px-0 py-3.5 [&>button:first-child]:me-auto [&>button:first-child]:text-muted
          [&>button:first-child]:text-[13px] flex justify-end gap-2 [border-top:1px_solid_var(--line)]">
          <Button type="button" variant="ghost" color="gray" title={t.reset} aria-label={t.reset}
            disabled={busy} onClick={() => patch({ theme: "system", language: "en", layout: "tabs",
              network: { udp: 47382, tcp: 47383, timeoutMs: 900 }, autoReceive: false,
              alwaysOnTop:false,calendar:"",wallpaper:"",compactList: false, hidePreviews: false, reduceMotion: false, accent: "indigo",
              searchWithF: false, emojiWithPeriod: false, attachWithO: false,
              sounds: { enabled: true, custom: {}, events: ["incomingMessage", "incomingFile", "transferComplete"] },
              statusAlerts: false, notifyWhenBusy: false, soundWhenBusy: false,
              ctrlEnter: false, hideTime: false, showDate: false, preserveSpaces: false, messageSize: "auto",
              autostart: false, startHidden: false, hideTray: false, minimizeToTray: false, doubleClickTray: false,
              disableNotifications: false, disableMessageBanners: false, trayToggle: false, privateNotifications: false, downloadDirectory: null })}>
            <ResetIcon /><span className="[@media(max-width:540px)]:hidden">{t.reset}</span>
          </Button>
          <Button type="button" color="gray" variant="soft" disabled={busy} onClick={onClose}>{t.cancelSettings}</Button>
          <Button type="submit" className="primary" disabled={busy || !validNetwork || !value.name.trim()}>{t.save}</Button>
        </footer>
      </form>
  </main>;
}
