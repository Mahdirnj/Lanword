import { useState } from "react";
import groupLogo from "../../src-tauri/assets/avatars/group.png";
import { IconButton } from "@radix-ui/themes";
import { CheckIcon, PersonIcon, DrawingPinIcon, CheckCircledIcon } from "@radix-ui/react-icons";
import { forwardRef, type ComponentProps, type ElementRef, type ReactNode } from "react";
import type { Contact, Presence, Settings } from "./types";
import { strings } from "./strings";

export const presenceDot = "inline-block flex-none rounded-[50%] bg-(--slate-9) data-[status=online]:bg-(--green-9) data-[status=away]:bg-(--amber-9) data-[status=busy]:bg-(--red-9)";

// Shared by the conversation and the message preview in settings.
export function chatFontSize(size: Settings["messageSize"]) {
  if (size === "auto") return "clamp(14px, 11.5px + 0.45vw + 0.15vh, 18px)";
  return typeof size === "number" ? size : { small: 13, normal: 15, large: 18 }[size];
}

export const messageBubble = "min-w-[5em] rounded-[0.8em] wrap-anywhere shadow-(--shadow-message) px-[0.8em] pt-[0.55em] pb-[0.4em]";
export const messageText = "whitespace-pre-wrap m-0 leading-[1.55]";
export const messageFooter = "flex flex-wrap items-center [justify-content:end] gap-[5px] mt-0.5 text-(--caption) text-[max(11px,0.73em)] empty:hidden";

const presets = Object.values(import.meta.glob<string>("../../src-tauri/assets/avatars/*.jpg", {
  eager: true, import: "default", query: "?inline",
}));

export function TypingIndicator({ label }: { label: string }) {
  return <span className="[&_i]:size-0.75 [&_i]:rounded-[50%] [&_i]:bg-current
    motion-safe:[&_i]:animate-[typing-dot_1.1s_ease-in-out_infinite]
    motion-safe:[&_i:nth-child(2)]:[animation-delay:130ms]
    motion-safe:[&_i:nth-child(3)]:[animation-delay:260ms] text-accent-text font-medium" role="status">{label}<span className="inline-flex gap-0.5 ms-1" aria-hidden="true"><i /><i /><i /></span></span>;
}

export function GroupAvatar() {
  return <img className="shared-icon size-11 flex-none object-contain" src={groupLogo} alt="" draggable={false} />;
}

const colors = ["blue", "amber", "teal", "violet", "crimson", "slate"];

export function ProfileAvatar({ person, presence }: {
  person: Pick<Contact, "avatar" | "photo" | "name">;
  presence?: Presence;
}) {
  const color = colors[person.avatar] ?? colors[0];
  const initial = Array.from(person.name.trim())[0]?.toLocaleUpperCase();
  return <span className={`avatar-wrap size-(--diameter) [--diameter:44px] relative inline-flex flex-none`}>
    {person.photo ? <img className="size-full rounded-[50%] object-cover" src={person.photo} draggable={false} alt="" /> :
      <span className="[&_svg]:size-[48%] size-full rounded-[50%] object-cover grid place-items-center
        text-[calc(var(--diameter)*0.43)] leading-none font-bold"
        style={{ backgroundColor: `var(--${color}-4)`, color: `var(--${color}-11)` }} aria-hidden="true">{initial || <PersonIcon />}</span>}
    {presence && <span className={`avatar-presence ${presenceDot} size-3.25 absolute inset-e-0 inset-be-0 [border:2px_solid_var(--surface)]`} data-status={presence} aria-hidden="true" />}
  </span>;
}

export const ToolButton = forwardRef<ElementRef<typeof IconButton>, ComponentProps<typeof IconButton> & { label: string }>(
  function ToolButton({ label, children, ...props }, ref) {
    return <IconButton ref={ref} type="button" variant="ghost" color="gray" aria-label={label} title={label} {...props}>{children}</IconButton>;
  },
);

export function Brand() {
  return <span className="brand select-none inline-flex gap-2 items-center text-[21px] font-extrabold tracking-[-.8px]" dir="ltr">
    <img className="size-9 -ms-1" src="/art/brand.png" alt="" />
    Lanword
  </span>;
}

export function Empty({ type, title, children }: { type: "chat" | "search" | "pin" | "read"; title: string; children: ReactNode }) {
  return (
    <div className="[@media(max-height:500px)]:p-2 flex-1 min-h-min grid content-center justify-items-center text-center p-[16px_21px_30px]">
      <div className="relative" aria-hidden="true">
        <img className="size-24 [@media(max-height:500px)]:size-16" src={type === "search" ? "/art/search.png" : "/art/chat.png"} alt="" />
        {(type === "pin" || type === "read") && <span className="absolute bottom-1 end-0 grid place-items-center size-7 rounded-full bg-surface text-accent-text shadow-(--shadow-control)">
          {type === "pin" ? <DrawingPinIcon /> : <CheckCircledIcon />}
        </span>}
      </div>
      <h2 className="text-[18px] leading-[1.4] m-[12px_0_5px] font-[650]">{title}</h2><p className="m-0 text-muted text-[14px] max-w-[28ch] leading-[1.55] text-balance">{children}</p>
    </div>
  );
}

export function AvatarChoices({ value, onChange }: {
  value: Settings; onChange: (avatar: number, photo: string | null) => void;
}) {
  const t = strings[value.language];
  const [initials, setInitials] = useState(false);
  return <div className="avatar-gallery col-span-full p-[9px_16px_12px] bg-canvas rounded-lg">
    <div className="flex items-center justify-between gap-1.5 flex-wrap">
      <strong className="block text-[13px] font-semibold">{t.avatar}</strong>
      <div className="flex gap-0.5 p-0.75 rounded-[9px] bg-line" role="group" aria-label={t.avatar}>
        <button className="text-[12px] px-2.75 py-1 rounded-md text-muted aria-pressed:bg-surface aria-pressed:text-accent-text
          aria-pressed:shadow-(--shadow-message)" type="button" aria-pressed={!initials} onClick={() => setInitials(false)}>{t.pictures}</button>
        <button className="text-[12px] px-2.75 py-1 rounded-md text-muted aria-pressed:bg-surface aria-pressed:text-accent-text
          aria-pressed:shadow-(--shadow-message)" type="button" aria-pressed={initials} onClick={() => setInitials(true)}>{t.initials}</button>
      </div>
    </div>
    <div className="avatars grid grid-cols-6 gap-2.5 justify-items-center mt-2.5" role="group" aria-label={initials ? t.initials : t.pictures}>
      {(initials ? t.characters : t.presetNames).map((name, index) => {
        const photo = initials ? null : presets[index];
        const avatar = initials ? index : value.avatar;
        const selected = value.photo === photo && value.avatar === avatar;
        return <button key={name} type="button" className="[.settings-body_&_.avatar-wrap]:[--diameter:clamp(27px,9vw,39px)] [&_.avatar-wrap]:w-full
          [&_.avatar-wrap]:h-auto [&_.avatar-wrap]:aspect-square [&_.avatar-wrap]:[--diameter:clamp(30px,10vw,43px)]
          hover:[outline:2px_solid_var(--control)]
          hover:outline-offset-2 w-full max-w-12 relative flex rounded-[50%]
          aria-pressed:[outline:2px_solid_var(--accent-text)] aria-pressed:outline-offset-2"
          aria-label={name} title={name} aria-pressed={selected} onClick={() => onChange(avatar, photo)}>
          <ProfileAvatar person={{ avatar, photo, name: value.name }} />
          {selected && <span className="[&_svg]:size-3 size-4.25 absolute -inset-e-0.75 -bottom-0.5 bg-accent text-white grid place-items-center
            [border:2px_solid_var(--surface)] rounded-[50%]"><CheckIcon /></span>}
        </button>;
      })}
    </div>
  </div>;
}
