import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Button, Spinner, Theme } from "@radix-ui/themes";
import { Cross2Icon } from "@radix-ui/react-icons";
import { Chat } from "./Chat";
import { Directory } from "./Directory";
import { Onboarding } from "./Preferences";
import { SettingsPanel } from "./settings/SettingsPanel";
import { strings } from "./strings";
import { PUBLIC_CHAT, type Message, type Settings, type Snapshot } from "./types";
import { ToolButton } from "./ui";

const initialPeer = new URLSearchParams(location.search).get("peer");
const settingsWindow = new URLSearchParams(location.search).has("settings");
const chatWindow = Boolean(initialPeer);
const clock = () => window.matchMedia("(prefers-color-scheme: dark)");

export default function App() {
  const [banner,setBanner]=useState<[string,string,string]>();
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [peer, setPeer] = useState(initialPeer);
  const [tabs, setTabs] = useState(initialPeer ? [initialPeer] : []);
  const tabsRef = useRef(tabs);
  tabsRef.current = tabs;
  const [messages, setMessages] = useState<Message[]>([]);
  const [loadedPeer, setLoadedPeer] = useState<string | null>(null);
  const [chatOpenCount, setChatOpenCount] = useState(0);
  const [limit, setLimit] = useState(60);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  useEffect(() => {
    if (!peer) return;
    let active = true;
    void invoke<string>("draft", { peer }).then(text => {
      if (active && text) setDrafts(old => peer in old ? old : { ...old, [peer]: text });
    }).catch(reason => setError(String(reason)));
    return () => { active = false; };
  }, [peer]);
  const [query, setQuery] = useState("");
  const [preferences, setPreferences] = useState<Settings>();
  const [setupLanguage, setSetupLanguage] = useState<Settings["language"]>();
  const [systemDark, setSystemDark] = useState(() => clock().matches);
  const [error, setError] = useState("");
  const revealedChat = useRef(false);
  const generation = useRef(0);
  const request = useRef(0);
  const applied = useRef(0);
  const position = useRef({ peer, limit });
  position.current = { peer, limit };
  const language = preferences?.language ?? setupLanguage ?? snapshot?.settings.language ?? "en";
  const t = strings[language];
  const display = preferences ?? snapshot?.settings;
  const settingTheme = display?.theme ?? "system";
  const mode = settingTheme === "system" ? (systemDark ? "dark" : "light") : settingTheme;
  const direction = language === "fa" ? "rtl" : "ltr";
  const conversation = snapshot?.conversations.find(item => item.contact.id === peer);
  const unavailableRoom = Boolean(peer?.startsWith("room-") && loadedPeer === peer && !conversation);
  const visibleTabs = tabs.filter(id => !id.startsWith("room-") || snapshot?.conversations.some(item => item.contact.id === id));

  const mainWindow=!chatWindow && !settingsWindow;
  const unread = snapshot && snapshot.publicUnread + snapshot.conversations.reduce((n,c)=>n+c.unread,0);
  useEffect(()=>{
    if(!mainWindow || unread === undefined) return;
    const pixels:number[]=[];
    if(unread){
      const canvas=document.createElement("canvas");
      canvas.width=canvas.height=32;
      const ctx=canvas.getContext("2d")!;
      ctx.fillStyle="#c72545";
      ctx.beginPath(); ctx.arc(16,16,16,0,Math.PI*2); ctx.fill();
      ctx.fillStyle="white";ctx.textAlign="center";ctx.textBaseline="middle";
      ctx.font="bold "+(unread>99?15:unread>9?20:24)+"px Segoe UI";
      ctx.fillText(unread>99?"99+":String(unread),16,15);
      pixels.push(...ctx.getImageData(0,0,32,32).data);
    }
    void invoke("badge",{pixels}).catch(console.error);
  },[mainWindow,unread]);

  useEffect(()=>{
    const clear=listen<string>("lanword-clear",({payload})=>setDrafts(old=>({...old,[payload]:""})));
    const notify=!settingsWindow && listen<[string,string,string]>("lanword-banner",({payload})=>{
      if(!document.hidden && (mainWindow || document.hasFocus())) setBanner(payload);
    });
    return ()=>{void clear.then(fn=>fn());if(notify)void notify.then(fn=>fn());};
  },[mainWindow]);
  useEffect(()=>{
    if(!banner)return;
    const timer=setTimeout(()=>setBanner(undefined),4600);
    return ()=>clearTimeout(timer);
  },[banner]);

  const timelineRequest = useRef(0);
  const refresh = useCallback(async (changed?: string) => {
    const current = position.current;
    // Overlapping updates need a complete snapshot so a later result includes both changes.
    const only = changed && changed !== "directory" && applied.current > 0 && applied.current === request.current
      ? changed : null;
    const id = ++request.current;
    const epoch = generation.current;
    try {
      const load = current.peer && (!changed || changed === current.peer);
      if (load) timelineRequest.current = id;
      const [data, timeline] = await Promise.all([
        invoke<Snapshot>("snapshot", { only }),
        load ? invoke<Message[]>("timeline", current) : Promise.resolve(null),
      ]);
      if (epoch !== generation.current) return;
      if (id > applied.current) {
        applied.current = id;
        setSnapshot(previous => {
          if (!previous || !only) return data;
          const conversations = previous.conversations.filter(item => item.contact.id !== only);
          return { ...data, conversations: conversations.concat(data.conversations) };
        });
        if (settingsWindow) setPreferences(current => current ?? data.settings);
      }
      if (timeline && timelineRequest.current === id && current.peer === position.current.peer && current.limit === position.current.limit) {
        if (!document.documentElement.hasAttribute("data-reduce-motion") && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
          const ids = new Set(timeline.map(message=>message.id));
          const removed = Array.from(document.querySelectorAll<HTMLElement>(".message-row[data-message]"))
            .filter(row=>!ids.has(row.dataset.message!));
          if (removed.length === 1) {
            const row = removed[0];
            const rect = row.getBoundingClientRect();
            const copy = row.cloneNode(true) as HTMLElement;
            copy.inert = true;
            copy.removeAttribute("data-message");
            Object.assign(copy.style, { position:"fixed", top:rect.top+"px", left:rect.left+"px", width:rect.width+"px", pointerEvents:"none" });
            document.querySelector(".shell")?.append(copy);
            const exit = copy.animate([{opacity:1},{opacity:0,transform:"translateY(-5px) scale(.96)"}],{duration:160,easing:"ease-out"});
            exit.onfinish = exit.oncancel = () => copy.remove();
          }
        }
        setMessages(timeline);
        setLoadedPeer(current.peer);
      }
    } catch (reason) {
      if (epoch === generation.current && id === request.current) setError(String(reason));
    }
  }, []);

  const action = useCallback(async (command: string, args?: Record<string, unknown>) => {
    setError("");
    try {
      const result = await invoke(command, args);
      if (!["send_message", "send_shared", "offer_file", "decide_file", "preference"].includes(command)) {
        await refresh();
      }
      return result !== false;
    } catch (reason) {
      setError(String(reason));
      return false;
    }
  }, [refresh]);

  const selection = useRef(0);
  const select = useCallback(async (id: string | null) => {
    const ticket = ++selection.current;
    if (position.current.peer === id) {
      if (id !== null) {
        setChatOpenCount(count => count + 1);
        void refresh();
      }
      return;
    }
    // Swap the conversation and its first page together, even on rapid tab switches.
    try {
      const timeline = id ? await invoke<Message[]>("timeline", { peer: id, limit: 60 }) : [];
      if (ticket !== selection.current) return;
      setPeer(id); setLoadedPeer(id); setMessages(timeline); setLimit(60);
    } catch (reason) {
      if (ticket === selection.current) setError(String(reason));
    }
  }, [refresh]);

  useEffect(() => {
    const media = clock();
    const change = (event: MediaQueryListEvent) => setSystemDark(event.matches);
    media.addEventListener("change", change);
    return () => media.removeEventListener("change", change);
  }, []);

  useLayoutEffect(() => {
    document.documentElement.lang = language;
    document.documentElement.dir = direction;
    document.documentElement.dataset.theme = mode;
    document.documentElement.dataset.accent = display?.accent ?? "indigo";
    document.documentElement.toggleAttribute("data-reduce-motion", Boolean(display?.reduceMotion));
  }, [language, direction, mode, display?.accent, display?.reduceMotion]);

  const chatCanBeShown = Boolean(snapshot || error);
  useEffect(() => {
    if ((!chatWindow && !settingsWindow) || !chatCanBeShown || revealedChat.current) return;
    // Hidden WebViews can suspend animation frames, so reveal after the themed React commit.
    const timer = window.setTimeout(() => {
      revealedChat.current = true;
      void invoke("show_ready_chat").catch(reason => setError(String(reason)));
    }, 0);
    return () => window.clearTimeout(timer);
  }, [chatCanBeShown]);

  useEffect(() => {
    let active = true;
    let release: (() => void) | undefined;
    generation.current += 1;
    void refresh();
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onFocus);
    let batch: number | undefined;
    let pending: string | undefined;
    void listen<string | null>("lanword-change", ({ payload }) => {
      if (!active || (!mainWindow && document.hidden)) return;
      if (chatWindow && payload && payload !== "directory" && payload !== position.current.peer && !tabsRef.current.includes(payload)) return;
      // Merge bursts of messages and ACKs without delaying the next batch.
      if (batch !== undefined) {
        if (pending !== payload) pending = undefined;
        return;
      }
      pending = payload ?? undefined;
      batch = window.setTimeout(() => {
        batch = undefined;
        void refresh(pending);
      }, 16);
    }).then(unlisten => {
      if (active) { release = unlisten; void refresh(); } else unlisten();
    }).catch(() => undefined);
    return () => {
      active = false;
      generation.current += 1;
      clearTimeout(batch);
      release?.();
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onFocus);
    };
  }, [refresh]);

  useEffect(() => {
    let active = true;
    let release: (() => void) | undefined;
    if (settingsWindow) return;
    void listen<string>("lanword-open-chat", event => {
      const id = event.payload;
      if (chatWindow) setTabs(current => current.includes(id) ? current : [...current, id]);
      select(id);
    }).then(unlisten => { if (active) release = unlisten; else unlisten(); }).catch(() => undefined);
    return () => { active = false; release?.(); };
  }, [select]);

  useEffect(() => {
    void invoke("active_chat", { peer }).then(() => refresh()).catch(reason => setError(String(reason)));
  }, [peer, limit, refresh]);

  useEffect(() => {
    if (!unavailableRoom || !peer) return;
    const remaining = tabs.filter(id => id !== peer);
    setTabs(remaining);
    const fallback = remaining.filter(id => !id.startsWith("room-") ||
      snapshot?.conversations.some(item => item.contact.id === id)).pop();
    if (chatWindow && !fallback) {
      void invoke("close_chat_window").catch(reason => setError(String(reason)));
    }
    select(fallback ?? null);
  }, [peer, select, snapshot, tabs, unavailableRoom]);

  function open(id: string) {
    if (id !== PUBLIC_CHAT && snapshot?.settings.layout === "main") select(id);
    else void action("open_chat", { peer: id });
  }

  function closeTab(id: string) {
    const remaining = tabs.filter(tab => tab !== id);
    setTabs(remaining);
    if (id === peer) select(visibleTabs.filter(tab => tab !== id).pop() ?? null);
  }

  return <Theme appearance={mode} accentColor={display?.accent ?? "indigo"} grayColor="slate" radius="medium">
    <div className="shell flex flex-col min-h-0 h-dvh overflow-hidden relative">
      {banner && <div className="absolute z-30 [inset:9px_10px_auto] flex items-center px-4 py-2.5 gap-2 text-ink bg-surface rounded-[12px]
        [border:1px_solid_var(--line)] [box-shadow:0_6px_24px_#0002] animate-[enter_170ms_var(--ease)]" role="status">
        <button className="flex-1 min-w-0 text-start" onClick={()=>{if(mainWindow)open(banner[0]);else void action("open_chat",{peer:banner[0]});setBanner(undefined);}}><strong className="truncate block text-[13px]" dir="auto">{banner[1]}</strong><span className="truncate block text-[13px] text-muted" dir="auto">{banner[2]}</span></button>
        <ToolButton label={t.close} onClick={()=>setBanner(undefined)}><Cross2Icon/></ToolButton>
      </div>}
      {error && !preferences && <div className="absolute z-3 inset-x-3 top-2.5 rounded-[12px] [box-shadow:0_3px_20px_#11183b24] flex items-center
        justify-between gap-2 flex-none px-4 py-1.5 max-h-[25vh] overflow-auto bg-soft text-[13px]
        data-[error=true]:text-danger motion-safe:animate-[enter_230ms_var(--ease)]" data-error="true" role="alert">
        <span><strong>{t.failed}</strong><small className="block wrap-anywhere" dir="auto">{error === "no public recipients" ? t.noAvailable : error}</small></span>
        <ToolButton label={t.close} onClick={() => setError("")}><Cross2Icon /></ToolButton>
      </div>}
      {!snapshot && <div className="m-auto flex items-center gap-3 text-muted">
        {error ? <Button variant="soft" onClick={() => { setError(""); void refresh(); }}>{t.retry}</Button> : <><Spinner />{t.loading}</>}
      </div>}
      {snapshot && !snapshot.settings.name && <Onboarding snapshot={snapshot}
        language={language} onLanguage={setSetupLanguage} onSave={async settings => {
          const saved = await action("set_settings", { settings });
          if (saved) setSetupLanguage(undefined);
          return saved;
        }} />}
      {snapshot?.settings.name && !chatWindow && !settingsWindow && !peer &&
        <Directory snapshot={snapshot} t={t} open={open} onSettings={() => void action("open_settings")}
          query={query} onQuery={setQuery} onChanged={() => void refresh()} onPresence={value => void action("set_presence", { value })} />}
      {snapshot?.settings.name && chatWindow && visibleTabs.length > 1 && <div className="flex [padding:6px_9px_0] gap-[5px] bg-canvas overflow-x-auto flex-none" aria-label={t.chats}>
        {visibleTabs.map(id => <div key={id} className="[&_.rt-IconButton]:size-[25px] [&_.rt-IconButton_svg]:size-[13px] flex items-center flex-none pe-1
          [border-radius:9px_9px_0_0] text-muted data-[active=true]:bg-surface data-[active=true]:text-ink" data-active={id === peer}>
          <button className="truncate px-[11px] py-2 text-[13px] max-w-37.5" type="button" aria-pressed={id === peer} onClick={() => select(id)} dir="auto">
            {snapshot.conversations.find(item => item.contact.id === id)?.contact.name || (id.startsWith("room-") ? t.chatRoom : t.conversation)}
          </button>
          <ToolButton label={t.close} onClick={() => closeTab(id)}><Cross2Icon /></ToolButton>
        </div>)}
      </div>}
      {unavailableRoom && <p className="m-auto flex items-center gap-3 text-muted" role="status">{t.roomUnavailable}</p>}
      {snapshot?.settings.name && peer && !unavailableRoom && <Chat key={peer} peer={peer} messages={messages} openCount={chatOpenCount} settings={snapshot.settings} t={t} action={action}
        conversation={conversation} conversations={snapshot.conversations} onChanged={() => void refresh()}
        publicCount={1 + snapshot.conversations.filter(item => item.sharedChats).length}
        onBack={chatWindow ? undefined : () => select(null)}
        onLoad={depth => setLimit(value => depth ? Math.max(depth, value) : value + 60)} canLoad={messages.length >= limit}
        draft={drafts[peer] ?? ""} onDraft={value => {
          setDrafts(current => ({ ...current, [peer]: value }));
          void invoke("draft", { peer, text: value }).catch(reason => setError(String(reason)));
        }} />}
      {snapshot && preferences && <SettingsPanel snapshot={snapshot} value={preferences} onChange={setPreferences} onClose={() => void invoke("close_chat_window").catch(reason => setError(String(reason)))} error={error}
        onSave={settings => action("set_settings", { settings })} onBackup={() => action("backup")} />}
    </div>
  </Theme>;
}
