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
  EyeOpenIcon, FileIcon, GlobeIcon, PaperPlaneIcon, Cross2Icon, SpeakerOffIcon,
} from "@radix-ui/react-icons";
import { PUBLIC_CHAT, type Conversation, type Message, type Settings } from "./types";
import type { Strings } from "./strings";
import { Empty, GroupAvatar, ProfileAvatar, ToolButton, TypingIndicator } from "./ui";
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
  return <div className="attachment" data-ready={ready} onDoubleClick={event => {
    if (ready && !(event.target as Element).closest("button")) open();
  }}>
    {image && <button className="view-image" type="button" onClick={view}><img className="image-preview" src={image} alt={file.name} /></button>}
    <div className="attachment-heading">
      <span className="file-icon"><FileIcon /></span>
      <div className="attachment-details">
        <strong dir="auto" title={file.name}>{file.name}</strong>
        <small><bdi>{size}</bdi></small>
      </div>
      {ready && <div className="file-tools">
        <Tooltip className="file-tooltip" content={t.showFile} sideOffset={7} delayDuration={350}>
          <button type="button" aria-label={t.showFile} onClick={open}>
            <EyeOpenIcon aria-hidden="true" />
          </button>
        </Tooltip>
        <Tooltip className="file-tooltip" content={t.revealFile} sideOffset={7} delayDuration={350}>
          <button type="button" aria-label={t.revealFile}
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
      : !ready && <div className="transfer-state">{t[transfer]}</div>}
    {!ready && <div className="attachment-actions">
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
    if (latestKey) virtual.scrollToEnd();
    setShowJump(false);
  }, [latestKey, openCount, virtual]);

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

  return <section className="chat-panel" aria-label={title} data-wallpaper={settings.wallpaper}>
    {option && <ChatOptionDialog calendar={calendar} option={option} fa={fa} close={()=>setOption(undefined)} t={t}/>}
    {library && <RoomLibrary peer={peer} title={title} calendar={calendar} fa={fa} t={t} close={()=>setLibrary(false)}/>}
    {gallery && <ChatGallery start={gallery} peer={peer} close={()=>setGallery(undefined)} fa={fa}/>}
    {panel && <MessageDialog calendar={calendar} panel={panel} peer={peer} t={t} language={settings.language} conversations={conversations}
      action={action} close={() => setPanel(undefined)} draft={draft} clear={() => onDraft("")}
      jump={(id, depth) => { setTarget(id); if (depth > messages.length) onLoad(depth + 20); }} />}
    <header className="chat-header">
      {onBack && <ToolButton className="back-button" label={t.back} onClick={onBack}><ArrowLeftIcon /></ToolButton>}
      {shared ? <button className="profile-link" type="button" aria-label={fa?"فایل‌ها و رسانه":"Files and media"} title={fa?"فایل‌ها و رسانه":"Files and media"} onClick={()=>setLibrary(true)}>
        {isPublic ? <span className="shared-icon" aria-hidden="true"><GlobeIcon /></span> : <GroupAvatar />}
      </button>
         : person && conversation && <button type="button" aria-label={t.info} className="profile-link" onClick={()=>setOption({kind:"profile",item:conversation})}><ProfileAvatar person={person} presence={presence} /></button>}
      <div className="chat-person">
        <div className="contact-name"><strong dir="auto">{title}</strong>
          {conversation?.muted && <span className="muted-icon" role="img" aria-label={t.notificationsMuted} title={t.notificationsMuted}><SpeakerOffIcon /></span>}
        </div>
        <small>{conversation?.typing ? <TypingIndicator label={t.typing} /> : isPublic ? `${publicCount.toLocaleString(settings.language)} ${t.available}`
          : shared ? conversation?.roomMembers != null && `${conversation.roomMembers.toLocaleString(settings.language)} ${t.members}`
          : <>{t[presence]} {person?.username && <>· <bdi>{person.username}</bdi></>}</>}</small>
      </div>
      <div className="chat-tools">
        <ToolButton label={labels.search} onClick={() => setPanel({mode:"search"})}><MagnifyingGlassIcon /></ToolButton>
        <ToolButton label={labels.pins} onClick={() => setPanel({mode:"pins"})}><DrawingPinIcon /></ToolButton>
        <ToolButton label={labels.schedule} onClick={() => setPanel({mode:"schedule"})}><CalendarIcon /></ToolButton>
      </div>
      {conversation && <DropdownMenu.Root>
        <DropdownMenu.Trigger><ToolButton label={t.info}><DotsHorizontalIcon /></ToolButton></DropdownMenu.Trigger>
        <DropdownMenu.Content align="end" sideOffset={6} collisionPadding={10}>
          {!shared && person && (person.personal.firstName || person.personal.lastName || person.personal.about) && <>
            <div className="contact-details">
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
    {virtual.isScrolling && visible && messages[visible.index] && <span className="floating-day">{date.format(messages[visible.index].time)}</span>}
    <div ref={list} className="message-list" role="log" aria-label={t.chats} aria-live="off"
      onScroll={() => setShowJump(!virtual.isAtEnd(80))}>
      <div className="message-content" style={{ height: virtual.getTotalSize() }}>
      {!messages.length && <Empty type="chat" title={shared ? title : t.newChat}>
        {isPublic ? t.publicHint : shared ? t.roomEmpty : t.newChatBody}
      </Empty>}
      {canLoad && <Button className="load-older" size="1" variant="soft" onClick={() => onLoad()}>{t.loadOlder}</Button>}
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
        const quote = message.reply ? messages.find(item => item.id === message.reply) : undefined;
        return <div key={String(row.key)} ref={virtual.measureElement} data-index={index}
          style={{ transform: `translateY(${row.start}px)` }} className="message-entry" data-last={index === messages.length - 1 && latestKey !== initialLast.current}>
          {newDay && <div className="day-label">{date.format(Date.now()) === label ? t.today : label}</div>}
          {unreadStart===message.id && <div className="unread-divider">{fa?"پیام‌های خوانده‌نشده":"Unread messages"}</div>}
          <div className="message-row" data-message={message.id} data-outgoing={message.outgoing}
            data-unread={!message.outgoing && message.delivery === "delivered" ? message.id : undefined}>
            <MessageMenu t={t} m={message} language={settings.language} reply={reply} react={change}
              open={mode => setPanel({mode,message})}>
            <article data-highlight={highlight === message.id} tabIndex={0} className="bubble" data-size={settings.messageSize} data-file={Boolean(message.file)}>
              {shared && !message.outgoing && message.author && <bdi className="message-author">{message.author}</bdi>}
              {quote && <blockquote dir="auto">{quote.text || quote.file?.name}</blockquote>}
              {!message.file && message.text && <p dir="auto">{message.text}</p>}
              {message.file && <Attachment chat={peer} fa={fa} view={()=>setGallery(message.id)} message={message} peer={message.peer} t={t} action={action} />}
              {message.reactions.length > 0 && <div className="reactions">{message.reactions.map(r =>
                <button key={r.emoji} aria-pressed={r.mine} onClick={() => change("react",r.emoji)}>{r.emoji} {r.count.toLocaleString(settings.language)}</button>)}</div>}
              <footer>{message.pinned && <DrawingPinIcon />}{message.edited && <span>{labels.edited}</span>}{!settings.hideTime && <time dateTime={new Date(message.time).toISOString()}>{time.format(message.time)}</time>}
                {!shared && message.outgoing && <span className="receipt" data-receipt={message.delivery} title={t[message.delivery]} aria-label={t[message.delivery]}>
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
            <button type="button" className="reply-button" aria-label={t.reply} title={t.reply}
              onClick={reply}><ArrowTopLeftIcon aria-hidden="true" /></button>
          </div>
        </div>;
      })}
      </div>
    </div>
    {showJump && <div className="jump">
      <ToolButton label={t.jump} onClick={() => virtual.scrollToEnd({
        behavior: virtual.getDistanceFromEnd() > (list.current?.clientHeight ?? 0) || settings.reduceMotion || matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth",
      })}><ArrowDownIcon /></ToolButton>
    </div>}
    <form className="composer" onSubmit={event => { event.preventDefault(); void send(); }}>
      {pasteFailed && <button type="button" className="inline-error" onClick={() => setPasteFailed(false)}>{t.failed} ×</button>}
      {responding && <div className="reply-preview"><span>{t.reply}</span><bdi>{responding.text || responding.file?.name}</bdi>
        <ToolButton label={t.close} onClick={() => setResponding(null)}><Cross2Icon /></ToolButton>
      </div>}
      {tooLong && <div className="inline-error" role="alert">{t.longMessage}</div>}
      {alone && <div className="public-alone" role="status">{t.noAvailable}</div>}
      <div className="composer-row">
        <ToolButton label={t.attach} disabled={attaching || alone} onClick={attach}><img src="/art/folder.png" alt="" /></ToolButton>
        <textarea ref={textarea} aria-label={t.compose} placeholder={t.compose} dir="auto" rows={1} maxLength={12000}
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
          <Popover.Trigger><ToolButton label={t.emoji}><img src="/art/smile.png" alt="" /></ToolButton></Popover.Trigger>
          <Popover.Content className="emoji-panel" side="top" align="start">
            <EmojiPicker fa={fa} pick={emoji => {
              const start = textarea.current?.selectionStart ?? draft.length;
              const end = textarea.current?.selectionEnd ?? start;
              emojiCaret.current = start + emoji.length;
              updateDraft(draft.slice(0, start) + emoji + draft.slice(end));
            }} />
          </Popover.Content>
        </Popover.Root>
        <Button className="send-button" type="submit" aria-label={t.send} title={t.send} disabled={!draft.trim() || sending || tooLong || alone}>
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
        <div className="recipient-form">
          {manageError && <p className="inline-error" role="alert">{t.failed}</p>}
          <div className="recipient-buttons">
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
    {dragging && <div className="drop-overlay">{t.drop}</div>}
  </section>;
}
