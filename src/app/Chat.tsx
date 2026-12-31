import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { EmojiPicker } from "./Media";
import { ChatGallery, RoomLibrary, fileSize } from "./FileTabs";
import { TransferMeter } from "./TransferMeter";
import { ChatOptionDialog, type ChatOption } from "./ChatOptions";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AlertDialog, Button, DropdownMenu, Popover, Tooltip } from "@radix-ui/themes";
import {
  ArrowLeftIcon, ArrowDownIcon, ArrowTopLeftIcon, CheckIcon, ClockIcon, DotsHorizontalIcon,
  EyeOpenIcon, FileIcon, PaperPlaneIcon, Cross2Icon, SpeakerOffIcon,
} from "@radix-ui/react-icons";
import { PUBLIC_CHAT, type Conversation, type Message, type Settings } from "./types";
import type { Strings } from "./strings";
import { chatFontSize, messageBubble, messageText, messageFooter, Empty, GroupAvatar, ProfileAvatar, ToolButton, TypingIndicator } from "./ui";
import { MessageDialog, MessageMenu, messageLabels, type Panel } from "./MessageTools";
import { MagnifyingGlassIcon, DrawingPinIcon, CalendarIcon } from "@radix-ui/react-icons";
import { RecipientDialog } from "./RecipientDialog";

type Action = (command: string, args?: Record<string, unknown>, notice?: string) => Promise<boolean>;
function Attachment({ message, chat, peer, t, action, view, fa }: { chat:string; fa:boolean; view:()=>void; message: Message; peer: string; t: Strings; action: Action }) {
  const [image, setImage] = useState<string | null>(null);
  const [working, setWorking] = useState(false);
  const { file, transfer, outgoing, id } = message;
  const ready = transfer === "complete";
  const canPreview = (outgoing || ready) && file?.mime.startsWith("image/") && file.size <= 4 * 1024 * 1024;
  useEffect(() => {
    if (!canPreview) return;
    let active = true;
    void invoke<string | null>("preview", { peer, id, outgoing })
      .then(url => { if (active) setImage(url); }).catch(() => undefined);
    return () => { active = false; };
  }, [canPreview, peer, id, outgoing]);
  if (!file || !transfer) return null;
  const sharedUpload = outgoing && (chat === PUBLIC_CHAT || chat.startsWith("room-"));
  const size = fileSize(file.size);
  const decide = async (decision: string) => {
    setWorking(true);
    try { await action("decide_file", { peer, id, outgoing, decision }); } finally { setWorking(false); }
  };
  const open = () => void action("open_attachment", { peer, id, outgoing });
  return <div className="min-w-0 data-[ready=true]:cursor-pointer" data-ready={ready} onDoubleClick={event => {
    if (ready && !(event.target as Element).closest("button")) open();
  }}>
    {image && <button className="cursor-zoom-in block max-w-full" type="button" onClick={view}><img className="max-w-full max-h-38.75 object-contain rounded-[7px] mb-1.75" src={image} alt={file.name} /></button>}
    <div className="flex items-center gap-2">
      <span className="[&_svg]:size-4 size-8 rounded-lg flex-none grid place-items-center bg-subtle text-accent-text"><FileIcon /></span>
      <div className="flex-1 min-w-0">
        <strong className="line-clamp-2 text-[max(12px,0.9em)] font-semibold leading-[1.4]" dir="auto" title={file.name}>{file.name}</strong>
        <small className="block text-[max(11px,0.8em)] text-(--caption)"><bdi>{size}</bdi></small>
      </div>
      {ready && <div className="flex items-center flex-none ps-1 [border-inline-start:1px_solid_var(--control)]">
        <Tooltip className="file-tooltip" content={t.showFile} sideOffset={7} delayDuration={350}>
          <button className="size-8 grid place-items-center flex-[0_0_32px] text-ink rounded-[7px]
            [:hover,:focus-visible]:text-accent-text [:hover,:focus-visible]:bg-soft [&_svg]:size-4" type="button" aria-label={t.showFile} onClick={open}>
            <EyeOpenIcon aria-hidden="true" />
          </button>
        </Tooltip>
        <Tooltip className="file-tooltip" content={t.revealFile} sideOffset={7} delayDuration={350}>
          <button className="size-8 grid place-items-center flex-[0_0_32px] text-ink rounded-[7px]
            [:hover,:focus-visible]:text-accent-text [:hover,:focus-visible]:bg-soft [&_svg]:size-4" type="button" aria-label={t.revealFile}
            onClick={() => void action("reveal_file", { peer, id, outgoing })}>
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M2 12.5V4a1 1 0 0 1 1-1h3l1.5 1.5H13a1 1 0 0 1 1 1v1" />
              <path d="M3 13.5h8.5a1 1 0 0 0 .94-.66l1.59-4.25a.75.75 0 0 0-.7-1.02H4.4a1 1 0 0 0-.94.66l-1.4 3.92A1 1 0 0 0 3 13.5Z" />
            </svg>
          </button>
        </Tooltip>
      </div>}
    </div>
    {transfer==="accepted" || sharedUpload
      ? <TransferMeter chat={chat} id={id} outgoing={outgoing} progress={message.progress} size={file.size} fa={fa} label={t.accepted} sharedUpload={sharedUpload}/>
      : !ready && <div className="text-[max(11px,0.8em)] text-(--caption) mx-0 my-2 [&_progress]:block [&_progress]:w-full [&_progress]:mt-1.5 [&_progress]:accent-accent">{t[transfer]}</div>}
    {!ready && <div className="[&_.rt-Button]:min-h-6.75 [&_.rt-Button]:px-2 [&_.rt-Button]:rounded-md [&_.rt-Button]:m-0 flex
      flex-wrap items-center gap-1.25 mbs-1.75 empty:hidden">
      {!outgoing && transfer === "offered" && <>
        <Button size="1" disabled={working} onClick={() => void decide("accepted")}>{t.accept}</Button>
        <Button size="1" variant="soft" color="gray" disabled={working} onClick={() => void decide("rejected")}>{t.reject}</Button>
      </>}
      {(transfer === "accepted" || (outgoing && transfer === "offered")) &&
        <Button size="1" variant="soft" color="gray" disabled={working} onClick={() => void decide("cancelled")}>{t.cancel}</Button>}
    </div>}
  </div>;
}

export function Chat({ conversation, conversations, peer, messages, openCount, settings, t, action, onBack, onLoad, canLoad, draft, onDraft, publicCount, onChanged }: {
  conversation?: Conversation; peer: string; messages: Message[]; openCount: number; settings: Settings; t: Strings;
  action: Action; onBack?: () => void; onLoad: (depth?: number) => void; canLoad: boolean; draft: string; onDraft: (value: string) => void;
  publicCount: number;
  conversations: Conversation[];
  onChanged: () => void;
}) {
  const [pasteFailed,setPasteFailed] = useState(false);
  const [panel,setPanel] = useState<Panel>();
  const [target,setTarget] = useState<string>();
  const [highlight,setHighlight] = useState<string>();
  const labels = messageLabels[settings.language];
  const list = useRef<HTMLDivElement>(null);
  const atBottom = useRef(true);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const emojiCaret = useRef<number | null>(null);
  const [showJump, setShowJump] = useState(false);
  const tooLong = new TextEncoder().encode(settings.preserveSpaces ? draft : draft.trim()).length > 16000;
  const latest = messages[messages.length - 1];
  const latestKey = latest ? `${latest.outgoing}-${latest.id}` : null;
  const initialLast = useRef(latestKey);
  const [responding, setResponding] = useState<Message | null>(null);
  const [sending, setSending] = useState(false);
  const [attaching, setAttaching] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [option,setOption]=useState<ChatOption>();
  const [library,setLibrary]=useState(false);
  const [gallery,setGallery]=useState<string>();
  const fa=settings.language==="fa";
  const calendar=settings.calendar || undefined;
  const [unreadStart,setUnreadStart] = useState(()=>messages.find(m=>!m.outgoing && m.delivery==="delivered")?.id);
  useEffect(()=>{
    if(!document.hasFocus() && messages.some(m=>!m.outgoing && m.delivery==="delivered")){
      setUnreadStart(messages.find(m=>!m.outgoing && m.delivery==="delivered")?.id);
    }
  },[messages]);
  const [emojiOpen, setEmojiOpen] = useState(false);
  const [submitted, setSubmitted] = useState(new Set<string>());
  const [editing, setEditing] = useState<(NonNullable<Conversation["roomManagement"]> & { id: string; name: string })>();
  const [confirm, setConfirm] = useState<"delete" | "leave">();
  const [managing, setManaging] = useState(false);
  const [manageError, setManageError] = useState(false);
  const date = new Intl.DateTimeFormat(settings.language, { calendar, dateStyle: "medium" });
  const time = new Intl.DateTimeFormat(settings.language, { calendar, timeStyle: "short", dateStyle: settings.showDate ? "short" : undefined });
  const presence = conversation?.presence ?? "offline";
  const person = conversation?.contact;
  const isPublic = peer === PUBLIC_CHAT;
  const alone = isPublic && publicCount < 2;
  const shared = isPublic || peer.startsWith("room-");
  const title = isPublic ? t.publicChat : person?.name || (shared ? t.chatRoom : t.conversation);

  useLayoutEffect(() => {
    if (emojiCaret.current === null) return;
    textarea.current?.setSelectionRange(emojiCaret.current, emojiCaret.current);
    emojiCaret.current = null;
  }, [draft]);

  const fontSize = chatFontSize(settings.messageSize);
  const virtual = useVirtualizer({
    count: messages.length,
    getScrollElement: () => list.current,
    getItemKey: index => messages[index].id + String(messages[index].outgoing),
    estimateSize: index => messages[index].file ? 110 : 66,
    anchorTo: "end",
    followOnAppend: true,
    overscan: 6,
    paddingStart: canLoad ? 52 : 15,
    paddingEnd: 15,
    gap: 7,
  });
  useLayoutEffect(() => {
    if (!target) return;
    const index = messages.findIndex(m => m.id === target);
    if (index < 0) return;
    virtual.scrollToIndex(index, { align: "center" });
    setHighlight(target);
    setTarget(undefined);
  }, [target, messages, virtual]);
  useEffect(() => {
    if (!highlight) return;
    const timer = setTimeout(() => setHighlight(undefined), 2000);
    return () => clearTimeout(timer);
  }, [highlight]);

  const rows = virtual.getVirtualItems();
  const visible = rows.find(r=>r.end > (virtual.scrollOffset ?? 0));
  const firstRow = rows[0]?.index;
  const lastRow = rows[rows.length - 1]?.index;

  useLayoutEffect(() => {
    atBottom.current = true;
    if (latestKey) virtual.scrollToEnd();
    setShowJump(false);
  }, [latestKey, openCount, virtual]);

  useLayoutEffect(() => {
    const viewport = list.current;
    if (!viewport) return;
    // Keep the position from before the resize, when the old bottom was still visible.
    const observer = new ResizeObserver(() => {
      if (atBottom.current) virtual.scrollToEnd({ behavior: "instant" });
    });
    observer.observe(viewport);
    return () => observer.disconnect();
  }, [virtual]);

  useEffect(() => {
    let disposed = false;
    let release: (() => void) | undefined;
    void getCurrentWebview().onDragDropEvent(event => {
      if (event.payload.type === "drop") {
        setDragging(false);
        const paths = event.payload.paths;
        void (async () => {
          setAttaching(true);
          try { for (const path of paths) await action("offer_file", { peer, path }); }
          finally { setAttaching(false); }
        })();
      } else setDragging(event.payload.type === "over" || event.payload.type === "enter");
    }).then(unlisten => { if (disposed) unlisten(); else release = unlisten; }).catch(() => undefined);
    return () => { disposed = true; release?.(); };
  }, [peer, action]);

  useEffect(() => {
    const root = list.current;
    if (!root || !messages.length) return;
    const check = () => {
      if (!document.hasFocus() || document.visibilityState !== "visible") return;
      const bounds = root.getBoundingClientRect();
      const ids = [...root.querySelectorAll<HTMLElement>("[data-unread]")].flatMap(element => {
        const id = element.dataset.unread!;
        const box = element.getBoundingClientRect();
        return !submitted.has(id) && box.bottom > bounds.top + 10 && box.top < bounds.bottom - 10 ? [id] : [];
      });
      if (!ids.length) return;
      setSubmitted(previous => new Set([...previous, ...ids]));
      void invoke<boolean>("read_messages", { peer, ids }).catch(() => false).then(marked => {
        if (marked) return;
        setSubmitted(previous => new Set([...previous].filter(id => !ids.includes(id))));
      });
    };
    const pending = window.setTimeout(check, 220);
    root.addEventListener("scroll", check);
    window.addEventListener("focus", check);
    return () => {
      window.clearTimeout(pending);
      root.removeEventListener("scroll", check);
      window.removeEventListener("focus", check);
    };
  }, [messages, peer, submitted, firstRow, lastRow]);

  const lastTyping = useRef(0);
  const idleTimer = useRef<number | undefined>(undefined);

  function stopTyping() {
    window.clearTimeout(idleTimer.current);
    if (!lastTyping.current) return;
    lastTyping.current = 0;
    void invoke("set_typing", { peer, typing: false }).catch(() => undefined);
  }

  useEffect(() => {
    window.addEventListener("blur", stopTyping);
    return () => {
      window.removeEventListener("blur", stopTyping);
      stopTyping();
    };
  }, [peer]);

  function updateDraft(value: string) {
    onDraft(value);
    if (shared) return;
    if (!value.trim()) return stopTyping();
    const now = Date.now();
    if (now - lastTyping.current >= 1500) {
      lastTyping.current = now;
      void invoke("set_typing", { peer, typing: true }).catch(() => undefined);
    }
    window.clearTimeout(idleTimer.current);
    idleTimer.current = window.setTimeout(stopTyping, 2400);
  }

  async function attach() {
    if (alone || attaching) return;
    setAttaching(true);
    try { await action("offer_file", { peer, path: null }); }
    finally { setAttaching(false); }
  }

  async function send() {
    if (!draft.trim() || sending || tooLong || alone) return;
    stopTyping();
    setSending(true);
    try {
      const sent = shared ? await action("send_shared", { peer, text: draft, replyTo: responding?.id ?? null }) :
        await action("send_message", { peer, text: draft, replyTo: responding?.id ?? null });
      if (sent) {
        onDraft(""); setResponding(null); setEmojiOpen(false);
      }
    } finally { setSending(false); textarea.current?.focus(); }
  }

  return <section className="flex flex-col min-h-0 flex-1 relative bg-canvas motion-safe:animate-[enter_160ms_var(--ease)]" aria-label={title}>
    {option && <ChatOptionDialog calendar={calendar} option={option} fa={fa} close={()=>setOption(undefined)} t={t}/>}
    {library && <RoomLibrary peer={peer} title={title} calendar={calendar} fa={fa} t={t} close={()=>setLibrary(false)}/>}
    {gallery && <ChatGallery start={gallery} peer={peer} close={()=>setGallery(undefined)} fa={fa}/>}
    {panel && <MessageDialog calendar={calendar} panel={panel} peer={peer} t={t} language={settings.language} conversations={conversations}
      action={action} close={() => setPanel(undefined)} draft={draft} clear={() => onDraft("")}
      jump={(id, depth) => { setTarget(id); if (depth > messages.length) onLoad(depth + 20); }} />}
    <header className="chat-header flex flex-none items-center gap-2 bg-surface px-2 py-2 [border-bottom:1px_solid_var(--line)]
      [&_.shared-icon]:size-9 [&_.avatar-wrap]:[--diameter:36px] [&>button]:flex">
      {onBack && <ToolButton label={t.back} onClick={onBack}><ArrowLeftIcon /></ToolButton>}
      {shared ? <button className="cursor-pointer rounded-[50%]" type="button" aria-label={fa?"فایل‌ها و رسانه":"Files and media"} title={fa?"فایل‌ها و رسانه":"Files and media"} onClick={()=>setLibrary(true)}>
        {isPublic ? <img className="shared-icon" src="/art/public.svg" alt="" /> : <GroupAvatar />}
      </button>
         : person && conversation && <button type="button" aria-label={t.info} className="cursor-pointer rounded-[50%]" onClick={()=>setOption({kind:"profile",item:conversation})}><ProfileAvatar person={person} presence={presence} /></button>}
      <div className="flex-1 grid grid-cols-1 min-w-0 leading-5">
        <div className="flex items-center gap-1.5 min-w-0"><strong className="truncate min-w-0 text-[15px] font-semibold" dir="auto">{title}</strong>
          {conversation?.muted && <span className="inline-flex flex-none text-muted [&_svg]:size-3.5" role="img" aria-label={t.notificationsMuted} title={t.notificationsMuted}><SpeakerOffIcon /></span>}
        </div>
        <small className="truncate min-w-0 text-muted text-[12px] leading-4">{conversation?.typing ? <TypingIndicator label={t.typing} /> : isPublic ? `${publicCount.toLocaleString(settings.language)} ${t.available}`
          : shared ? conversation?.roomMembers != null && `${conversation.roomMembers.toLocaleString(settings.language)} ${t.members}`
          : <>{t[presence]} {person?.username && <>· <bdi>{person.username}</bdi></>}</>}</small>
      </div>
      <div className="flex items-center">
        <ToolButton label={labels.search} onClick={() => setPanel({mode:"search"})}><MagnifyingGlassIcon /></ToolButton>
        <div className={conversation ? "chat-tools flex" : "flex"}>
          <ToolButton label={labels.pins} onClick={() => setPanel({mode:"pins"})}><DrawingPinIcon /></ToolButton>
          <ToolButton label={labels.schedule} onClick={() => setPanel({mode:"schedule"})}><CalendarIcon /></ToolButton>
        </div>
      </div>
      {conversation && <DropdownMenu.Root>
        <DropdownMenu.Trigger><ToolButton label={t.info}><DotsHorizontalIcon /></ToolButton></DropdownMenu.Trigger>
        <DropdownMenu.Content align="end" sideOffset={6} collisionPadding={10}>
          <DropdownMenu.Group className="chat-menu-tools">
            <DropdownMenu.Item onSelect={() => setPanel({mode:"pins"})}><DrawingPinIcon />{labels.pins}</DropdownMenu.Item>
            <DropdownMenu.Item onSelect={() => setPanel({mode:"schedule"})}><CalendarIcon />{labels.schedule}</DropdownMenu.Item>
            <DropdownMenu.Separator />
          </DropdownMenu.Group>
          {!shared && person && (person.personal.firstName || person.personal.lastName || person.personal.about) && <>
            <div className="contact-details max-w-57.5 px-2.25 py-1.5 whitespace-pre-wrap wrap-anywhere text-[13px] [&_div]:text-muted [&_p]:m-0">
              <strong dir="auto">{[person.personal.firstName, person.personal.lastName].filter(Boolean).join(" ")}</strong>
              <div dir="auto">{person.personal.about}</div>
            </div>
            <DropdownMenu.Separator />
          </>}
          <DropdownMenu.Item onSelect={()=>setLibrary(true)}>
            {fa ? "فایل‌ها و رسانه" : "Files and media"}
          </DropdownMenu.Item>
          <DropdownMenu.Item onSelect={() => void action("preference", { peer, pinned: !conversation.pinned, muted: conversation.muted })}>
            {conversation.pinned ? t.unpin : t.pin}
          </DropdownMenu.Item>
          <DropdownMenu.Item onSelect={() => conversation.muted ? void action("preference", { peer, pinned: conversation.pinned, muted: false }) : setOption({kind:"mute",item:conversation})}>
            {conversation.muted ? t.unmute : t.mute}
          </DropdownMenu.Item>
          {conversation.roomManagement && <>
            <DropdownMenu.Separator />
            {conversation.roomManagement.owner && <DropdownMenu.Item onSelect={() => {
              const details = conversation.roomManagement;
              if (details) setEditing({ ...details, id: peer, name: conversation.contact.name });
            }}>{t.editRoom}</DropdownMenu.Item>}
            <DropdownMenu.Item color="red" onSelect={() => {
              setManageError(false);
              setConfirm(conversation.roomManagement?.owner ? "delete" : "leave");
            }}>{conversation.roomManagement.owner ? t.deleteRoom : t.leaveRoom}</DropdownMenu.Item>
          </>}
        </DropdownMenu.Content>
      </DropdownMenu.Root>}
    </header>
    {virtual.isScrolling && visible && messages[visible.index] && <span className="absolute z-3 top-19 left-1/2 transform-[translateX(-50%)] pointer-events-none bg-surface px-3 py-1
      [border:1px_solid_var(--line)] rounded-[18px] text-[12px] whitespace-nowrap">{date.format(messages[visible.index].time)}</span>}
    <div ref={list} style={{ fontSize }} data-wallpaper={settings.wallpaper} className="flex flex-col [@media(max-width:355px)]:px-3 flex-1 min-h-0 overflow-y-auto [overflow-anchor:none] px-4.5" role="log" aria-label={t.chats} aria-live="off"
      onScroll={event => {
        const { scrollHeight, scrollTop, clientHeight } = event.currentTarget;
        const remaining = scrollHeight - scrollTop - clientHeight;
        atBottom.current = remaining <= 3;
        setShowJump(remaining > 80);
      }}>
      <div className="relative mt-auto shrink-0 flex flex-col data-[empty=true]:min-h-full" data-empty={!messages.length} style={{ height: virtual.getTotalSize() }}>
      {!messages.length && <Empty type="chat" title={shared ? title : t.newChat}>
        {isPublic ? t.publicHint : shared ? t.roomEmpty : t.newChatBody}
      </Empty>}
      {canLoad && <Button className="self-center flex-none mbs-3" size="1" variant="soft" onClick={() => onLoad()}>{t.loadOlder}</Button>}
      {rows.map(row => {
        const index = row.index;
        const message = messages[index];
        const reply = () => { setResponding(message); textarea.current?.focus(); };
        const change = (kind: string, value = "") => {
          if (message.reactions.some(r => r.mine && r.emoji === value)) value = "";
          void action("message_action", { peer, id:message.id, outgoing:message.outgoing, kind, value });
        };
        const label = date.format(message.time);
        const prior = messages[index - 1];
        const newDay = !prior || date.format(prior.time) !== label;
        const bubbleColor = message.outgoing && !message.file
          ? "bg-mine text-white [--caption:var(--on-mine)]"
          : "bg-bubble text-ink [--caption:var(--muted)]";
        const bubbleSize = message.file
          ? "w-[calc(45%_+_8em)] max-w-[88%] [border:1px_solid_var(--line)]"
          : "max-w-[min(86%,34%_+_19em)]";
        const quote = message.reply ? messages.find(item => item.id === message.reply) : undefined;
        return <div key={String(row.key)} ref={virtual.measureElement} data-index={index}
          style={{ transform: `translateY(${row.start}px)` }} className="motion-safe:data-[last=true]:[&_.bubble]:animate-[message-in_180ms_var(--ease)] absolute inset-[0_0_auto] flow-root" data-last={index === messages.length - 1 && latestKey !== initialLast.current}>
          {newDay && <div className="date-divider text-muted flex items-center justify-center gap-3 m-[4px_0_15px] text-[12px] font-medium">{date.format(Date.now()) === label ? t.today : label}</div>}
          {unreadStart===message.id && <div className="before:[content:''] before:h-px before:bg-current before:flex-1 before:opacity-40 after:[content:'']
            after:h-px after:bg-current after:flex-1 after:opacity-40 flex items-center gap-2 text-accent-text
            text-[12px] my-[8px_14px]">{fa?"پیام‌های خوانده‌نشده":"Unread messages"}</div>}
          <div className="message-row flex items-center gap-1.25 data-[outgoing=true]:flex-row-reverse" data-message={message.id} data-outgoing={message.outgoing}
            data-unread={!message.outgoing && message.delivery === "delivered" ? message.id : undefined}>
            <MessageMenu t={t} m={message} language={settings.language} reply={reply} react={change}
              open={mode => setPanel({mode,message})}>
            <article data-highlight={highlight === message.id} tabIndex={0}
              className={`bubble ${messageBubble} ${bubbleColor} ${bubbleSize} ${message.outgoing ? "rounded-ee-[5px]" : "rounded-es-[5px]"} data-[highlight=true]:[outline:2px_solid_currentColor] data-[highlight=true]:[box-shadow:0_0_0_5px_var(--ring)]`}>
              {shared && !message.outgoing && message.author && <bdi className="block text-accent-text text-[max(12px,0.82em)] font-[650] mbe-0.5">{message.author}</bdi>}
              {quote && <blockquote className="truncate m-[1px_0_7px] px-2 py-1.25 rounded-md [background:color-mix(in_srgb,currentColor_10%,transparent)] [border-inline-start:2px_solid_currentColor] text-(--caption) text-[max(12px,0.88em)]" dir="auto">{quote.text || quote.file?.name}</blockquote>}
              {!message.file && message.text && <p className={messageText} dir="auto">{message.text}</p>}
              {message.file && <Attachment chat={peer} fa={fa} view={()=>setGallery(message.id)} message={message} peer={message.peer} t={t} action={action} />}
              {message.reactions.length > 0 && <div className="flex items-center gap-0.75 flex-wrap mt-1.25">{message.reactions.map(r =>
                <button className="px-1.5 py-0.5 rounded-xl text-[max(12px,0.85em)] [background:color-mix(in_srgb,currentColor_12%,transparent)]
                  aria-pressed:[outline:2px_solid_currentColor]" key={r.emoji} aria-pressed={r.mine} onClick={() => change("react",r.emoji)}>{r.emoji} {r.count.toLocaleString(settings.language)}</button>)}</div>}
              <footer className={messageFooter}>{message.pinned && <DrawingPinIcon />}{message.edited && <span>{labels.edited}</span>}{!settings.hideTime && <time dateTime={new Date(message.time).toISOString()}>{time.format(message.time)}</time>}
                {!shared && message.outgoing && <span className={message.file
                  ? "inline-flex data-[receipt=delivered]:text-muted data-[receipt=read]:text-[#19763f] in-data-[theme=dark]:data-[receipt=read]:text-[#8af3ad]"
                  : "inline-flex data-[receipt=delivered]:text-(--caption) data-[receipt=read]:text-white"} data-receipt={message.delivery} title={t[message.delivery]} aria-label={t[message.delivery]}>
                  {message.delivery === "read" ? (
                    <svg width="16" height="14" viewBox="0 0 16 14" fill="none" stroke="currentColor"
                      strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                      <path d="m1.5 7.7 2.4 2.4 6-6.1m-2.7 6.1L13.5 4" />
                    </svg>
                  ) : message.delivery === "delivered" ? <CheckIcon /> : <ClockIcon />}
                </span>}
              </footer>
            </article>
            </MessageMenu>
            <button type="button" className="[&_svg]:size-3.5 [.message-row:hover>&]:opacity-100 size-6.5 grid place-items-center flex-[0_0_26px]
              text-muted rounded-md opacity-0 hover:bg-subtle hover:text-ink focus-visible:bg-subtle
              focus-visible:text-ink focus-visible:opacity-100" aria-label={t.reply} title={t.reply}
              onClick={reply}><ArrowTopLeftIcon aria-hidden="true" /></button>
          </div>
        </div>;
      })}
      </div>
    </div>
    {showJump && <div className="relative z-1">
      <ToolButton className="absolute! bottom-2.5 inset-e-4.25 rounded-[50%]! bg-surface! text-accent-text! shadow-(--shadow-overlay)" label={t.jump} onClick={() => virtual.scrollToEnd({
        behavior: virtual.getDistanceFromEnd() > (list.current?.clientHeight ?? 0) || settings.reduceMotion || matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth",
      })}><ArrowDownIcon /></ToolButton>
    </div>}
    <form className="composer [&_.inline-error]:m-[4px_6px_6px] [&_.inline-error]:text-start
      [@media(max-width:355px)]:m-[0_8px_8px] [@media(max-width:355px)]:p-1.25 [--composer-control:38px]
      flex-none min-w-0 m-[0_12px_12px] p-1.5 [border:1px_solid_var(--line)] rounded-xl bg-surface shadow-(--shadow-control) focus-within:border-accent-text" onSubmit={event => { event.preventDefault(); void send(); }}>
      {pasteFailed && <button type="button" className="inline-error" onClick={() => setPasteFailed(false)}>{t.failed} ×</button>}
      {responding && <div className="flex gap-1.75 items-center m-[3px_4px_8px] [border-inline-start:3px_solid_var(--accent)] px-2
        text-[13px] text-muted motion-safe:animate-[enter_160ms_var(--ease)]"><span>{t.reply}</span><bdi className="truncate flex-1">{responding.text || responding.file?.name}</bdi>
        <ToolButton label={t.close} onClick={() => setResponding(null)}><Cross2Icon /></ToolButton>
      </div>}
      {tooLong && <div className="inline-error" role="alert">{t.longMessage}</div>}
      {alone && <div className="m-[3px_6px_6px] text-muted text-[13px]" role="status">{t.noAvailable}</div>}
      <div className="composer-row grid
        grid-cols-[var(--composer-control)_minmax(0,1fr)_repeat(2,var(--composer-control))] [align-items:end]
        gap-1">
        <ToolButton label={t.attach} disabled={attaching || alone} onClick={attach}>
          <img className="size-6" src="/art/folder.png" alt="" />
        </ToolButton>
        <textarea style={{ fontSize }} className="block min-w-0 w-full min-h-(--composer-control) placeholder:text-[min(1em,15px)]
          max-h-[min(134px,34vh)] leading-[1.5] field-sizing-content overflow-y-auto resize-none px-2.5
          py-2 bg-transparent text-ink [border:0] [outline:none]" ref={textarea} aria-label={t.compose} placeholder={t.compose} dir="auto" rows={1} maxLength={12000}
          onPaste={async event => {
            const file = Array.from(event.clipboardData.files).find(f => f.type.startsWith("image/"));
            if (!file || sending || alone) return;
            event.preventDefault();
            try {
              const bitmap = await createImageBitmap(file);
              if (bitmap.width * bitmap.height > 32000000) {
                bitmap.close();
                setPasteFailed(true);
                return;
              }
              const canvas = document.createElement("canvas");
              canvas.width = bitmap.width; canvas.height = bitmap.height;
              canvas.getContext("2d")!.drawImage(bitmap, 0, 0);
              bitmap.close();
              const image = canvas.toDataURL("image/png");
              if (!image.startsWith("data:image/png;") || image.length > 24 * 1024 * 1024) {
                setPasteFailed(true);
                return;
              }
              setPasteFailed(false);
              setPanel({mode:"paste",image});
            } catch { setPasteFailed(true); }
          }}
          value={draft} readOnly={sending} onChange={event => updateDraft(event.target.value)} onKeyDown={event => {
            if (event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
            if (event.ctrlKey && !event.altKey && !event.metaKey) {
              const key = event.shiftKey ? "Shift+" + event.code : event.code;
              if (key === (settings.emojiWithPeriod ? "Period" : "Shift+KeyE")) {
                event.preventDefault();
                if (!event.repeat) setEmojiOpen(true);
                return;
              }
              if (key === (settings.attachWithO ? "KeyO" : "Shift+KeyA")) {
                event.preventDefault();
                if (!event.repeat) void attach();
                return;
              }
            }
            if (event.key === "Enter" && !event.shiftKey && (!settings.ctrlEnter || event.ctrlKey)) {
              event.preventDefault();
              void send();
            }
          }} />
        <Popover.Root open={emojiOpen} onOpenChange={setEmojiOpen}>
          <Popover.Trigger><ToolButton label={t.emoji}><img className="size-6" src="/art/smile.png" alt="" /></ToolButton></Popover.Trigger>
          <Popover.Content className="emoji-panel [&_small]:block [&_small]:m-1.5 [&_small]:text-muted [&_.emoji-grid]:mt-1.5" side="top" align="start">
            <EmojiPicker fa={fa} pick={emoji => {
              const start = textarea.current?.selectionStart ?? draft.length;
              const end = textarea.current?.selectionEnd ?? start;
              emojiCaret.current = start + emoji.length;
              updateDraft(draft.slice(0, start) + emoji + draft.slice(end));
            }} />
          </Popover.Content>
        </Popover.Root>
        <Button className="send-button [&_svg]:size-4.5" type="submit" aria-label={t.send} title={t.send} disabled={!draft.trim() || sending || tooLong || alone}>
          <PaperPlaneIcon />
        </Button>
      </div>
    </form>
    {editing && <RecipientDialog mode="edit" room={editing} language={settings.language} t={t}
      people={conversations.filter(item => item.managedRooms || editing.members.includes(item.contact.id))
        .sort((a, b) => Number(editing.members.includes(b.contact.id)) - Number(editing.members.includes(a.contact.id)) ||
          a.contact.name.localeCompare(b.contact.name, settings.language))}
      onClose={() => setEditing(undefined)} onDone={() => { setEditing(undefined); onChanged(); }} />}
    {confirm && <AlertDialog.Root open onOpenChange={open => { if (!open && !managing) setConfirm(undefined); }}>
      <AlertDialog.Content className="recipient-dialog" maxWidth="380px">
        <AlertDialog.Title>{confirm === "delete" ? t.deleteRoom : t.leaveRoom}</AlertDialog.Title>
        <AlertDialog.Description size="2">{confirm === "delete" ? t.deleteRoomHint : t.leaveRoomHint}</AlertDialog.Description>
        <div className="grid gap-3 mbs-4 [&_.inline-error]:m-0 [&_.inline-error]:text-start">
          {manageError && <p className="inline-error" role="alert">{t.failed}</p>}
          <div className="flex items-center gap-2 [justify-content:end]">
            <AlertDialog.Cancel><Button color="gray" variant="soft" disabled={managing}>{t.close}</Button></AlertDialog.Cancel>
            <Button color="red" loading={managing} onClick={async () => {
              setManaging(true);
              setManageError(false);
              try {
                if (await action("remove_room", { peer, delete: confirm === "delete" })) setConfirm(undefined);
                else setManageError(true);
              } finally { setManaging(false); }
            }}>{confirm === "delete" ? t.deleteRoom : t.leaveRoom}</Button>
          </div>
        </div>
      </AlertDialog.Content>
    </AlertDialog.Root>}
    {dragging && <div className="absolute z-3 inset-2.25 grid place-items-center bg-soft text-accent-text
      [border:2px_dashed_var(--accent)] rounded-[13px] pointer-events-none font-semibold">{t.drop}</div>}
  </section>;
}
