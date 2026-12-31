import { useEffect, useRef, useState } from "react";
import { ChatOptionDialog, CompactMenu, type ChatOption } from "./ChatOptions";
import { invoke } from "@tauri-apps/api/core";
import { ContextMenu, Button, DropdownMenu, TextField } from "@radix-ui/themes";
import { PlusIcon, ChevronDownIcon, Cross2Icon, DrawingPinIcon, MagnifyingGlassIcon, SpeakerOffIcon } from "@radix-ui/react-icons";
import { presenceDot, Brand, Empty, GroupAvatar, ProfileAvatar, ToolButton, TypingIndicator } from "./ui";
import { RecipientDialog } from "./RecipientDialog";
import type { Strings } from "./strings";
import { PUBLIC_CHAT, type Conversation, type Presence, type Snapshot } from "./types";

const statuses: Presence[] = ["online", "away", "busy", "offline"];
const filters = ["all", "unreadFilter", "pinned"] as const;

export function Directory({ snapshot, t, open, onPresence, query, onQuery, onSettings, onChanged }: {
  snapshot: Snapshot; t: Strings; open: (peer: string) => void; onPresence: (value: Presence) => void;
  query: string; onQuery: (value: string) => void; onSettings: () => void; onChanged: () => void;
}) {
  const { settings, conversations } = snapshot;
  const [option,setOption] = useState<ChatOption>();
  const [failed,setFailed] = useState(false);
  const fa = settings.language === "fa";
  const [filter, setFilter] = useState<typeof filters[number]>("all");
  const [dialog, setDialog] = useState<"broadcast" | "room">();
  const [broadcastQueued, setBroadcastQueued] = useState(false);
  const dialogTrigger = useRef<HTMLButtonElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const time = new Intl.DateTimeFormat(settings.language, { timeStyle: "short" });
  const date = new Intl.DateTimeFormat(settings.language, { calendar:settings.calendar || undefined, month: "short", day: "numeric" });
  const today = new Date().toDateString();
  const search = query.trim().toLocaleLowerCase();
  const contacts = conversations.filter(item => item.typing || item.time !== null || item.pinned || item.presence !== "offline");
  const unread = contacts.reduce((count, item) => count + item.unread, 0);
  const items = contacts.filter(item => {
    if (filter === "unreadFilter" && !item.unread) return false;
    if (filter === "pinned" && !item.pinned) return false;
    return [item.contact.name || t.chatRoom, item.contact.username, Object.values(item.contact.personal).join(' '), item.last].some(text => text?.toLocaleLowerCase().includes(search));
  }).sort((a, b) => Number(b.pinned) - Number(a.pinned) || (b.time ?? 0) - (a.time ?? 0) ||
    a.contact.name.localeCompare(b.contact.name, settings.language));

  useEffect(() => {
    function focusSearch(event: KeyboardEvent) {
      const key = settings.searchWithF ? "KeyF" : "KeyK";
      if (event.ctrlKey && !event.altKey && !event.shiftKey && event.code === key
        && !document.querySelector('[role="dialog"]')) {
        event.preventDefault();
        input.current?.select();
      }
    }
    window.addEventListener("keydown", focusSearch);
    return () => window.removeEventListener("keydown", focusSearch);
  }, [settings.searchWithF]);

  function row(item: Conversation) {
    const contact = item.contact;
    const room = item.roomMembers != null;
    const run = (command:string, args = {}) => void invoke(command,{peer:contact.id,...args}).catch(()=>setFailed(true));
    return <ContextMenu.Root key={contact.id}><ContextMenu.Trigger><button className="person-row data-[unread=true]:[&_strong]:font-bold data-[unread=true]:[&_small]:text-ink
      data-[unread=true]:[&_time]:text-accent-text [&_.avatar-wrap]:cursor-pointer
      [&_.avatar-wrap]:rounded-[50%] [&_.avatar-wrap:hover]:[outline:2px_solid_var(--ring)]
      [&_.avatar-wrap:hover]:[outline-offset:2px] flex items-center gap-3 text-start w-full p-2.5 min-h-17
      rounded-lg flex-none hover:bg-subtle active:bg-soft" data-unread={item.unread > 0} key={contact.id} type="button" onClick={e => {
      if (!room && (e.target as Element).closest(".avatar-wrap")) setOption({item,kind:"profile"});
      else open(contact.id);
    }}>
      {room ? <GroupAvatar /> :
        <ProfileAvatar person={contact} presence={item.presence} />}
      <span className="person-copy flex-1 grid min-w-0 gap-[3px]">
        <span className="flex items-center gap-1.5 min-w-0"><strong className="truncate min-w-0 text-[15px] font-semibold"><bdi>{contact.name || t.chatRoom}</bdi></strong>
          {item.muted && <span className="inline-flex flex-none text-muted [&_svg]:size-3.5" role="img" aria-label={t.notificationsMuted} title={t.notificationsMuted}><SpeakerOffIcon /></span>}
        </span>
        <small className="truncate min-w-0 text-muted text-[13px]">{item.typing ? <TypingIndicator label={t.typing} /> : !settings.hidePreviews && (item.last || item.lastFile)
          ? <bdi>{item.last || t.file}</bdi> : room ? `${item.roomMembers?.toLocaleString(settings.language)} ${t.members}`
          : <>{t[item.presence]}{contact.username && <> · <bdi>{contact.username}</bdi></>}</>}</small>
      </span>
      <span className="grid [justify-items:end] gap-1 text-muted text-[12px] tabular-nums">
        {item.time !== null && <time>{new Date(item.time).toDateString() === today ? time.format(item.time) : date.format(item.time)}</time>}
        <span className="flex gap-1.5 items-center">
          {item.pinned && <DrawingPinIcon aria-label={t.pinned} />}
          {item.unread > 0 && <span className="font-[650] text-white bg-accent px-[5px] text-center min-w-5 leading-5 rounded-[12px]" aria-label={`${item.unread} ${t.unread}`}>
            {item.unread > 99 ? "99+" : item.unread.toLocaleString(settings.language)}
          </span>}
        </span>
      </span>
    </button></ContextMenu.Trigger><CompactMenu>
      {!room && <ContextMenu.Item onSelect={()=>setOption({item,kind:"profile"})}>{t.info}</ContextMenu.Item>}
      <ContextMenu.Item onSelect={()=>run("preference",{pinned:!item.pinned,muted:item.muted})}>{item.pinned?t.unpin:t.pin}</ContextMenu.Item>
      <ContextMenu.Item onSelect={()=>item.muted ? run("preference",{pinned:item.pinned,muted:false}) : setOption({item,kind:"mute"})}>{item.muted?t.unmute:t.mute}</ContextMenu.Item>
      <ContextMenu.Item onSelect={()=>item.unread ? run("chat_action",{delete:false}) : run("mark_unread")}>
        {item.unread ? (fa ? "خوانده شد" : "Mark as read") : (fa ? "خوانده‌نشده" : "Mark as unread")}
      </ContextMenu.Item>
      <ContextMenu.Separator />
      <ContextMenu.Item color="red" onSelect={()=>setOption({item,kind:"delete"})}>{fa?"حذف چت":"Delete chat"}</ContextMenu.Item>
    </CompactMenu></ContextMenu.Root>;
  }

  return <main className="data-[compact=true]:[&_.person-row]:py-1 data-[compact=true]:[&_.person-row]:min-h-13
    data-[compact=true]:[&_.person-row_.avatar-wrap]:[--diameter:34px] data-[compact=true]:[&_.shared-icon]:size-8.5
    data-[compact=true]:[&_.person-copy]:gap-0 flex flex-col min-h-0 flex-1 w-full max-w-190 mx-auto
    motion-safe:animate-[enter_160ms_var(--ease)]" data-compact={settings.compactList}>
    {option && <ChatOptionDialog calendar={settings.calendar} option={option} close={()=>setOption(undefined)} fa={fa} t={t} />}
    {failed && <button className="inline-error" onClick={()=>setFailed(false)}>{t.failed} ×</button>}
    <header className="flex items-center gap-3 flex-none min-h-15 px-4 [@media(max-width:400px)]:px-3 [@media(max-width:400px)]:gap-1 justify-between
      [@media(max-height:500px)]:min-h-[53px] [@media(max-height:500px)]:py-1.5">
      <Brand />
      <div className="flex items-center gap-1 [&_.rt-IconButton]:p-0 [&_.rt-IconButton]:box-border">
        <button type="button" className="public-chat whitespace-nowrap inline-flex items-center gap-1.5 px-1.5 h-9 rounded-lg text-[13px] font-semibold hover:bg-soft hover:text-accent-text"
          title={t.publicChat} aria-label={t.publicChat} aria-description={snapshot.publicUnread ? `${snapshot.publicUnread.toLocaleString(settings.language)} ${t.unread}` : undefined}
          onClick={() => open(PUBLIC_CHAT)}>
          <img className="size-6" src="/art/public.svg" alt="" />
          <span className="[@media(max-width:385px)]:hidden">{t.publicChat}</span>
          <span className="[@media(width>385px)]:hidden">{fa ? "عمومی" : "Public"}</span>
          {snapshot.publicUnread > 0 && <span className="text-[11px] tabular-nums bg-accent text-white px-1 min-w-4.5 leading-4.5 rounded-full" dir="ltr" aria-hidden="true">
            {snapshot.publicUnread > 99 ? "99+" : snapshot.publicUnread.toLocaleString(settings.language)}
          </span>}
        </button>
        <ToolButton label={t.broadcast} aria-haspopup="dialog" onClick={event => {
          dialogTrigger.current = event.currentTarget; setBroadcastQueued(false); setDialog("broadcast");
        }}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
          <path d="M4 5a15 15 0 0 1 15 15M4 11a9 9 0 0 1 9 9" />
          <circle cx="5" cy="19" r="1.5" fill="currentColor" stroke="none" />
        </svg></ToolButton>
        <ToolButton className="relative [&_.shared-icon]:size-8" label={t.createRoom} aria-haspopup="dialog" onClick={event => {
          dialogTrigger.current = event.currentTarget; setBroadcastQueued(false); setDialog("room");
        }}>
          <GroupAvatar />
          <span className="absolute bottom-0 end-0 rounded-full bg-accent text-white shadow-[0_0_0_1.5px_var(--surface)]">
            <PlusIcon className="block size-3.5" />
          </span>
        </ToolButton>
      </div>
    </header>
    <div className="[@media(max-width:390px)]:px-3 px-4.5 py-0">
      <TextField.Root className="people-search [@media(max-width:355px)]:[&_kbd]:hidden" placeholder={t.search} aria-label={t.search} ref={input}
        value={query} onChange={event => onQuery(event.target.value)} dir="auto"
        onKeyDown={event => {
          if (event.key === "Escape") onQuery("");
          if (event.key === "Enter" && search && items.length === 1) open(items[0].contact.id);
        }}>
        <TextField.Slot><MagnifyingGlassIcon /></TextField.Slot>
        <TextField.Slot>{query ? <ToolButton label={t.clear} onClick={() => { onQuery(""); input.current?.focus(); }}><Cross2Icon /></ToolButton>
          : <kbd className="text-[11px] font-sans text-muted [border:1px_solid_var(--control)] px-[5px] py-[1px] rounded-[5px]" dir="ltr">Ctrl {settings.searchWithF ? "F" : "K"}</kbd>}</TextField.Slot>
      </TextField.Root>
      <div className="chat-filters flex mt-2 gap-3" role="group" aria-label={t.chats}>
        {filters.map(key => <button className="flex-1 whitespace-nowrap h-9.5 flex items-center justify-center gap-1.5 text-muted text-[13px] font-medium
          hover:text-ink aria-pressed:text-accent-text aria-pressed:font-bold" key={key} type="button" aria-pressed={key === filter} onClick={() => setFilter(key)}>
          {t[key]}{key === "unreadFilter" && unread > 0 && <span className="text-[12px] tabular-nums text-accent-text">{unread > 99 ? "99+" : unread.toLocaleString(settings.language)}</span>}
        </button>)}
      </div>
    </div>
    {dialog && <RecipientDialog mode={dialog} t={t} language={settings.language}
      people={conversations.filter(item => dialog === "broadcast" ? item.available : item.managedRooms)
        .sort((a, b) => a.contact.name.localeCompare(b.contact.name, settings.language))}
      onClose={() => {
        setDialog(undefined);
        window.setTimeout(() => dialogTrigger.current?.focus(), 0);
      }} onDone={room => {
        setDialog(undefined);
        onChanged();
        if (room) open(room);
        else {
          setBroadcastQueued(true);
          window.setTimeout(() => dialogTrigger.current?.focus(), 0);
        }
      }} />}
    {broadcastQueued && <div className="[&_.rt-IconButton]:size-7 flex items-center justify-between gap-2 mx-4.5 my-1 [padding-inline:10px_3px]
      rounded-[8px] bg-soft text-accent-text" role="status">
      <span>{t.broadcastQueued}</span>
      <ToolButton label={t.close} onClick={() => setBroadcastQueued(false)}><Cross2Icon /></ToolButton>
    </div>}
    {snapshot.networkError && <p className="inline-error" role="alert" title={snapshot.networkError}>{t.networkError}</p>}
    <div className="flex-1 min-h-0 overflow-y-auto px-2 py-1 flex flex-col motion-safe:animate-[enter_160ms_var(--ease)]" key={filter}>
      {items.length > 0 ? items.map(row) : search
        ? <Empty type="search" title={t.nothing}>{t.nothingBody}</Empty>
        : filter === "pinned" ? <Empty type="pin" title={t.noPins}>{t.pinHint}</Empty>
        : filter === "unreadFilter" ? <Empty type="read" title={t.noUnread}>{t.unreadHint}</Empty>
        : <Empty type="chat" title={t.noChats}>{t.noChatsBody}</Empty>}
    </div>
    <footer className="account [&_.avatar-wrap]:[--diameter:39px]
      [@media(max-height:500px)]:py-[9px] flex items-center gap-3 [border-block-start:1px_solid_var(--line)]
      bg-canvas px-4 py-2.5 [@media(max-width:355px)]:gap-1.5 [@media(max-width:355px)]:px-3">
      <ProfileAvatar person={settings} />
      <div className="flex-1 grid min-w-0 gap-[3px]"><strong className="truncate min-w-0 text-[15px] font-semibold"><bdi>{settings.name}</bdi></strong><small className="truncate min-w-0 text-muted text-[13px]"><bdi>{snapshot.username}</bdi></small></div>
      <DropdownMenu.Root>
        <DropdownMenu.Trigger><Button variant="ghost" color="gray" size="2" className="presence-menu">
          <span className={`${presenceDot} size-2`} data-status={settings.presence} /> {t[settings.presence]} <ChevronDownIcon />
        </Button></DropdownMenu.Trigger>
        <DropdownMenu.Content align="end" sideOffset={6} collisionPadding={10}>
          <DropdownMenu.RadioGroup value={settings.presence} onValueChange={value => onPresence(value as Presence)}>
            {statuses.map(status => <DropdownMenu.RadioItem key={status} value={status}>
              <span className={`${presenceDot} size-2`} data-status={status} /> {t[status]}
            </DropdownMenu.RadioItem>)}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content>
      </DropdownMenu.Root>
      <ToolButton label={t.settings} onClick={onSettings}><img className="size-6.5" src="/art/gear.png" alt="" /></ToolButton>
    </footer>
  </main>;
}
