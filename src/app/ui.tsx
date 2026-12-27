import { useState } from "react";
import groupLogo from "../../src-tauri/assets/avatars/group.png";
import { IconButton } from "@radix-ui/themes";
import { CheckIcon, PersonIcon } from "@radix-ui/react-icons";
import { forwardRef, type ComponentProps, type ElementRef, type ReactNode } from "react";
import type { Contact, Presence, Settings } from "./types";
import { strings } from "./strings";

export const presenceDot = "inline-block flex-none rounded-[50%] bg-[#8b96ab] data-[status=online]:bg-[#19b47e] data-[status=away]:bg-[#e9a43c] data-[status=busy]:bg-[#ee5976]";

// Shared by the conversation and the message preview in settings.
export const messageBubble = "min-w-18.5 rounded-[15px] wrap-anywhere [box-shadow:0_1px_3px_#16224c0d]";
export const messageText = "whitespace-pre-wrap m-0 leading-[1.55] text-[15px] data-[size=small]:text-[13px] data-[size=large]:text-[18px]";
export const messageFooter = "flex items-center [justify-content:end] gap-[5px] mt-[3px] text-(--caption) text-[11px] empty:hidden";

const presets = Object.values(import.meta.glob<string>("../../src-tauri/assets/avatars/*.jpg", {
  eager: true, import: "default", query: "?inline",
}));

export function TypingIndicator({ label }: { label: string }) {
  return <span className="[&_i]:size-[3px] [&_i]:rounded-[50%] [&_i]:bg-current
    motion-safe:[&_i]:animate-[typing-dot_1.1s_ease-in-out_infinite]
    motion-safe:[&_i:nth-child(2)]:[animation-delay:130ms]
    motion-safe:[&_i:nth-child(3)]:[animation-delay:260ms] text-accent-text font-medium" role="status">{label}<span className="inline-flex gap-0.5 ms-1" aria-hidden="true"><i /><i /><i /></span></span>;
}

export function GroupAvatar() {
  return <img className="shared-icon size-11 grid place-items-center flex-none rounded-[14px] object-contain transform-[scale(1.13)]" src={groupLogo} alt="" draggable={false} />;
}

const colors = [
  "[--top:#7e9fff] [--base:#3d50c6]",
  "[--top:#feb365] [--base:#b35022]",
  "[--top:#46cab3] [--base:#087c79]",
  "[--top:#b79bff] [--base:#7343c8]",
  "[--top:#ff90a5] [--base:#c43b6a]",
  "[--top:#8ea4bb] [--base:#48566f]",
];

export function ProfileAvatar({ person, presence }: {
  person: Pick<Contact, "avatar" | "photo" | "name">;
  presence?: Presence;
}) {
  const color = colors[person.avatar] ?? colors[0];
  const initial = Array.from(person.name.trim())[0]?.toLocaleUpperCase();
  return <span className={`avatar-wrap size-[var(--diameter)] [--diameter:44px] relative inline-flex flex-none ${color}`}>
    {person.photo ? <img className="size-full rounded-[50%] object-cover" src={person.photo} draggable={false} alt="" /> :
      <span className="[&_svg]:size-[48%] size-full rounded-[50%] object-cover grid place-items-center
        [background:linear-gradient(155deg,var(--top),var(--base)_92%)] text-[length:calc(var(--diameter)_*_.43)]
        leading-none font-semibold text-white [text-shadow:0_1px_2px_#18203c24]
        [box-shadow:inset_0_1px_1px_#ffffff42,inset_0_-1px_2px_#12204820]" aria-hidden="true">{initial || <PersonIcon />}</span>}
    {presence && <span className={`avatar-presence ${presenceDot} size-[13px] absolute end-0 [inset-block-end:0] [border:2px_solid_var(--surface)]`} data-status={presence} aria-hidden="true" />}
  </span>;
}

export const ToolButton = forwardRef<ElementRef<typeof IconButton>, ComponentProps<typeof IconButton> & { label: string }>(
  function ToolButton({ label, children, ...props }, ref) {
    return <IconButton ref={ref} type="button" variant="ghost" color="gray" aria-label={label} title={label} {...props}>{children}</IconButton>;
  },
);

export function Brand() {
  return <span className="select-none inline-flex gap-[7px] items-center [font:700_21px/1_'Segoe_UI_Variable','Segoe_UI',sans-serif] tracking-[-.8px]" dir="ltr"><img className="size-9.5 -ml-1" src="/art/brand.png" alt="" />Lanword</span>;
}

export function Empty({ type, title, children }: { type: "chat" | "search"; title: string; children: ReactNode }) {
  return (
    <div className="[@media(max-height:500px)]:p-2 flex-1 min-h-min grid content-center justify-items-center text-center [padding:16px_21px_30px]">
      <div className="motion-safe:animate-[icon-in_390ms_var(--ease)]" aria-hidden="true">
        <img className="size-[99px] [filter:drop-shadow(0_7px_6px_#4252ab1e)] [@media(max-height:500px)]:size-16.5" src={`/art/${type}.png`} alt="" />
      </div>
      <h2 className="text-[18px] leading-[1.4] [margin:12px_0_5px] font-[650]">{title}</h2><p className="m-0 text-muted text-[14px] max-w-[28ch] leading-[1.55] text-balance">{children}</p>
    </div>
  );
}

export function AvatarChoices({ value, onChange }: {
  value: Settings; onChange: (avatar: number, photo: string | null) => void;
}) {
  const t = strings[value.language];
  const [initials, setInitials] = useState(false);
  return <div className="avatar-gallery col-span-full [padding:9px_16px_12px] bg-canvas rounded-[14px]">
    <div className="flex items-center justify-between gap-1.5 flex-wrap">
      <strong className="block text-[13px] font-semibold">{t.avatar}</strong>
      <div className="flex gap-0.5 p-[3px] rounded-[9px] bg-line" role="group" aria-label={t.avatar}>
        <button className="text-[12px] px-[11px] py-1 rounded-[6px] text-muted aria-pressed:bg-surface aria-pressed:text-accent-text
          aria-pressed:[box-shadow:0_1px_3px_#1015481a]" type="button" aria-pressed={!initials} onClick={() => setInitials(false)}>{t.pictures}</button>
        <button className="text-[12px] px-[11px] py-1 rounded-[6px] text-muted aria-pressed:bg-surface aria-pressed:text-accent-text
          aria-pressed:[box-shadow:0_1px_3px_#1015481a]" type="button" aria-pressed={initials} onClick={() => setInitials(true)}>{t.initials}</button>
      </div>
    </div>
    <div className="avatars grid grid-cols-[repeat(6,minmax(0,1fr))] gap-2.5 justify-items-center mt-2.5" role="group" aria-label={initials ? t.initials : t.pictures}>
      {(initials ? t.characters : t.presetNames).map((name, index) => {
        const photo = initials ? null : presets[index];
        const avatar = initials ? index : value.avatar;
        const selected = value.photo === photo && value.avatar === avatar;
        return <button key={name} type="button" className="[.settings-body_&_.avatar-wrap]:[--diameter:clamp(27px,9vw,39px)] [&_.avatar-wrap]:w-full
          [&_.avatar-wrap]:h-auto [&_.avatar-wrap]:aspect-square [&_.avatar-wrap]:[--diameter:clamp(30px,10vw,43px)]
          motion-safe:[transition:transform_230ms_var(--ease)] motion-safe:hover:transform-[translateY(-2px)]
          motion-safe:active:transform-[scale(.94)] hover:[outline:2px_solid_var(--control)]
          hover:[outline-offset:2px] w-full max-w-12 relative flex rounded-[50%]
          aria-pressed:[outline:2px_solid_var(--accent-text)] aria-pressed:[outline-offset:2px]"
          aria-label={name} title={name} aria-pressed={selected} onClick={() => onChange(avatar, photo)}>
          <ProfileAvatar person={{ avatar, photo, name: value.name }} />
          {selected && <span className="[&_svg]:size-3 size-[17px] absolute end-[-3px] -bottom-0.5 bg-accent text-white grid place-items-center
            [border:2px_solid_var(--surface)] rounded-[50%]"><CheckIcon /></span>}
        </button>;
      })}
    </div>
  </div>;
}
