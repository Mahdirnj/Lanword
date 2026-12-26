import { useEffect, useRef, useState } from "react";
import { Button, DropdownMenu, TextField } from "@radix-ui/themes";
import { ChevronDownIcon, Cross2Icon, DrawingPinIcon, MagnifyingGlassIcon, SpeakerOffIcon } from "@radix-ui/react-icons";
import { Brand, Empty, ProfileAvatar, ToolButton } from "./ui";
import type { Strings } from "./strings";
import type { Conversation, Presence, Snapshot } from "./types";

const statuses: Presence[] = ["online", "away", "busy", "offline"];
const filters = ["all", "unreadFilter", "pinned"] as const;

export function Directory({ snapshot, t, open, onPresence, query, onQuery, onSettings }: {
  snapshot: Snapshot; t: Strings; open: (peer: string) => void; onPresence: (value: Presence) => void;
  query: string; onQuery: (value: string) => void; onSettings: () => void;
}) {
  const { settings, conversations } = snapshot;
  const [filter, setFilter] = useState<typeof filters[number]>("all");
  const input = useRef<HTMLInputElement>(null);
  const time = new Intl.DateTimeFormat(settings.language, { timeStyle: "short" });
  const date = new Intl.DateTimeFormat(settings.language, { month: "short", day: "numeric" });
  const today = new Date().toDateString();
  const search = query.trim().toLocaleLowerCase();
  const contacts = conversations.filter(item => item.time !== null || item.pinned || item.presence !== "offline");
  const unread = contacts.reduce((count, item) => count + item.unread, 0);
  const items = contacts.filter(item => {
    if (filter === "unreadFilter" && !item.unread) return false;
    if (filter === "pinned" && !item.pinned) return false;
    return [item.contact.name, item.contact.username, item.last].some(text => text?.toLocaleLowerCase().includes(search));
  }).sort((a, b) => Number(b.pinned) - Number(a.pinned) || (b.time ?? 0) - (a.time ?? 0) ||
    a.contact.name.localeCompare(b.contact.name, settings.language));

  useEffect(() => {
    function focusSearch(event: KeyboardEvent) {
      if (event.ctrlKey && event.code === "KeyK" && !document.querySelector('[role="dialog"]')) {
        event.preventDefault();
        input.current?.select();
      }
    }
    window.addEventListener("keydown", focusSearch);
    return () => window.removeEventListener("keydown", focusSearch);
  }, []);

  function row(item: Conversation) {
    const contact = item.contact;
    return <button className="person-row" data-unread={item.unread > 0} key={contact.id} type="button" onClick={() => open(contact.id)}>
      <ProfileAvatar person={contact} presence={item.presence} />
      <span className="person-copy">
        <span className="contact-name"><strong><bdi>{contact.name}</bdi></strong>
          {item.muted && <span className="muted-icon" role="img" aria-label={t.notificationsMuted} title={t.notificationsMuted}><SpeakerOffIcon /></span>}
        </span>
        <small>{item.last || item.lastFile
          ? <bdi>{item.last || t.file}</bdi> : <>{t[item.presence]}{contact.username && <> · <bdi>{contact.username}</bdi></>}</>}</small>
      </span>
      <span className="person-meta">
        {item.time !== null && <time>{new Date(item.time).toDateString() === today ? time.format(item.time) : date.format(item.time)}</time>}
        <span className="row-badges">
          {item.pinned && <DrawingPinIcon aria-label={t.pinned} />}
          {item.unread > 0 && <span className="unread" aria-label={`${item.unread} ${t.unread}`}>
            {item.unread > 99 ? "99+" : item.unread.toLocaleString(settings.language)}
          </span>}
        </span>
      </span>
    </button>;
  }

  return <main className="directory">
    <header className="appbar">
      <Brand />
      <ToolButton className="gear" label={t.settings} onClick={onSettings}>
        <img src="/art/gear.png" alt="" />
      </ToolButton>
    </header>
    <div className="directory-controls">
      <TextField.Root className="people-search" placeholder={t.search} aria-label={t.search} ref={input}
        value={query} onChange={event => onQuery(event.target.value)} dir="auto"
        onKeyDown={event => {
          if (event.key === "Escape") onQuery("");
          if (event.key === "Enter" && search && items.length === 1) open(items[0].contact.id);
        }}>
        <TextField.Slot><MagnifyingGlassIcon /></TextField.Slot>
        <TextField.Slot>{query ? <ToolButton label={t.clear} onClick={() => { onQuery(""); input.current?.focus(); }}><Cross2Icon /></ToolButton>
          : <kbd dir="ltr">Ctrl K</kbd>}</TextField.Slot>
      </TextField.Root>
      {(contacts.length > 0 || filter !== "all") && <div className="filters" role="group" aria-label={t.chats}>
        {filters.map(key => <button key={key} type="button" aria-pressed={key === filter} onClick={() => setFilter(key)}>
          {t[key]}{key === "unreadFilter" && unread > 0 && <span>{unread.toLocaleString(settings.language)}</span>}
        </button>)}
      </div>}
    </div>
    {snapshot.networkError && <p className="inline-error" role="alert" title={snapshot.networkError}>{t.networkError}</p>}
    <div className="people-list" key={filter}>
      {items.length > 0 ? items.map(row) : search || filter !== "all"
        ? <Empty type="search" title={t.nothing}>{search ? t.nothingBody : t.noResults}</Empty>
        : <Empty type="chat" title={t.noChats}>{t.noChatsBody}</Empty>}
    </div>
    <footer className="account">
      <ProfileAvatar person={settings} presence={settings.presence} />
      <div className="account-name"><strong><bdi>{settings.name}</bdi></strong><small><bdi>{snapshot.username}</bdi></small></div>
      <DropdownMenu.Root>
        <DropdownMenu.Trigger><Button variant="ghost" color="gray" size="2" className="presence-menu">
          <span className="status-dot" data-status={settings.presence} /> {t[settings.presence]} <ChevronDownIcon />
        </Button></DropdownMenu.Trigger>
        <DropdownMenu.Content>
          <DropdownMenu.RadioGroup value={settings.presence} onValueChange={value => onPresence(value as Presence)}>
            {statuses.map(status => <DropdownMenu.RadioItem key={status} value={status}>
              <span className="status-dot" data-status={status} /> {t[status]}
            </DropdownMenu.RadioItem>)}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content>
      </DropdownMenu.Root>
    </footer>
  </main>;
}
