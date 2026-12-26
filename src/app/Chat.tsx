import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Button, DropdownMenu, Popover, Tooltip } from "@radix-ui/themes";
import {
  ArrowLeftIcon, ArrowDownIcon, ArrowTopLeftIcon, CheckIcon, ClockIcon, DotsHorizontalIcon,
  EyeOpenIcon, FileIcon, PaperPlaneIcon, Cross2Icon, SpeakerOffIcon,
} from "@radix-ui/react-icons";
import type { Conversation, Message, Settings } from "./types";
import type { Strings } from "./strings";
import { Empty, ProfileAvatar, ToolButton } from "./ui";

type Action = (command: string, args?: Record<string, unknown>, notice?: string) => Promise<boolean>;
const emojis = ["😀", "😊", "😂", "🙂", "😉", "😍", "🤔", "😅", "😮", "😎", "😢", "🙏", "👍", "👏", "🙌", "🤝", "💚", "❤️", "✨", "🎉", "🔥", "💯", "✅", "👀", "💡", "📌", "☕", "🌿"];

function Attachment({ message, peer, t, action }: { message: Message; peer: string; t: Strings; action: Action }) {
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
  const percent = Math.floor(message.progress * 100 / Math.max(file.size, 1));
  const size = file.size < 1024 ? `${file.size} B` : file.size < 1024 ** 2
    ? `${(file.size / 1024).toFixed(1)} KB` : `${(file.size / 1024 ** 2).toFixed(1)} MB`;
  const decide = async (decision: string) => {
    setWorking(true);
    try { await action("decide_file", { peer, id, outgoing, decision }); } finally { setWorking(false); }
  };
  const open = () => void action("open_attachment", { peer, id, outgoing });
  return <div className="attachment" data-ready={ready} onDoubleClick={event => {
    if (ready && !(event.target as Element).closest("button")) open();
  }}>
    {image && <img className="image-preview" src={image} alt={file.name} />}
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
    {!ready && <div className="transfer-state">
      <span>{t[transfer]}{transfer === "accepted" && <> · <bdi>{percent}%</bdi></>}</span>
      {transfer === "accepted" && <progress aria-label={t.accepted} max={Math.max(1, file.size)} value={message.progress} />}
    </div>}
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

export function Chat({ conversation, peer, messages, openCount, settings, t, action, onBack, onLoad, canLoad, draft, onDraft }: {
  conversation?: Conversation; peer: string; messages: Message[]; openCount: number; settings: Settings; t: Strings;
  action: Action; onBack?: () => void; onLoad: () => void; canLoad: boolean; draft: string; onDraft: (value: string) => void;
}) {
  const list = useRef<HTMLDivElement>(null);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const emojiCaret = useRef<number | null>(null);
  const [showJump, setShowJump] = useState(false);
  const tooLong = new TextEncoder().encode(draft.trim()).length > 16000;
  const latest = messages[messages.length - 1];
  const latestKey = latest ? `${latest.outgoing}-${latest.id}` : null;
  const [responding, setResponding] = useState<Message | null>(null);
  const [sending, setSending] = useState(false);
  const [attaching, setAttaching] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [emojiOpen, setEmojiOpen] = useState(false);
  const [submitted, setSubmitted] = useState(new Set<string>());
  const date = new Intl.DateTimeFormat(settings.language, { dateStyle: "medium" });
  const time = new Intl.DateTimeFormat(settings.language, { timeStyle: "short" });
  const presence = conversation?.presence ?? "offline";
  const person = conversation?.contact;

  useLayoutEffect(() => {
    if (emojiCaret.current === null) return;
    textarea.current?.setSelectionRange(emojiCaret.current, emojiCaret.current);
    emojiCaret.current = null;
  }, [draft]);

  useLayoutEffect(() => {
    // The scroll container starts at the newest edge, even if an image loads later.
    list.current?.scrollTo({ top: 0, behavior: "instant" });
    setShowJump(false);
  }, [latestKey, openCount]);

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
  }, [messages, peer, submitted]);

  async function send() {
    if (!draft.trim() || sending || tooLong) return;
    setSending(true);
    try {
      if (await action("send_message", { peer, text: draft, replyTo: responding?.id ?? null })) {
        onDraft(""); setResponding(null); setEmojiOpen(false);
      }
    } finally { setSending(false); textarea.current?.focus(); }
  }

  return <section className="chat-panel" aria-label={t.conversation}>
    <header className="chat-header">
      {onBack && <ToolButton className="back-button" label={t.back} onClick={onBack}><ArrowLeftIcon /></ToolButton>}
      {person && <ProfileAvatar person={person} presence={presence} />}
      <div className="chat-person">
        <div className="contact-name"><strong dir="auto">{person?.name ?? t.conversation}</strong>
          {conversation?.muted && <span className="muted-icon" role="img" aria-label={t.notificationsMuted} title={t.notificationsMuted}><SpeakerOffIcon /></span>}
        </div>
        <small>{t[presence]} {person?.username && <>· <bdi>{person.username}</bdi></>}</small>
      </div>
      {conversation && <DropdownMenu.Root>
        <DropdownMenu.Trigger><ToolButton label={t.info}><DotsHorizontalIcon /></ToolButton></DropdownMenu.Trigger>
        <DropdownMenu.Content>
          <DropdownMenu.Item onSelect={() => void action("preference", { peer, pinned: !conversation.pinned, muted: conversation.muted })}>
            {conversation.pinned ? t.unpin : t.pin}
          </DropdownMenu.Item>
          <DropdownMenu.Item onSelect={() => void action("preference", { peer, pinned: conversation.pinned, muted: !conversation.muted })}>
            {conversation.muted ? t.unmute : t.mute}
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Root>}
    </header>
    <div ref={list} className="message-list" role="log" aria-label={t.chats} aria-live="off"
      onScroll={event => setShowJump(event.currentTarget.scrollTop < -80)}>
      <div className="message-content">
      {!messages.length && <Empty type="chat" title={t.newChat}>{t.newChatBody}</Empty>}
      {canLoad && <Button className="load-older" size="1" variant="soft" onClick={onLoad}>{t.loadOlder}</Button>}
      {messages.map((message, index) => {
        const label = date.format(message.time);
        const prior = messages[index - 1];
        const newDay = !prior || date.format(prior.time) !== label;
        const quote = message.reply ? messages.find(item => item.id === message.reply) : undefined;
        return <div key={`${message.outgoing}-${message.id}`} className="message-entry" data-last={index === messages.length - 1}>
          {newDay && <div className="day-label">{date.format(Date.now()) === label ? t.today : label}</div>}
          <div className="message-row" data-outgoing={message.outgoing}
            data-unread={!message.outgoing && message.delivery === "delivered" ? message.id : undefined}>
            <article className="bubble" data-file={Boolean(message.file)}>
              {quote && <blockquote dir="auto">{quote.text || quote.file?.name}</blockquote>}
              {message.text && <p dir="auto">{message.text}</p>}
              {message.file && <Attachment message={message} peer={peer} t={t} action={action} />}
              <footer><time dateTime={new Date(message.time).toISOString()}>{time.format(message.time)}</time>
                {message.outgoing && <span className="receipt" data-receipt={message.delivery} title={t[message.delivery]} aria-label={t[message.delivery]}>
                  {message.delivery === "read" ? (
                    <svg width="16" height="14" viewBox="0 0 16 14" fill="none" stroke="currentColor"
                      strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                      <path d="m1.5 7.7 2.4 2.4 6-6.1m-2.7 6.1L13.5 4" />
                    </svg>
                  ) : message.delivery === "delivered" ? <CheckIcon /> : <ClockIcon />}
                </span>}
              </footer>
            </article>
            {!message.file && <button type="button" className="reply-button" aria-label={t.reply} title={t.reply}
              onClick={() => { setResponding(message); textarea.current?.focus(); }}><ArrowTopLeftIcon aria-hidden="true" /></button>}
          </div>
        </div>;
      })}
      </div>
    </div>
    {showJump && <div className="jump">
      <ToolButton label={t.jump} onClick={() => list.current?.scrollTo({
        top: 0,
        behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth",
      })}><ArrowDownIcon /></ToolButton>
    </div>}
    <form className="composer" onSubmit={event => { event.preventDefault(); void send(); }}>
      {responding && <div className="reply-preview"><span>{t.reply}</span><bdi>{responding.text || responding.file?.name}</bdi>
        <ToolButton label={t.close} onClick={() => setResponding(null)}><Cross2Icon /></ToolButton>
      </div>}
      {tooLong && <div className="inline-error" role="alert">{t.longMessage}</div>}
      <div className="composer-row">
        <ToolButton label={t.attach} disabled={attaching} onClick={async () => {
          setAttaching(true);
          try { await action("offer_file", { peer, path: null }); } finally { setAttaching(false); }
        }}><img src="/art/folder.png" alt="" /></ToolButton>
        <textarea ref={textarea} aria-label={t.compose} placeholder={t.compose} dir="auto" rows={1} maxLength={12000}
          value={draft} readOnly={sending} onChange={event => onDraft(event.target.value)} onKeyDown={event => {
            if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing && event.nativeEvent.keyCode !== 229) {
              event.preventDefault();
              void send();
            }
          }} />
        <Popover.Root open={emojiOpen} onOpenChange={setEmojiOpen}>
          <Popover.Trigger><ToolButton label={t.emoji}><img src="/art/smile.png" alt="" /></ToolButton></Popover.Trigger>
          <Popover.Content className="emoji-panel" side="top" align="start">
            <div className="emoji-grid">{emojis.map(emoji => <button key={emoji} type="button" onClick={() => {
              const start = textarea.current?.selectionStart ?? draft.length;
              const end = textarea.current?.selectionEnd ?? start;
              emojiCaret.current = start + emoji.length;
              onDraft(draft.slice(0, start) + emoji + draft.slice(end));
            }}>{emoji}</button>)}</div>
          </Popover.Content>
        </Popover.Root>
        <Button className="send-button" type="submit" aria-label={t.send} title={t.send} disabled={!draft.trim() || sending || tooLong}>
          <PaperPlaneIcon />
        </Button>
      </div>
    </form>
    {dragging && <div className="drop-overlay">{t.drop}</div>}
  </section>;
}
