import { IconButton } from "@radix-ui/themes";
import { CheckIcon, PersonIcon } from "@radix-ui/react-icons";
import { forwardRef, type ComponentProps, type ElementRef, type ReactNode } from "react";
import type { Contact, Presence, Settings } from "./types";
import { strings } from "./strings";

const colors = ["blue", "amber", "teal", "violet", "rose", "slate"] as const;

export function ProfileAvatar({ person, presence }: {
  person: Pick<Contact, "avatar" | "photo" | "name">;
  presence?: Presence;
}) {
  const color = colors[person.avatar] ?? colors[0];
  const initial = Array.from(person.name.trim())[0]?.toLocaleUpperCase();
  return <span className="avatar-wrap" data-color={color}>
    {person.photo ? <img className="photo" src={person.photo} draggable={false} alt="" /> :
      <span className="monogram" aria-hidden="true">{initial || <PersonIcon />}</span>}
    {presence && <span className="avatar-presence" data-status={presence} aria-hidden="true" />}
  </span>;
}

export const ToolButton = forwardRef<ElementRef<typeof IconButton>, ComponentProps<typeof IconButton> & { label: string }>(
  function ToolButton({ label, children, ...props }, ref) {
    return <IconButton ref={ref} type="button" variant="ghost" color="gray" aria-label={label} title={label} {...props}>{children}</IconButton>;
  },
);

export function Brand() {
  return <span className="brand" dir="ltr"><img src="/art/brand.png" alt="" />Lanword</span>;
}

export function Empty({ type, title, children }: { type: "chat" | "search"; title: string; children: ReactNode }) {
  return (
    <div className="empty">
      <div className="illustration" aria-hidden="true">
        <img src={`/art/${type}.png`} alt="" />
      </div>
      <h2>{title}</h2><p>{children}</p>
    </div>
  );
}

export function AvatarChoices({ value, onChange }: { value: Settings; onChange: (avatar: number) => void }) {
  const t = strings[value.language];
  return <div className="avatars" role="group" aria-label={t.avatar}>
    {colors.map((name, avatar) => {
      const selected = !value.photo && value.avatar === avatar;
      return <button key={name} type="button" className="avatar-choice"
        aria-label={t.characters[avatar]} title={t.characters[avatar]} aria-pressed={selected} onClick={() => onChange(avatar)}>
        <ProfileAvatar person={{ avatar, photo: null, name: value.name }} />
        {selected && <span className="choice-check"><CheckIcon /></span>}
      </button>;
    })}
  </div>;
}
