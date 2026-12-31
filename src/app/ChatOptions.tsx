import { Button, ContextMenu, Dialog, Flex } from "@radix-ui/themes";
import { FileTabs } from "./FileTabs";
import { invoke } from "@tauri-apps/api/core";
import { useState, type ComponentProps } from "react";
import type { Conversation } from "./types";
import type { Strings } from "./strings";
import { ProfileAvatar } from "./ui";

// Radix flips horizontal menus but neither side may fit in a narrow chat window.
function fitMenu(node: HTMLDivElement | null) {
  const wrapper = node?.parentElement;
  if (!node || !wrapper) return;
  const place = () => {
    const rect = wrapper.getBoundingClientRect();
    const x = Math.max(8, Math.min(rect.left, innerWidth - rect.width - 8));
    const y = Math.max(8, Math.min(rect.top, innerHeight - rect.height - 8));
    node.style.translate = (x - rect.left) + "px " + (y - rect.top) + "px";
  };
  const mutation = new MutationObserver(place);
  mutation.observe(wrapper, { attributes:true, attributeFilter:["style"] });
  const resize = new ResizeObserver(place);
  resize.observe(wrapper);
  window.addEventListener("resize", place);
  place();
  return () => { mutation.disconnect(); resize.disconnect(); window.removeEventListener("resize", place); };
}

export function CompactMenu(props: ComponentProps<typeof ContextMenu.Content>) {
  return <ContextMenu.Content {...props} className="compact-menu" size="1" collisionPadding={8} ref={fitMenu} />;
}

export type ChatOption = { item: Conversation; kind: "mute" | "delete" | "profile" };
export function ChatOptionDialog({ option, close, fa, t, calendar }: { calendar?:string; option:ChatOption; close:()=>void; fa:boolean; t:Strings }) {
  const { item,kind } = option;
  const person = item.contact;
  const fullName = [person.personal.firstName, person.personal.lastName].join(" ").trim();
  const [failed,setFailed] = useState(false);
  const [busy,setBusy] = useState(false);
  async function apply(duration?: number) {
    setBusy(true);
    try {
      if (kind === "delete") await invoke("chat_action",{peer:person.id,delete:true});
      else await invoke("preference",{peer:person.id,pinned:item.pinned,muted:true,duration});
      close();
    } catch { setFailed(true); setBusy(false); }
  }
  return <Dialog.Root open onOpenChange={v => {if (!v && !busy) close();}}>
    <Dialog.Content maxWidth={kind==="profile"?"430px":"350px"} aria-describedby={undefined}>
      <Dialog.Title size="4">{kind === "profile" ? t.info : kind === "mute" ? t.mute : fa ? "حذف چت" : "Delete chat"}</Dialog.Title>
      <div className="person-summary [&_.avatar-wrap]:[--diameter:54px] [&_small]:text-muted [&_small]:block flex items-center
        gap-3 py-[10px_18px] wrap-anywhere">
        {item.roomMembers == null && <ProfileAvatar person={person} presence={item.presence} />}
        <div><strong dir="auto">{person.name || t.chatRoom}</strong>
          {person.username && <small><bdi>{person.username}</bdi> · {t[item.presence]}</small>}</div>
      </div>
      {kind === "profile" && (fullName || person.personal.about) && <div className="contact-details max-w-57.5 px-2.25 py-1.5 whitespace-pre-wrap wrap-anywhere text-[13px] [&_div]:text-muted [&_p]:m-0">
        <bdi>{fullName}</bdi>
        <p dir="auto">{person.personal.about}</p>
      </div>}
      {kind==="profile" && <FileTabs peer={person.id} fa={fa} t={t} calendar={calendar}/>}
      {kind === "delete" && <p>{fa ? "تاریخچه و پیش‌نویس این گفتگو از دستگاه شما حذف می‌شود. دانلودها، عضویت گروه و ارسال‌های در صف باقی می‌مانند." : "Clear this conversation and draft on this device. Downloads, group membership and queued sends are kept."}</p>}
      {kind === "mute" && <Flex direction="column" gap="2">
        {[1,24,0].map((n,i)=><Button key={n} disabled={busy} variant="soft" onClick={()=>apply(n)}>{(fa ? ["یک ساعت","یک روز","همیشه"] : ["1 hour","1 day","Always"])[i]}</Button>)}
      </Flex>}
      {failed && <p role="alert">{t.failed}</p>}
      <Flex justify="end" mt="4" gap="2">
        <Button color="gray" variant="soft" onClick={close} disabled={busy}>{t.close}</Button>
        {kind === "delete" && <Button color="red" disabled={busy} onClick={()=>apply()}>{t.erase}</Button>}
      </Flex>
    </Dialog.Content>
  </Dialog.Root>;
}
