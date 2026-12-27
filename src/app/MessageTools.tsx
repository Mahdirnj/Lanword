import { useEffect, useState } from "react";
import { CompactMenu } from "./ChatOptions";
import { invoke } from "@tauri-apps/api/core";
import { Button, ContextMenu, Dialog, Flex, TextArea, TextField } from "@radix-ui/themes";
import type { ReactNode } from "react";
import { PUBLIC_CHAT, type Conversation, type Message } from "./types";
import type { Strings } from "./strings";

type Mode = "search" | "pins" | "schedule" | "edit" | "remove" | "forward" | "info" | "paste";
export type Panel = { mode: Mode; message?: Message; image?: string };
type Result = { id: string; text: string; time: number; depth: number };
type Action = (command: string, args: Record<string, unknown>) => Promise<boolean>;
const labels = {
  en: { search:"Search messages", pins:"Pinned messages", schedule:"Schedule message", edit:"Edit message", remove:"Delete message", forward:"Forward to", info:"Message details", paste:"Send image?", hide:"Delete for me", all:"Delete for everyone", pin:"Pin message", unpin:"Unpin message", edited:"Edited", sent:"Sent", delivered:"Delivery confirmed", seen:"Read confirmed", scheduleHint:"Uses local time. If Lanword is closed, sends when reopened.", empty:"No matches", save:"Save", cancel:"Cancel send", removeHint:"Downloaded copies will remain on disk." },
  fa: { search:"جست‌وجوی پیام‌ها", pins:"پیام‌های سنجاق‌شده", schedule:"ارسال زمان‌بندی‌شده", edit:"ویرایش پیام", remove:"حذف پیام", forward:"ارسال به", info:"جزئیات پیام", paste:"تصویر ارسال شود؟", hide:"حذف برای من", all:"حذف برای همه", pin:"سنجاق پیام", unpin:"برداشتن سنجاق", edited:"ویرایش‌شده", sent:"ارسال", delivered:"تأیید تحویل", seen:"تأیید خواندن", scheduleHint:"بر اساس ساعت محلی. اگر برنامه بسته باشد، پس از اجرای مجدد ارسال می‌شود.", empty:"نتیجه‌ای نیست", save:"ذخیره", cancel:"لغو ارسال", removeHint:"نسخه‌های دانلودشده روی دیسک باقی می‌مانند." },
};
export const messageLabels = labels;

export function MessageMenu({ children, m, language, reply, open, react, t }: {
  children: ReactNode; m: Message; language: keyof typeof labels; reply: () => void;
  open: (mode: Mode) => void; react: (kind: string, value?: string) => void; t: Strings;
}) {
  const l = labels[language];
  return <ContextMenu.Root>
    <ContextMenu.Trigger>{children}</ContextMenu.Trigger>
    <CompactMenu>
      <div className="reaction-picker [&_[role=menuitem]]:p-[3px] [&_[role=menuitem]]:text-[17px] flex items-center gap-[3px]">{["👍","❤️","😂","👏","😮","😢","🙏","🔥"].map(emoji =>
        <ContextMenu.Item key={emoji} onSelect={() => react("react", emoji)}>{emoji}</ContextMenu.Item>)}</div>
      <ContextMenu.Separator />
      <ContextMenu.Item onSelect={reply}>{t.reply}</ContextMenu.Item>
      {m.outgoing && !m.file && <ContextMenu.Item onSelect={() => open("edit")}>{l.edit}</ContextMenu.Item>}
      {(!m.file || m.outgoing || m.transfer === "complete") && <ContextMenu.Item onSelect={() => open("forward")}>{l.forward}</ContextMenu.Item>}
      <ContextMenu.Item onSelect={() => react("pin")}>{m.pinned ? l.unpin : l.pin}</ContextMenu.Item>
      <ContextMenu.Item onSelect={() => open("info")}>{l.info}</ContextMenu.Item>
      <ContextMenu.Separator />
      <ContextMenu.Item color="red" onSelect={() => open("remove")}>{l.remove}</ContextMenu.Item>
    </CompactMenu>
  </ContextMenu.Root>;
}

export function MessageDialog({ panel, peer, calendar, language, t, conversations, action, jump, close, draft, clear }: {
  panel: Panel; calendar?:string; peer: string; language: keyof typeof labels; t: Strings; conversations: Conversation[];
  action: Action; jump: (id: string, depth: number) => void; close: () => void; draft: string; clear: () => void;
}) {
  const { mode, message: m } = panel;
  const l = labels[language];
  const [text, setText] = useState(mode === "schedule" ? draft : mode === "edit" ? m?.text ?? "" : "");
  const [date, setDate] = useState("");
  const [receipts, setReceipts] = useState<{name:string; deliveredAt?:number; seenAt?:number}[]>([]);
  useEffect(() => {
    if (mode === "info" && m?.outgoing && (peer === PUBLIC_CHAT || peer.startsWith("room-"))) {
      void invoke<typeof receipts>("audience", { id:m.id }).then(setReceipts).catch(() => setFailed(true));
    }
  }, [m,mode,peer]);
  const [items, setItems] = useState<Result[]>([]);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const [version, refresh] = useState(0);
  const query = mode === "search" || mode === "pins" ? text : "";
  const time = (ms: number) => new Date(ms).toLocaleString(language, { calendar, dateStyle:"medium", timeStyle:"medium" });
  useEffect(() => {
    if (!["pins", "search", "schedule"].includes(mode)) return;
    let active = true;
    const timer = setTimeout(() => {
      void invoke<Result[]>("chat_items", { peer, query, mode }).then(rows => {
        if (active) setItems(rows);
      }).catch(() => { if (active) setFailed(true); });
    }, query ? 160 : 0);
    return () => { active = false; clearTimeout(timer); };
  }, [peer, query, mode, version]);

  useEffect(() => {
    if (mode !== "schedule" || !items.length) return;
    const wait = items[0].time - Date.now();
    const timer = setTimeout(() => refresh(v => v + 1), wait > 0 ? Math.min(wait + 350, 2147483647) : 5000);
    return () => clearTimeout(timer);
  }, [items, mode]);

  async function run(cmd: string, args: Record<string, unknown>) {
    if (busy) return;
    setBusy(true);
    const ok = await action(cmd, args);
    setBusy(false);
    if (!ok) return setFailed(true);
    if (cmd === "schedule" && args.cancel) return refresh(v => v + 1);
    if (mode === "schedule" && text === draft) clear();
    close();
  }
  const change = (kind: string) => run("message_action", { peer, id:m?.id, outgoing:m?.outgoing, kind, value:text });
  const targets = [{ id: PUBLIC_CHAT, name:t.publicChat }, ...conversations.map(c => c.contact)]
    .filter(c => c.id !== peer && c.name.toLowerCase().includes(text.toLowerCase()));
  function forward(id: string) {
    if (!m) return;
    if (m.file) return run("offer_file", { peer:id, forwarded:[m.peer,m.id,m.outgoing] });
    return run(id === PUBLIC_CHAT || id.startsWith("room-") ? "send_shared" : "send_message", { peer:id, text:m.text });
  }
  return <Dialog.Root open onOpenChange={v => { if (!v && !busy) close(); }}>
    <Dialog.Content className="[&_small]:text-muted [&_small]:block [&_small]:text-[12px] [&_small]:my-1" maxWidth="430px" aria-describedby={undefined}>
      <Dialog.Title size="4">{l[mode]}</Dialog.Title>
      {["search","pins","forward"].includes(mode) && <TextField.Root autoFocus placeholder={l[mode]} value={text} onChange={e => setText(e.target.value)} />}
      {(mode === "schedule" || mode === "edit") && <TextArea autoFocus dir="auto" rows={4} maxLength={12000} value={text} onChange={e => setText(e.target.value)} />}
      {mode === "schedule" && <>
        <input aria-label={l.schedule} className="bg-surface text-ink [border:1px_solid_var(--line)] p-2 rounded-[6px] my-2.5" type="datetime-local" value={date} onChange={e => setDate(e.target.value)} />
        <small>{l.scheduleHint}</small>
      </>}
      {mode === "paste" && <img className="max-w-full max-h-[45vh] object-contain" src={panel.image} alt={l.paste} />}
      {mode === "remove" && <p dir="auto">{m?.file ? l.removeHint : m?.text.slice(0,200)}</p>}
      {mode === "info" && m && <div>
        <p>{m.outgoing ? l.sent : t.conversation} · {time(m.time)}</p>
        {m.deliveredAt && <p>{l.delivered} · {time(m.deliveredAt)}</p>}
        {m.seenAt && <p>{l.seen} · {time(m.seenAt)}</p>}
        {receipts.map((r,index) => <div key={index}><bdi>{r.name}</bdi>
          <small>{r.deliveredAt ? l.delivered + " · " + time(r.deliveredAt) : t.queued}</small>
          {r.seenAt && <small>{l.seen} · {time(r.seenAt)}</small>}
        </div>)}
        {m.edited && <p>{l.edited} · {time(m.edited)}</p>}
      </div>}
      <div className="[&>:is(button,div)]:block [&>:is(button,div)]:text-start [&>:is(button,div)]:w-full
        [&>:is(button,div)]:px-1.5 [&>:is(button,div)]:py-2.5
        [&>:is(button,div)]:[border-bottom:1px_solid_var(--line)] [&>:is(button,div)]:wrap-anywhere
        [&>button:hover]:bg-soft max-h-[45vh] overflow-y-auto">
        {mode === "forward" && targets.map(c => <button key={c.id} disabled={busy} onClick={() => forward(c.id)}>{c.name || t.chatRoom}</button>)}
        {items.map(item => mode === "schedule" ? <div key={item.id}><bdi>{item.text}</bdi><small>{time(item.time)}</small>
          <Button size="1" variant="soft" color="red" disabled={busy} onClick={() => run("schedule", { peer, cancel:item.id, due:0, text:"" })}>{l.cancel}</Button></div>
          : <button key={item.id} onClick={() => { close(); jump(item.id,item.depth); }}><bdi>{item.text}</bdi><small>{time(item.time)}</small></button>)}
        {((["search","pins"].includes(mode) && !items.length) || (mode === "forward" && !targets.length)) && <p>{l.empty}</p>}
      </div>
      {failed && <p role="alert">{t.failed}</p>}
      <Flex gap="2" justify="end" wrap="wrap" mt="4">
        <Button color="gray" variant="soft" disabled={busy} onClick={close}>{t.close}</Button>
        {mode === "edit" && <Button disabled={busy || !text.trim()} onClick={() => change("edit")}>{l.save}</Button>}
        {mode === "paste" && <Button disabled={busy} onClick={() => run("offer_file", { peer, image:panel.image?.split(",")[1] })}>{t.send}</Button>}
        {mode === "schedule" && <Button disabled={busy || !text.trim() || !(Date.parse(date)>Date.now())} onClick={() => run("schedule", { peer, text, due:Date.parse(date) })}>{l.schedule}</Button>}
        {mode === "remove" && <>
          <Button color="red" variant="soft" disabled={busy} onClick={() => change("hide")}>{l.hide}</Button>
          {m?.outgoing && <Button color="red" disabled={busy} onClick={() => change("remove")}>{l.all}</Button>}
        </>}
      </Flex>
    </Dialog.Content>
  </Dialog.Root>;
}
